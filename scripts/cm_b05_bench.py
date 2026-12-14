#!/usr/bin/env python3
"""Run paired B05 release measurements on an isolated Vulkan driver.

Select --software or --hardware NAME and a new --out directory. Hardware
requires exclusive access. Only a complete suite writes summary.json.
"""

import argparse
import csv
import datetime
import hashlib
import json
import math
import os
import platform
import random
import statistics
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
BASE_SCENES = ("checker", "random")
CHECKSUMS = {"checker": "ed74fd3a1f2e0140", "random": "bca1ae4e6f0754f6",
             "sparse": "951b9148387fb51c"}
SNAPSHOT_BYTES = {"checker": 22_103_384, "random": 4 * 34_623_896, "sparse": 797_080}
SETUP = ("device_ms", "generation_ms", "checked_pack_ms", "pipeline_setup_ms",
         "snapshot_upload_ms", "batch_upload_first_trace_ms")
COLUMNS = ["frame", "t_wall_s", "cpu_encode_ms", "cpu_submit_ms", "cpu_wait_ms",
           "frame_wall_ms", "gpu_trace_ms"]
DEVICE = ("adapter", "driver", "backend", "device_type", "int64", "timestamps", "profile",
          "features", "limits", "timestamp_period_ns", "device_local_heap_bytes")
BUILD = ["cargo", "build", "--locked", "--release", "-p", "lithium-render",
         "--example", "cm_b05", "--message-format=json-render-diagnostics"]


def schedule(seed, smoke):
    """Keep both scenes in each repetition, randomizing which runs first."""
    rng = random.Random(seed)
    return [scene for _ in range(1 if smoke else 5) for scene in rng.sample(BASE_SCENES, 2)]


def comparison_schedule(seed, smoke):
    """Pair both traversals within each scene before changing the workload."""
    rng = random.Random(seed)
    scenes = list(CHECKSUMS)
    # Five rounds give each mode two or three starts per scene. Split
    # the extra starts so the suite as a whole is balanced to one pair.
    extra = rng.randrange(2)
    leaf_first = {s: rng.sample(range(5), 2 + (i + extra) % 2) for i, s in enumerate(scenes)}
    order = []
    for i in range(1 if smoke else 5):
        for scene in rng.sample(scenes, len(scenes)):
            modes = ("leaf", "root") if i in leaf_first[scene] else ("root", "leaf")
            order.extend((scene, mode) for mode in modes)
    return order


def parse(output, scene, hardware, smoke, traversal="root"):
    """Check a complete capture before accepting any of its samples."""
    lines = iter(output.splitlines())
    meta = {}
    for line in lines:
        if line == ",".join(COLUMNS):
            break
        key, sep, value = line.partition("=")
        if not key or not sep or key in meta:
            raise ValueError(f"invalid B05 metadata line {line!r}")
        meta[key] = value
    else:
        raise ValueError("missing B05 sample header")

    count = 8 if smoke else 1800
    expected = {
        "scene": scene, "checksum": CHECKSUMS[scene], "backend": "Vulkan", "traversal": traversal,
        "generator": "B05-V1", "seed": "0xb05c2026", "query_bytes": str(2 * 5120 * 48),
        "snapshot_bytes": str(SNAPSHOT_BYTES[scene]),
        "device_type": "DiscreteGpu" if hardware else "Cpu", "packets": "5120",
        "samples": str(count), "warmup": "2" if smoke else "300",
    }
    if hardware:
        expected.update(adapter=hardware, int64="true")
    for key, expected_value in expected.items():
        if meta.get(key) != expected_value:
            raise ValueError(f"expected {key}={expected_value}, got {meta.get(key)!r}")
    if (not meta.get("adapter") or "driver" not in meta or not meta.get("limits") or not meta.get("features")
            or any(meta.get(key) not in ("true", "false") for key in ("timestamps", "int64"))
            or meta.get("profile") not in (("debug", "release") if smoke else ("release",))):
        raise ValueError("invalid device features or profile")
    for key in SETUP:
        elapsed = float(meta.get(key, "nan"))
        if not math.isfinite(elapsed) or elapsed < 0:
            raise ValueError(f"invalid setup time {key}")
    if meta["timestamps"] == "true":
        period = float(meta.get("timestamp_period_ns", "nan"))
        if not math.isfinite(period) or period <= 0:
            raise ValueError("invalid timestamp period")

    rows = []
    for fields in csv.reader(lines):
        index = len(rows)
        if len(fields) != len(COLUMNS) or fields[0] != str(index):
            raise ValueError(f"invalid sample {index}")
        row = {"frame": index}
        for key, value in zip(COLUMNS[1:], fields[1:]):
            if key == "gpu_trace_ms" and meta["timestamps"] == "false":
                if value:
                    raise ValueError("unexpected GPU time without a clock")
                row[key] = None
                continue
            sample = float(value)
            if not math.isfinite(sample) or sample < 0 or (key == "gpu_trace_ms" and sample == 0):
                raise ValueError(f"invalid {key} at sample {index}")
            row[key] = sample
        if rows and row["t_wall_s"] <= rows[-1]["t_wall_s"]:
            raise ValueError(f"non-increasing wall clock at sample {index}")
        wall = row["frame_wall_ms"]
        parts = row["cpu_encode_ms"] + row["cpu_submit_ms"] + row["cpu_wait_ms"]
        if wall <= 0 or abs(parts - wall) > 0.00001:
            raise ValueError(f"inconsistent CPU timings at sample {index}")
        rows.append(row)
    if len(rows) != count:
        raise ValueError(f"expected {count} samples, got {len(rows)}")
    return meta, rows


def summarize(rows):
    """Nearest-rank tails and serial batch throughput from completed wall times."""
    result = {"samples": len(rows)}
    for key in COLUMNS[2:]:
        if rows[0][key] is None:
            result[key] = None
            continue
        values = sorted(row[key] for row in rows)
        n = len(values)
        result[key] = {
            "mean": statistics.fmean(values),
            "median": values[math.ceil(n / 2) - 1],
            "p95": values[math.ceil(95 * n / 100) - 1],
            "p99": values[math.ceil(99 * n / 100) - 1],
            "max": values[-1],
        }
        if key == "frame_wall_ms":
            tail = values[-math.ceil(n / 100):]
            result["low_1pct_batches_per_s"] = 1000 / statistics.fmean(tail)
    return result


def compare_pair(round_id, first, second):
    """Compare adjacent, verified same-scene means. Ratios below one favor leaf reuse."""
    variants = {run["metadata"]["traversal"]: run for run in (first, second)}
    if set(variants) != {"root", "leaf"} or any(
        first["metadata"][key] != second["metadata"][key] for key in ("scene", "checksum")
    ):
        raise ValueError("expected one root and one leaf run of the same scene and checksum")
    root, leaf = variants["root"], variants["leaf"]
    result = {"round": round_id, "scene": root["metadata"]["scene"],
              "root_run": root["run_id"], "leaf_run": leaf["run_id"]}
    for key in ("frame_wall_ms", "gpu_trace_ms"):
        a, b = root["statistics"][key], leaf["statistics"][key]
        result[key] = None if a is None else {
            "root_mean": a["mean"], "leaf_mean": b["mean"],
            "leaf_over_root": b["mean"] / a["mean"],
        }
    return result


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, encoding="utf-8")


def build():
    # Cargo supplies the actual executable path, including CARGO_TARGET_DIR,
    # any target triple, and the platform extension.
    for line in command(*BUILD).splitlines():
        item = json.loads(line)
        if (item["reason"] == "compiler-artifact" and item["target"]["name"] == "cm_b05"
                and item.get("executable")):
            return item["executable"]
    raise ValueError("Cargo did not report a cm_b05 executable")


def host_info():
    cpu, ram = platform.processor(), None
    try:
        if os.name == "nt":
            import winreg
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                                r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
                cpu = winreg.QueryValueEx(key, "ProcessorNameString")[0].strip()
            ram = int(command("powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                              "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory"))
        else:
            ram = os.sysconf("SC_PHYS_PAGES") * os.sysconf("SC_PAGE_SIZE")
            if Path("/proc/cpuinfo").exists():
                for line in Path("/proc/cpuinfo").read_text().splitlines():
                    if line.startswith("model name"):
                        cpu = line.partition(":")[2].strip()
                        break
    except (OSError, ValueError, subprocess.CalledProcessError):
        pass  # Some hosts restrict system and memory queries.
    return {"os": platform.platform(), "cpu": cpu or None, "ram_bytes": ram,
            "clocks": None, "thermal_throttling": None,
            "power_throttling": None, "background_gpu_workloads": None}


def save(path, data):
    with path.open("x", encoding="utf-8") as file:
        json.dump(data, file, indent=2, allow_nan=False)
        file.write("\n")


def run(args):
    if args.compare_leaf:
        order = comparison_schedule(args.order_seed, args.smoke)
        workloads = order
    else:
        order = schedule(args.order_seed, args.smoke)
        workloads = [(scene, "root") for scene in order]
    manifest = {
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "commit": command("git", "rev-parse", "HEAD").strip(),
        "dirty": bool(command("git", "status", "--porcelain")),
        "cargo_lock_sha256": hashlib.sha256((ROOT / "Cargo.lock").read_bytes()).hexdigest(),
        "rustc": command("rustc", "-Vv").strip(), "build": BUILD, "host": host_info(),
        "command": sys.argv, "notes": args.notes, "smoke": args.smoke,
        "order_seed": args.order_seed, "order": order, "generator": "B05-V1",
        "random_material_seed": "0xb05c2026",
    }
    args.out.mkdir(parents=True, exist_ok=False)
    save(args.out / "manifest.json", manifest)
    binary = build()
    selection = ["--hardware", args.hardware] if args.hardware else ["--software"]
    device = None
    runs = []
    pooled = {key: [] for key in workloads}
    for index, (scene, traversal) in enumerate(workloads, 1):
        cmd = [binary, "--bench", scene, *selection]
        if traversal == "leaf":
            cmd.append("--leaf-cache")
        if args.smoke:
            cmd.append("--smoke")
        label = f"{scene}-{traversal}" if args.compare_leaf else scene
        print(f"B05 {index}/{len(order)} {label}", flush=True)
        meta, rows = parse(command(*cmd), scene, args.hardware, args.smoke, traversal)
        current = {key: meta.get(key) for key in DEVICE}
        if device is not None and current != device:
            raise ValueError("device, features or profile changed during the suite")
        device = current
        raw = f"{index:02}-{label}.csv"
        with (args.out / raw).open("x", encoding="utf-8", newline="") as file:
            writer = csv.DictWriter(file, fieldnames=COLUMNS)
            writer.writeheader()
            writer.writerows(rows)
        runs.append({"run_id": index, "command": cmd, "raw": raw, "metadata": meta,
                     "statistics": summarize(rows)})
        pooled[scene, traversal].extend(rows)
    summary = {"smoke": args.smoke, "device": device, "runs": runs}
    if args.compare_leaf:
        summary["pooled"] = {
            scene: {mode: summarize(pooled[scene, mode]) for mode in ("root", "leaf")}
            for scene in CHECKSUMS
        }
        per_round = 2 * len(CHECKSUMS)
        summary["pairs"] = [compare_pair(1 + i // per_round, runs[i], runs[i + 1])
                            for i in range(0, len(runs), 2)]
    else:
        summary["pooled"] = {s: summarize(pooled[s, "root"]) for s in BASE_SCENES}
    save(args.out / "summary.json", summary)
    print(f"Complete results in {args.out / 'summary.json'}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--software", action="store_true", help="require a CPU Vulkan adapter")
    mode.add_argument("--hardware", metavar="NAME", help="exact discrete Vulkan adapter name")
    parser.add_argument("--out", type=Path, required=True, help="new output directory")
    parser.add_argument("--smoke", action="store_true", help="one short validation round")
    parser.add_argument("--compare-leaf", action="store_true",
                        help="pair root and cached traversal on checker, random and sparse scenes")
    parser.add_argument("--order-seed", type=int, default=0xB05)
    parser.add_argument("--notes", help="clock settings, workload, power and thermal conditions")
    args = parser.parse_args()
    if args.hardware is not None and not args.hardware.strip():
        parser.error("hardware name must be nonempty")
    try:
        run(args)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"B05 failed: {error}\n")


if __name__ == "__main__":
    main()
