"""Original exploratory channel-driven thunder; not a calibrated shock solver.

No recordings, assets or third-party implementation code are used. Physical
arrival measure is integrated over acoustic segments rather than a sparse
point impulse train. Shared short N-wave-like sources are convolved afterward.
An optional authored event-level diffuse body is exported separately.
"""

from __future__ import annotations

import argparse
import json
import math
import time
import wave
from pathlib import Path

import numpy as np
from scipy.signal import butter, oaconvolve, sosfilt

RATE = 48_000
C = 343.0
MAX_SEGMENTS = 16_000
MAX_DURATION = 20.0


def write_pcm24(path: Path, samples: np.ndarray) -> None:
    assert np.all(np.isfinite(samples))
    assert samples.ndim == 2 and samples.shape[1] == 2
    codes = np.clip(np.rint(samples * (1 << 23)), -(1 << 23), (1 << 23)-1).astype(np.int32)
    packed = np.stack([codes & 255, (codes >> 8) & 255, (codes >> 16) & 255], axis=-1).astype(np.uint8)
    with wave.open(str(path), "wb") as stream:
        stream.setnchannels(2)
        stream.setsampwidth(3)
        stream.setframerate(RATE)
        stream.writeframes(packed.tobytes())


def normalize(samples: np.ndarray) -> tuple[np.ndarray, float]:
    # Audition gain only. Preserve all within-event relative amplitudes.
    peak = float(np.max(np.abs(samples)))
    assert peak > 0 and np.isfinite(peak)
    gain = .82 / peak
    return samples * gain, gain


def tortuous_path(waypoints, rng, step=22.0, roughness=5.5):
    waypoints = np.asarray(waypoints, dtype=float)
    result = []
    for a, b in zip(waypoints, waypoints[1:]):
        delta = b-a
        count = max(2, int(np.ceil(np.linalg.norm(delta)/step)))
        u = np.arange(count)/count
        points = a[None, :] + u[:, None]*delta
        tangent = delta/np.linalg.norm(delta)
        jitter = rng.normal(0, roughness, (count, 3))
        jitter -= np.outer(jitter @ tangent, tangent)
        jitter[0] = 0
        # Fixed authored bends, with noise only in channel geometry.
        points += jitter
        result.extend(points)
    result.append(waypoints[-1])
    return np.asarray(result)


def fixture(kind, seed):
    rng = np.random.default_rng(seed)
    if kind == "close":
        paths = [
            ([[340, 0, 180], [310, 390, 140], [570, 950, 210], [380, 1560, 340],
              [780, 2240, 220], [250, 2960, 440]], 1.0),
            ([[380, 1560, 340], [-100, 1800, 150], [-800, 2230, -300], [-1450, 2900, -600]], .46),
            ([[780, 2240, 220], [1320, 2700, 800], [2320, 2900, 1300]], .34),
            ([[250, 2960, 440], [-200, 3250, 1000], [-850, 3510, 1600]], .24),
        ]
        strokes = [(0.0, 1.0), (.083, .38), (.247, .18)]
        duration = 14.5
    else:
        paths = [
            ([[-1700, 3100, -1000], [-700, 2700, -700], [500, 2600, 100],
              [1700, 2950, 900], [3100, 3200, 1100], [5100, 3300, 1700]], .82),
            ([[500, 2600, 100], [-500, 3100, 1000], [-1700, 3400, 1900], [-3000, 3600, 2600]], .65),
            ([[1700, 2950, 900], [2700, 3700, -100], [3600, 4000, -1400]], .43),
        ]
        strokes = [(0.0, .9), (.129, .48), (.491, .68)]
        duration = 15.6
    return [(tortuous_path(p, rng), weight) for p, weight in paths], strokes, duration


def preflight_acoustic_segments(paths, spacing=2.0):
    """Admit the complete quadrature before allocating its output entries."""
    if not math.isfinite(spacing) or spacing <= 0:
        raise ValueError("acoustic spacing must be finite and positive")
    required = 0
    for path, strength in paths:
        if (np.asarray(path).ndim != 2 or np.asarray(path).shape[1] != 3
                or not np.all(np.isfinite(path))
                or not math.isfinite(strength) or strength <= 0):
            raise ValueError("channel paths and positive source strengths must be finite")
        for a, b in zip(path, path[1:]):
            length = float(np.linalg.norm(b-a))
            if not math.isfinite(length) or length <= 0:
                raise ValueError("physical channel edges must have finite positive length")
            ratio = length / spacing
            if not math.isfinite(ratio) or ratio > MAX_SEGMENTS:
                raise ValueError(f"acoustic segment count exceeds {MAX_SEGMENTS}")
            required += max(1, math.ceil(ratio))
            if required > MAX_SEGMENTS:
                raise ValueError(f"{required} acoustic segments exceeds {MAX_SEGMENTS}")
    return required


def acoustic_segments(paths, spacing=2.0):
    required = preflight_acoustic_segments(paths, spacing)
    entries = []
    for path_id, (path, strength) in enumerate(paths):
        distance = 0.0
        for a, b in zip(path, path[1:]):
            chord = b-a
            length = float(np.linalg.norm(chord))
            n = max(1, int(np.ceil(length/spacing)))
            ds = length/n
            for j in range(n):
                first = a + chord*(j/n)
                last = a + chord*((j+1)/n)
                s = distance+(j+.5)*ds
                # Fixed spatial source-power variation, reused by every stroke.
                # These authored smooth clusters are not solved charge/current.
                power = (.18 + .5*(.5+.5*np.sin(s/167.0 + path_id*1.7))**3
                         + .9*(.5+.5*np.sin(s/373.0 + path_id*.6))**8)
                entries.append((first, last, ds*strength*power))
            distance += length
    assert len(entries) == required
    return entries


def deposit_interval(diff, endpoints, start, end, pressure):
    """Integrate a constant arrival density over sample bins, with exact edges.

    This is a first-order range model for one short physical segment. It avoids
    a regularly spaced point-source pulse train and keeps total measure fixed.
    """
    if (len(diff) != len(endpoints)
            or not all(math.isfinite(value) for value in (start, end, pressure))):
        raise ValueError("arrival buffers must match and inputs must be finite")
    lo, hi = sorted((start, end))
    original_width = hi-lo
    if not math.isfinite(original_width):
        raise ValueError("arrival interval width must be finite")
    if original_width < 1e-5:
        center = .5*(lo+hi)
        if center < 0.0 or center >= len(endpoints):
            return
        index = int(np.floor(center))
        fraction = center-index
        endpoints[index] += pressure*(1-fraction)
        if index+1 < len(endpoints):
            endpoints[index+1] += pressure*fraction
        return
    # Preserve original pressure per arrival-coordinate unit. Clipping only
    # discards the out-of-window measure; it must not renormalize what remains.
    density = pressure/original_width
    lo = max(0.0, lo)
    hi = min(float(len(endpoints)), hi)
    if hi <= lo:
        return
    left, right = int(np.floor(lo)), int(np.floor(hi))
    if left == right:
        endpoints[left] += density*(hi-lo)
    else:
        endpoints[left] += density*(left+1-lo)
        if right < len(endpoints):
            endpoints[right] += density*(hi-right)
        if right > left+1:
            diff[left+1] += density
            if right < len(diff):
                diff[right] -= density


def n_wave(width, cutoff):
    count = max(8, int(np.ceil(width*RATE)))
    t = np.arange(count)/RATE
    u = t/width
    edge = min(.00028, width*.04)
    # Short positive shock followed by rarefaction; finite, approximately zero DC.
    rise = np.clip(t/edge, 0, 1)
    fall = np.clip((width-t)/edge, 0, 1)
    kernel = (1-2*u) * (rise*rise*(3-2*rise)) * (fall*fall*(3-2*fall))
    kernel -= kernel.mean()
    kernel = np.pad(kernel, (0, int(.04*RATE)))
    kernel = sosfilt(butter(2, cutoff, fs=RATE, output="sos"), kernel)
    # Keep a common peak convention; listening normalization is applied later.
    return kernel


def filtered_noise(rng, length, low, high):
    noise = rng.standard_normal(length)
    sos = butter(2, [low, high], btype="bandpass", fs=RATE, output="sos")
    noise = sosfilt(sos, noise)
    noise /= np.sqrt(np.mean(noise*noise))
    return noise


def diffuse_roll(energy, seed, kind):
    """Explicitly authored residual: one event-level body, not per-point tails."""
    rng = np.random.default_rng(seed ^ 0x57415645)
    length = len(energy)
    # Physical arrival measure controls the long, uneven roll envelope. Slow
    # source-power clusters and several short dispersive echoes add scale.
    smooth = sosfilt(butter(1, 10.0, fs=RATE, output="sos"), np.maximum(energy, 0))
    response_t = np.arange(int(2.6*RATE))/RATE
    response = (1-np.exp(-response_t/.025))*np.exp(-response_t/.68)
    response *= np.clip((2.6-response_t)/.25, 0, 1)**2
    response /= response.sum()
    envelope = np.sqrt(np.maximum(oaconvolve(smooth, response)[:length], 0))
    envelope /= max(float(envelope.max()), 1e-30)
    fast = np.interp(np.arange(length), np.arange(0, length+1800, 1800), rng.uniform(.55, 1.35, len(np.arange(0,length+1800,1800))))
    slow_x = np.arange(0, length+12000, 12000)
    slow = np.interp(np.arange(length), slow_x, rng.uniform(.45, 1.25, len(slow_x)))
    envelope *= fast*slow
    main = filtered_noise(rng, length, 26, 240 if kind=="close" else 170)
    low = filtered_noise(rng, length, 18, 72)
    mid = filtered_noise(rng, length, 180, 1600 if kind=="close" else 750)
    mono = envelope*(.64*main + .33*low + .11*mid)
    side = filtered_noise(rng, length, 45, 420)*envelope*.10
    return np.column_stack((mono+side, mono-side)), envelope


def render(kind, seed, spacing=2.0):
    start = time.perf_counter()
    paths, strokes, duration = fixture(kind, seed)
    assert duration <= MAX_DURATION
    segments = acoustic_segments(paths, spacing)
    listener = np.array([0.0, 1.7, 0.0])
    all_ranges = [np.linalg.norm(p-listener) for a,b,w in segments for p in (a,b)]
    first_arrival = min(all_ranges)/C
    trim = first_arrival-.45
    frames = int(duration*RATE)
    # Bins preserve common kernels within similar propagation-distance bands.
    distances = [0, 600, 1200, 2000, 3000, 4500, 6500, 9000]
    bins = {}
    energy = np.zeros(frames)
    energy_diff = np.zeros(frames)
    for a,b,weight in segments:
        midpoint=.5*(a+b)
        vector=midpoint-listener
        range_m=float(np.linalg.norm(vector))
        band=min(int(np.searchsorted(distances,range_m))-1,len(distances)-2)
        band=max(band,0)
        if band not in bins:
            bins[band]=[np.zeros((frames,2)),np.zeros((frames,2))]
        impulses,diff=bins[band]
        pan=np.clip(vector[0]/range_m,-1,1)
        stereo=np.sqrt([.5*(1-pan),.5*(1+pan)])
        # Fixed source density * physical length with regularized distance loss.
        # Reference magnitude is arbitrary, not acoustic pressure in pascals.
        amplitude=weight/(max(range_m,40.0)**.92)
        ra=float(np.linalg.norm(a-listener))
        rb=float(np.linalg.norm(b-listener))
        for stroke_time,stroke_weight in strokes:
            ta=(ra/C+stroke_time-trim)*RATE
            tb=(rb/C+stroke_time-trim)*RATE
            value=amplitude*stroke_weight
            for channel in range(2):
                deposit_interval(diff[:,channel],impulses[:,channel],ta,tb,value*stereo[channel])
            deposit_interval(energy_diff,energy,ta,tb,value*value*range_m/weight)
    energy+=np.cumsum(energy_diff)
    physical=np.zeros((frames,2))
    for band,(impulses,diff) in bins.items():
        impulses+=np.cumsum(diff,axis=0)
        range_m=.5*(distances[band]+distances[band+1])
        width=.0065+.0022*(range_m/1000)**.7
        cutoff=6200/(1+range_m/850)
        kernel=n_wave(width,cutoff)
        for channel in range(2):
            physical[:,channel]+=oaconvolve(impulses[:,channel],kernel)[:frames]
    physical=sosfilt(butter(2,18,fs=RATE,btype="highpass",output="sos"),physical,axis=0)
    # Small, source-correlated afterimages. These are authored path residuals,
    # not a voxel occlusion/reverb/atmospheric-refraction solver.
    after=np.zeros_like(physical)
    for delay,gain,cutoff in [(.173,.15,950),(.437,.09,480),(.911,.045,260)]:
        shift=int(delay*RATE)
        echo=sosfilt(butter(2,cutoff,fs=RATE,output="sos"),physical,axis=0)
        after[shift:]+=gain*echo[:-shift]
    physical+=after
    designed,envelope=diffuse_roll(energy,seed,kind)
    # Match residual energy to physical direct wave rather than making each
    # 2 m segment into a long independent noise source. Audition parameter only.
    active=physical[np.max(np.abs(physical),axis=1)>.01*np.max(np.abs(physical))]
    physical_rms=float(np.sqrt(np.mean(active*active)))
    residual_rms=float(np.sqrt(np.mean(designed*designed)))
    blend=.52 if kind=="close" else .88
    combined=physical + designed*(physical_rms*blend/residual_rms)
    fade=np.ones(frames)
    tail=int(.35*RATE)
    residual_tail_rms_ratio=float(np.sqrt(np.mean(designed[-tail:]**2))/residual_rms)
    fade[-tail:]=np.linspace(1,0,tail)**2
    physical*=fade[:,None]
    combined*=fade[:,None]
    physical,gain_a=normalize(physical)
    combined,gain_b=normalize(combined)
    assert np.max(np.abs(physical))<=.820001 and np.max(np.abs(combined))<=.820001
    report={"fixture":kind,"seed":seed,"sample_rate":RATE,"channels":2,"pcm_bits":24,
            "duration_s":duration,"acoustic_spacing_max_m":spacing,"acoustic_segments":len(segments),
            "physical_first_arrival_s":first_arrival,"audition_removed_leading_time_s":trim,
            "audition_first_arrival_s":.45,"maximum_source_range_m":max(all_ranges),
            "audition_last_direct_arrival_s":max(all_ranges)/C+max(t for t,w in strokes)-trim,
            "diffuse_response_duration_s":2.6,
            "residual_last_350ms_rms_relative_to_full_residual_before_fade":residual_tail_rms_ratio,
            "stroke_times_weights":strokes,"physical_listening_gain":gain_a,"designed_listening_gain":gain_b,
            "physical_channel_path_length_m":sum(float(np.linalg.norm(b-a)) for path,w in paths for a,b in zip(path,path[1:])),
            "geometry_authored_not_field_solved":True,"recorded_samples_used":False,
            "clipping_or_nonlinear_saturation_used":False,"calibrated_physical_pressure":False,
            "authored_additions":"spatial source-strength clusters and three attenuated delayed afterimages; designed variant additionally uses one arrival-envelope-controlled diffuse noise body",
            "work_wall_s":time.perf_counter()-start}
    return physical,combined,report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--seed",type=int,default=29)
    args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=True)
    reports=[]
    for kind in ["close","intracloud"]:
        physical,designed,report=render(kind,args.seed)
        write_pcm24(args.output/f"procedural_{kind}_shock.wav",physical)
        write_pcm24(args.output/f"procedural_{kind}_designed.wav",designed)
        reports.append(report)
        print(json.dumps(report),flush=True)
    (args.output/"prototype_report.json").write_text(json.dumps(reports,indent=2)+"\n")


if __name__=="__main__":
    main()
