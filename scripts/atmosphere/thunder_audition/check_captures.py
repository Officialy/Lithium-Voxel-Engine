"""Verify generated PCM integrity and report levels without perceptual claims."""

import argparse
import hashlib
import json
import wave
from pathlib import Path

import numpy as np

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("directory", nargs="?", type=Path, default=Path(__file__).resolve().parent)
root = parser.parse_args().directory
reports = json.loads((root / "prototype_report.json").read_text())
items = []
for wav in sorted(root.glob("procedural_*.wav")):
    with wave.open(str(wav), "rb") as stream:
        assert stream.getsampwidth() == 3
        assert stream.getnchannels() == 2
        assert stream.getframerate() == 48_000
        octets = np.frombuffer(stream.readframes(stream.getnframes()), dtype=np.uint8)
        octets = octets.reshape(-1, 3).astype(np.int32)
        codes = octets[:, 0] | octets[:, 1] << 8 | octets[:, 2] << 16
        codes = np.where(codes & 0x800000, codes-0x1000000, codes).reshape(-1, 2)
    assert not np.any((codes == 8_388_607) | (codes == -8_388_608))
    active = np.flatnonzero(np.any(codes != 0, axis=1))
    samples = codes / 8_388_608
    assert np.max(np.abs(samples)) <= .85
    assert active[0] / 48_000 >= .45
    report = next(r for r in reports if wav.name.startswith(f"procedural_{r['fixture']}_"))
    assert len(codes) == int(report["duration_s"] * 48_000)
    assert report["residual_last_350ms_rms_relative_to_full_residual_before_fade"] < .001
    items.append({
        "file": wav.name,
        "frames": len(codes),
        "peak": float(np.abs(samples).max()),
        "first_nonzero_s": float(active[0] / 48_000),
        "last_nonzero_s": float(active[-1] / 48_000),
        "active_rms_dbfs": float(20*np.log10(np.sqrt(np.mean(samples[active[0]:active[-1]+1]**2)))),
        "sha256": hashlib.sha256(wav.read_bytes()).hexdigest(),
        "clipped_codes": 0,
        "listening_validated": False,
    })
(root / "capture_checks.json").write_text(json.dumps(items, indent=2)+"\n")
print(json.dumps(items, indent=2))
