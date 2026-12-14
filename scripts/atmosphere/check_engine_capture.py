#!/usr/bin/env python3
"""Independently inspect R06 actual-mixer PCM24 captures and path evidence."""

import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
import wave


def require(condition, message):
    if not condition:
        raise ValueError(message)


def decoded(path):
    with wave.open(str(path), "rb") as wav:
        require((wav.getnchannels(), wav.getsampwidth(), wav.getframerate()) == (2, 3, 48000),
                f"{path.name}: expected stereo PCM24 at 48000 Hz")
        frames = wav.getnframes()
        raw = wav.readframes(frames)
    require(len(raw) == frames * 6, f"{path.name}: truncated sample payload")
    values = [int.from_bytes(raw[index:index + 3], "little", signed=True)
              for index in range(0, len(raw), 3)]
    return frames, values


def energy(samples, difference=False):
    if difference:
        return sum((value - samples[index]) ** 2 for index, value in enumerate(samples[2:]))
    return sum(value * value for value in samples)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    report = json.loads((args.directory / "report.json").read_text())
    require(report["real_kira_mixer"] is True and report["hardware_audio_device"] is False,
            "capture must identify its actual offline mixer boundary")
    gain = report["shared_export_gain"]
    require(math.isfinite(gain) and gain > 0, "shared export gain must be finite and positive")
    expected = {"centimetre_open.wav", "centimetre_wall.wav", "centimetre_moving.wav", "engine_thunder.wav"}
    require({row["file"] for row in report["captures"]} == expected, "capture set is incomplete")
    output = {}
    samples_by_name = {}
    for row in report["captures"]:
        name = row["file"]
        path = args.directory / name
        frames, samples = decoded(path)
        require(frames == row["frames"], f"{name}: frame count differs from report")
        require(row["shared_export_gain"] == gain, f"{name}: independent normalization detected")
        peak = max(map(abs, samples))
        expected_peak = row["raw_peak"] * gain * 8388607
        # The reported JSON f32 gain/peak is decimal rounded by serialization.
        require(abs(peak - expected_peak) <= 2.0, f"{name}: exported peak/gain mismatch")
        require(0 < peak < 8388607 and row["raw_peak"] < 0.891,
                f"{name}: silence, clipping or limiter-level capture")
        arrival = row["initial_first_arrival_frame"]
        audible = row["first_nonzero_raw_frame"]
        require(isinstance(audible, int) and 0 <= audible < frames, f"{name}: invalid audible frame")
        require(not any(samples[:audible * 2]), f"{name}: PCM precedes its raw nonzero frame")
        if name != "centimetre_moving.wav":
            require(audible >= arrival, f"{name}: fixed output precedes geometric arrival")
        else:
            # Pending moving arrivals can change before the first sound starts.
            require(audible >= min(report["miniature"]["pulse_onsets_us"]) * 48000 // 1000000,
                    f"{name}: output precedes current excitation")
        require(any(samples[audible * 2:]), f"{name}: event was never audible")
        require(not any(samples[-24000:]), f"{name}: complete filter support was not followed by silence")
        require(row["completion"] == "Finished" and row["reserved_events_after_retirement"] == 0,
                f"{name}: owner was not fully retired")
        require(row["bytes_with_event"] > row["bytes_after_retirement"] > 0,
                f"{name}: retained budget did not return to its baseline")
        with (args.directory / name.replace(".wav", "_paths.csv")).open(newline="") as source:
            paths = list(csv.DictReader(source))
        require(len(paths) == row["path_queries"], f"{name}: path count mismatch")
        charged = sum(int(item["original_trace_probes"]) for item in paths if item["cache_hit"] == "false")
        require(charged == row["tree_probes"], f"{name}: cached probe accounting mismatch")
        require(sum(item["cache_hit"] == "true" for item in paths) == row["path_cache_hits"],
                f"{name}: cache-hit count mismatch")
        for item in paths:
            require(0 <= float(item["material_pressure_gain"]) <= 1, f"{name}: invalid transfer")
            cutoff = item["material_lowpass_hz"]
            require(not cutoff or 80 <= float(cutoff) <= 96000, f"{name}: invalid cutoff")
        samples_by_name[name] = samples
        output[name] = {"sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                        "frames": frames, "peak_pcm24": peak,
                        "energy_codes_squared": energy(samples),
                        "difference_energy_codes_squared": energy(samples, True),
                        "path_queries": len(paths), "tree_probes": charged}
    opened, wall = samples_by_name["centimetre_open.wav"], samples_by_name["centimetre_wall.wav"]
    require(energy(wall) < energy(opened), "wall did not reduce the captured signal energy")
    require(energy(wall, True) < energy(opened, True), "wall did not reduce high-frequency difference energy")
    normalized_difference_ratio = ((energy(wall, True) / energy(wall)) /
                                   (energy(opened, True) / energy(opened)))
    require(normalized_difference_ratio < 1,
            "wall changed only level, without reducing normalized difference energy")
    require(samples_by_name["centimetre_moving.wav"] != wall, "moving listener produced no change")
    verification = {"all_passed": True, "common_gain": gain, "captures": output,
                    "wall_to_open_energy": energy(wall) / energy(opened),
                    "wall_to_open_difference_energy": energy(wall, True) / energy(opened, True),
                    "wall_to_open_normalized_difference_energy": normalized_difference_ratio}
    (args.directory / "verification.json").write_text(json.dumps(verification, indent=2) + "\n")
    print(json.dumps(verification, indent=2))


if __name__ == "__main__":
    main()
