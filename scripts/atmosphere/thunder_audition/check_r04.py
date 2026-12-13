"""Check R04 capture integrity and optional R03 B waveform parity.

Numerical similarity is reported separately from listener acceptance. No audio
recognition or perceived-quality score is calculated by this script.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import wave
from pathlib import Path

import numpy as np


def read_pcm24(path: Path):
    with wave.open(str(path), "rb") as stream:
        assert stream.getcomptype() == "NONE"
        assert stream.getsampwidth() == 3
        assert stream.getnchannels() == 2
        assert stream.getframerate() == 48_000
        frames = stream.getnframes()
        raw = stream.readframes(frames)
    assert len(raw) == frames * 6
    octets = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
    codes = octets[:, 0] | (octets[:, 1] << 8) | (octets[:, 2] << 16)
    codes = np.where(codes & 0x800000, codes - 0x1000000, codes).reshape(-1, 2)
    return codes, codes.astype(np.float64) / 8_388_608.0


def compare_reference(candidate: np.ndarray, path: Path):
    _, reference = read_pcm24(path)
    assert candidate.shape == reference.shape
    variants = []
    for lag in (-1, 0, 1):
        # A positive lag means the candidate is delayed relative to R03 B.
        if lag > 0:
            a, b = candidate[lag:], reference[:-lag]
        elif lag < 0:
            a, b = candidate[:lag], reference[-lag:]
        else:
            a, b = candidate, reference
        difference = a - b
        rms_error = float(np.sqrt(np.mean(difference * difference)))
        reference_rms = float(np.sqrt(np.mean(b * b)))
        assert reference_rms > 0.0 and np.isfinite(reference_rms)
        correlation = float(np.corrcoef(a[:, 0], b[:, 0])[0, 1])
        variants.append({
            "candidate_delay_frames": lag,
            "rms_error": rms_error,
            "rms_error_relative_to_reference_rms": rms_error / reference_rms,
            "maximum_absolute_sample_error": float(np.max(np.abs(difference))),
            "correlation": correlation,
        })
    best = min(variants, key=lambda value: value["rms_error"])
    return {
        "reference_file": path.name,
        "reference_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        "alignment_candidates": variants,
        "best_alignment": best,
        "within_waveform_tolerance": (
            best["rms_error_relative_to_reference_rms"] <= 0.0005
            and best["correlation"] >= 0.99999
        ),
        "tolerance_is_numerical_not_perceptual_acceptance": True,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--reference-b", type=Path)
    parser.add_argument("--require-reference-parity", action="store_true")
    args = parser.parse_args()
    if args.require_reference_parity and args.reference_b is None:
        parser.error("--require-reference-parity requires --reference-b")
    report = json.loads((args.directory / "report.json").read_text())
    assert report["sample_rate_hz"] == 48_000
    assert report["channels"] == 2 and report["pcm_bits"] == 24
    assert report["recorded_audio_used"] is False
    items = []
    comparison = None
    for capture in report["captures"]:
        path = args.directory / capture["file"]
        codes, samples = read_pcm24(path)
        assert len(samples) == capture["frames"]
        assert len(samples) <= 20 * 48_000
        assert np.all(np.isfinite(samples))
        clipped = int(np.count_nonzero((codes == 8_388_607) | (codes == -8_388_608)))
        assert clipped == 0
        peak = float(np.abs(samples).max())
        assert abs(peak - 0.82) <= 2.0 / 8_388_608.0
        active = np.flatnonzero(np.any(codes != 0, axis=1))
        assert active.size > 0
        assert active[0] >= capture["audition_earliest_arrival_frame"]
        assert active[-1] < capture["audition_event_end_frame"]
        assert capture["audition_event_end_frame"] <= len(samples)
        trailing_silent_frames = int(len(samples) - 1 - active[-1])
        assert trailing_silent_frames >= 48_000 // 5
        assert np.array_equal(codes[:, 0], codes[:, 1])
        item = {
            "file": path.name,
            "frames": len(samples),
            "duration_s": len(samples) / 48_000,
            "peak": peak,
            "first_nonzero_frame": int(active[0]),
            "last_nonzero_frame": int(active[-1]),
            "trailing_silent_frames": trailing_silent_frames,
            "complete_declared_event_support": True,
            "exact_left_right_equality": True,
            "clipped_codes": clipped,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "perceptual_acceptance": "pending user listening",
        }
        items.append(item)
        if path.name == "preserved_b.wav" and args.reference_b is not None:
            comparison = compare_reference(samples, args.reference_b)
    if args.reference_b is not None:
        assert comparison is not None
    result = {
        "model": report["model"],
        "integrity_checks_passed": True,
        "files": items,
        "r03_b_waveform_comparison": comparison,
        "audio_listening_assessment_performed": False,
    }
    (args.directory / "capture_checks.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))
    if args.require_reference_parity:
        assert comparison["within_waveform_tolerance"], "R03 B waveform parity outside declared tolerance"


if __name__ == "__main__":
    main()
