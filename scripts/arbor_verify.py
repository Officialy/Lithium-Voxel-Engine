#!/usr/bin/env python3
"""Run a matched, named-adapter arbor suite from the repository root."""
import argparse
import csv
import hashlib
from pathlib import Path
import re
import subprocess
import sys

CASES = (("young_oak", "full", 640, True),
         ("woodland_oak", "walk", 800, True),
         ("open_grown_oak", "full", 768, False),
         ("young_coast_redwood", "walk", 700, False),
         ("mature_coast_redwood", "walk", 768, False),
         ("old_coast_redwood", "walk", 768, False),
         ("young_oak", "bark", 600, False),
         ("old_coast_redwood", "bark", 720, False))
ROW = re.compile(r"(\w+) shift_cm=(\d+) cells=(\d+) upload_bytes=(\d+) checked_rays=(\d+) "
                 r"probes=(\d+) material_hits=\[([0-9, ]+)\] capture_and_check_ms=(\d+)")
FIELDS = ("name", "view", "height_px", "placements", "occupied", "upload_bytes",
          "rays_per_placement", "probes_per_placement", "air", "wood", "bark", "oak", "spray",
          "first_capture_and_check_ms", "png_sha256")


def record(case, path, log):
    name, mode, size, translated = case
    rows = ROW.findall(log)
    shifts = ["0", "1024000000"] if translated else ["0"]
    if [row[1] for row in rows] != shifts or any(
            row[0] != name or row[2:7] != rows[0][2:7] for row in rows):
        raise ValueError(f"unexpected or inconsistent captures for {name}")
    _, _, cells, upload, rays, probes, materials, elapsed = rows[0]
    counts = [int(x) for x in materials.split(",")]
    data = path.read_bytes()
    if (len(counts) != 5 or not sum(counts[1:]) or sum(counts) > size * size
            or not data.startswith(b"\x89PNG\r\n\x1a\n") or data[16:24] != size.to_bytes(4, "big") * 2):
        raise ValueError(f"unexpected image or counts for {name}")
    return [name, mode, size, len(rows), cells, upload, rays, probes, *counts,
            elapsed, hashlib.sha256(data).hexdigest()]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="new output directory")
    parser.add_argument("--quick", action="store_true", help="only the two translated oaks at 128 px")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--software", action="store_true")
    mode.add_argument("--hardware", metavar="NAME")
    args = parser.parse_args()
    adapter = ["--software"] if args.software else ["--hardware", args.hardware]
    args.out.mkdir(parents=True, exist_ok=False)
    with (args.out / "captures.csv").open("x", newline="", encoding="utf8") as handle:
        writer = csv.writer(handle)
        writer.writerow(FIELDS)
        for name, view, size, translated in CASES:
            if args.quick and not translated:
                continue
            size = 128 if args.quick else size
            path = args.out / f"{name}_{view}.png"
            cmd = ["cargo", "run", "--release", "--locked", "-p", "lithium-render",
                   "--example", "arbor_gpu", "--", name, str(path), str(size), view, *adapter]
            if translated:
                cmd.append("--translate")
            result = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                    encoding="utf8", errors="replace")
            path.with_suffix(".log").write_text(result.stdout, encoding="utf8")
            print(result.stdout, file=sys.stderr, flush=True)
            result.check_returncode()
            writer.writerow(record((name, view, size, translated), path, result.stdout))
            handle.flush()


if __name__ == "__main__":
    main()
