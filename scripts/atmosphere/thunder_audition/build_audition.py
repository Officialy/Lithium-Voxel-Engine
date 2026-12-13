"""Assemble explicitly labelled listening candidates; no perceptual score is inferred.

Inputs are outputs of the original channel prototype, output of the pinned
Apache-2.0 thunder-synth reference, and an unchanged CC0 real thunder recording.
The recorded reference is never mixed into either procedural candidate.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import wave
from pathlib import Path

import numpy as np
from scipy.signal import resample_poly

RATE = 48_000


def read_pcm(path):
    with wave.open(str(path), "rb") as stream:
        rate, width, channels = stream.getframerate(), stream.getsampwidth(), stream.getnchannels()
        raw = stream.readframes(stream.getnframes())
    if width == 2:
        samples = np.frombuffer(raw, dtype="<i2").astype(np.float64) / 32768.0
    elif width == 3:
        b = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
        codes = b[:, 0] | b[:, 1] << 8 | b[:, 2] << 16
        codes = np.where(codes & 0x800000, codes - 0x1000000, codes)
        samples = codes / 8388608.0
    else:
        raise ValueError("Only PCM16/PCM24 inputs are supported")
    return rate, samples.reshape(-1, channels)


def write24(path, samples):
    if not np.all(np.isfinite(samples)) or np.max(np.abs(samples)) > .820001:
        raise ValueError("Candidate exceeds the declared finite peak bound")
    codes = np.rint(samples * 8388608.0).astype(np.int32)
    packed = np.stack((codes & 255, codes >> 8 & 255, codes >> 16 & 255), axis=-1).astype(np.uint8)
    with wave.open(str(path), "wb") as stream:
        stream.setnchannels(2)
        stream.setsampwidth(3)
        stream.setframerate(RATE)
        stream.writeframes(packed.tobytes())


def build_texture(folder, output):
    # This is an audition arrangement, not geometry-dependent propagation.
    sequence = [("texture_clap_42.wav", .45, 1.0),
                ("texture_roll_7.wav", 2.45, .32),
                ("texture_roll_1234.wav", 4.94, .15)]
    samples = np.zeros((int(8.3 * RATE), 2))
    for name, onset, gain in sequence:
        rate, source = read_pcm(folder / name)
        mono = source.mean(axis=1)
        divisor = int(np.gcd(rate, RATE))
        mono = resample_poly(mono, RATE // divisor, rate // divisor)
        first = int(round(onset * RATE))
        end = min(len(samples), first + len(mono))
        samples[first:end] += mono[:end-first, None] * gain * np.sqrt(.5)
    peak = float(np.max(np.abs(samples)))
    listening_gain = .82 / peak
    samples *= listening_gain
    write24(output, samples)
    return {"construction": "Original audition arrangement of external procedural texture outputs",
            "external_repository": "https://github.com/Thoralf-M/thunder-synth",
            "external_commit": "55f605981cdc27d81b5740acc9ada133715eaab5",
            "external_license": "Apache-2.0", "source_rate_hz": 22050,
            "source_pcm_bits": 16, "output_rate_hz": RATE, "output_pcm_bits": 24,
            "resampling_adds_no_original_bandwidth_or_precision": True,
            "timeline": sequence, "capture_gain": listening_gain,
            "recorded_audio_used": False, "geometry_driven": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--physical", required=True, type=Path)
    parser.add_argument("--textures", required=True, type=Path)
    parser.add_argument("--real", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(args.physical / "procedural_close_designed.wav", args.output / "Thunder_A_Channel_Shocks.wav")
    texture = build_texture(args.textures, args.output / "Thunder_B_Procedural_Texture.wav")
    shutil.copyfile(args.real / "bigsoundbank_3115_thunder_4.wav", args.output / "Thunder_C_Real_Recording.wav")
    shutil.copyfile(args.physical / "procedural_intracloud_designed.wav", args.output / "Thunder_A2_Intracloud_Shocks.wav")
    checks = []
    for path in sorted(args.output.glob("Thunder_*.wav")):
        rate, samples = read_pcm(path)
        assert np.all(np.isfinite(samples))
        checks.append({"file": path.name, "frames": len(samples), "channels": samples.shape[1],
                       "rate": rate, "seconds": len(samples) / rate,
                       "peak": float(np.max(np.abs(samples))),
                       "sha256": hashlib.sha256(path.read_bytes()).hexdigest()})
    assert (args.output / "Thunder_C_Real_Recording.wav").read_bytes() == (args.real / "bigsoundbank_3115_thunder_4.wav").read_bytes()
    report = {"purpose": "Listening comparison; no candidate accepted or claimed realistic",
              "channel_candidate_recorded_audio_used": False,
              "texture_candidate": texture, "recorded_reference_changed": False,
              "equal_loudness_matched": False, "listening_assessment_performed": False,
              "audio_input_supported_in_this_session": False, "files": checks}
    (args.output / "audition_manifest.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
