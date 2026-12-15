#!/usr/bin/env python3
"""Compare matched arbor_gpu stand and stand-lod trail captures (NumPy, Pillow)."""
import argparse
import json
from pathlib import Path
import re

import numpy as np
from PIL import Image


def load(root, name):
    log = (root / (name + ".log")).read_text(encoding="utf-8")
    trees = [line for line in log.splitlines() if line.startswith("tree seed=")]
    upload = re.search(r"stand upload_bytes=(\d+)", log)
    counts = re.search(r"view=trail .*material_hits=\[([0-9, ]+)\]", log)
    if len(trees) != 14 or not upload or not counts:
        raise ValueError(f"incomplete capture in {name}")
    pixels = np.asarray(Image.open(root / name / "trail.png").convert("RGB"), dtype=np.int16)
    hits = [int(n) for n in counts[1].split(",")]
    if len(hits) != 8 or sum(hits) != pixels.shape[0] * pixels.shape[1]:
        raise ValueError(f"unexpected primary ray count in {name}")
    return trees, int(upload[1]), pixels, hits


def compare(root, profile):
    a, size, reference, first = load(root, "full")
    b, reduced, lod, second = load(root, profile)
    if a != b or reference.shape != lod.shape:
        raise ValueError("tree records or dimensions differ")
    diff = np.abs(reference - lod)
    error = diff.max(axis=2)
    return dict(reference_bytes=size, lod_bytes=reduced, saved_percent=100 * (1 - reduced / size),
                reference_hits=first, lod_hits=second, pixels=error.size,
                changed=int(np.count_nonzero(error)), above_32=int(np.count_nonzero(error > 32)),
                mean_abs_channel_error=float(diff.mean()),
                p95_max_channel_error=float(np.percentile(error, 95)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="folder containing full/, lod/ and matching .log files")
    parser.add_argument("--profile", choices=("near", "lod", "canopy"), default="lod")
    args = parser.parse_args()
    print(json.dumps(compare(args.root, args.profile), indent=2))
