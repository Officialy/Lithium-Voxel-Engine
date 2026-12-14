#!/usr/bin/env python3
"""Compare complete discharge captures from two release example executables.

The executables must accept ``output_directory seed`` as thunder_graph_reference
does. Runs are serial and alternate order between seeds. Timings are observations
on the current host, not GPU timings or real-time deadlines. All physical/source
CSVs, WAV bytes and non-timing report fields must be identical.
"""

import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess


def checksum(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def without_timings(value):
    if isinstance(value, dict):
        return {
            key: without_timings(item)
            for key, item in value.items()
            if "wall_ms" not in key
        }
    if isinstance(value, list):
        return [without_timings(item) for item in value]
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--seeds", type=int, nargs="+", default=[7, 11, 42])
    args = parser.parse_args()
    binaries = {name: getattr(args, name).resolve() for name in ("baseline", "candidate")}
    args.output.mkdir(parents=True, exist_ok=True)
    rows = []
    for index, seed in enumerate(args.seeds):
        pair = {}
        order = ("candidate", "baseline") if index % 2 else ("baseline", "candidate")
        for name in order:
            folder = args.output / f"{index:02d}_{seed}_{name}"
            with (args.output / f"{index:02d}_{seed}_{name}.log").open("w") as log:
                subprocess.run([str(binaries[name]), str(folder), str(seed)], stdout=log, stderr=subprocess.STDOUT, check=True)
            pair[name] = (folder, json.loads((folder / "report.json").read_text()))
        a, b = pair["baseline"], pair["candidate"]
        artifacts = {}
        for name in ["channel.csv", "sources.csv", "half_current_sources.csv", "distant_sources.csv", "strike.wav", "half_current.wav", "distant.wav"]:
            first, second = checksum(a[0] / name), checksum(b[0] / name)
            if first != second:
                raise RuntimeError(f"seed {seed}: {name} differs: {first} != {second}")
            artifacts[name] = second
        if without_timings(a[1]) != without_timings(b[1]):
            raise RuntimeError(f"seed {seed}: a non-timing report field differs")
        before = a[1]["graph"]["growth_wall_ms_observed"]
        after = b[1]["graph"]["growth_wall_ms_observed"]
        rows.append({"seed": seed, "order": order, "baseline_ms": before, "candidate_ms": after, "speedup": before / after, "sha256": artifacts})
        print(f"seed {seed}: byte-identical graph, sources and PCM; {before:.3f} -> {after:.3f} ms ({before / after:.3f}x)", flush=True)
    report = {
        "scope": "sequential CPU field-growth laboratory, release; current shared host",
        "gpu_used": False,
        "new_field_buffers": False,
        "identical_complete_artifacts": True,
        "binaries_sha256": {name: checksum(path) for name, path in binaries.items()},
        "median_speedup": statistics.median(row["speedup"] for row in rows),
        "baseline_mean_ms": statistics.mean(row["baseline_ms"] for row in rows),
        "candidate_mean_ms": statistics.mean(row["candidate_ms"] for row in rows),
        "rows": rows,
    }
    (args.output / "comparison.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
