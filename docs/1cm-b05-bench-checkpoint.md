# B05 trace timing checkpoint · 14 December 2026

The tested implementation on `hard-fork/1cm-foundation` is
[d84490933d8c769e2234f2739dc90b28e2336851](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d84490933d8c769e2234f2739dc90b28e2336851),
tree `47219ddeb42111fb77caef3b0440be8e739aa493`. The session handoff and this execution
record follow in a documentation-only commit. The [previous checkpoint](1cm-resident-checkpoint.md)
covers the whole-region and native Q12 work on `b7f0eeb`.

## Scope

[Serial trace timing](1cm-b05-bench.md) uses the same two V1 scenes
and exact CPU oracle as [B05 correctness](1cm-b05.md). A sample is one
completed submission of four passes over 5,120 retained packets.
The benchmark adds no shader variant. This is the baseline for the
[leaf reuse investigation](1cm-texel-atlas.md). The timing path makes
no claim about display FPS, a physical GPU or a cache speedup.

## Local verification

Windows used `D:\Lithium-Build` for Cargo output. For CPU Vulkan
the process-local driver variables selected only Chrome SwiftShader.

```powershell
python -B scripts/test_cm_b05_bench.py
cargo fmt --all -- --check
cargo test --locked -p lithium-render --example cm_b05
cargo clippy --locked -p lithium-render --example cm_b05 --example cm_hardware_check -- -D warnings
cargo build --locked --release -p lithium-render --example cm_b05 --example cm_hardware_check
```

- The 11 B05 tests and seven reporting tests passed. The latter include
  missing device times, inconsistent wall times, mixed adapters,
  truncated results, device metadata and tail statistics. The Git Bash
  workflow syntax check passed outside the sandbox after the initial
  sandboxed process failed to start.
- The release executable with `--full-if-supported` passed all 5,120
  full-region matches and 1,152 seam hits. Under the CPU-only loader
  both `cm_hardware_check` and `cm_b05 --bench checker --hardware`
  rejected the exact RTX name. No fallback occurred.
- `python -B scripts/cm_b05_bench.py --software --smoke` passed both
  eight-sample runs on SwiftShader with timestamps and the baseline
  comparator. An earlier WSL compile caught an incorrect signed
  conversion for the layer offset. The corrected smoke suite passed
  on Mesa llvmpipe with native Int64 and timestamps. Smoke measurements
  are excluded from the release statistics.
- WSL `cargo test --locked --release -p lithium-render --example
  cm_hardware_check native_fixture_on_software_vulkan -- --ignored
  --nocapture --test-threads=1` passed. The CPU Vulkan device enabled
  native Int64 and checked 4,941 results and surface points, 1,752 hits,
  5,256 wide component products and 9,882 color/status pairs.
- Git Bash `scripts/check.sh` passed on the LF archive of the exact
  tested tree under `D:\Lithium-Build\cm-tmp\check-b05-bench\source`.
  The byte comparison covered 1,435 tracked entries including 22
  symlinks, with zero differences. Formatting, all-target Clippy and
  the separate default pack check passed. The workspace recorded
  1,750 passes, zero failures and 98 ignored.

## Hosted checks

[Workflow 49248913153](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49248913153)
passed both jobs on the tested commit. The
[standalone job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49248913153/job/151513726752)
passed 64 tests. The
[integrated job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49248913153/job/151513726321)
passed the seven reporting tests and `scripts/check.sh` with 1,752
workspace passes, zero failures, 98 ignored and the separate pack check.

The software driver passed all 14 query and six viewer suites, the
ten native Int64 cases and four preview hashes. The logs confirmed
66 adversarial Q12 records and an explicit B05 full-binding skip at
134,217,728 bytes. Both benchmark smoke scenes passed on the native
Int64 device with eight measured submissions and working timestamps
each. Naga passed 60 Metal translation and pattern checks. Hosted
debug smoke runs are excluded from performance results.

## Release run on WSL CPU Vulkan

The first suite recorded a dirty checkout under WSL. Windows Git uses
`core.autocrlf=true` here. WSL initially used its default. Replacing
CRLF with LF in memory restored the exact Git blob hashes for all
1,321 paths WSL flagged. A process-local setting matching Windows
then produced zero status entries. The first suite is excluded.
Neither the checkout nor either Git configuration was rewritten.

The reported suite used a fresh directory under `D:\Lithium-Build\cm-unlit`
after all local Lithium compilation and workspace testing finished.
The Linux Cargo target remained in that same D: subtree. Both
`VK_DRIVER_FILES` and `VK_ICD_FILENAMES` were set to
`/usr/share/vulkan/icd.d/lvp_icd.json`. Git and Cargo options were
scoped to the measurement process.

```sh
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=true GIT_OPTIONAL_LOCKS=0
export CARGO_NET_OFFLINE=true
python3 -B scripts/cm_b05_bench.py --software \
  --out /mnt/d/Lithium-Build/cm-unlit/b05-d844909-clean \
  --notes "WSL2 CPU-only lavapipe, default host clock policy unchanged, Windows RTX busy with separate 3D and video encoding, no physical dispatch by this suite. Shared host, no CPU affinity or thermal controls."
```

The clean manifest identifies Rust 1.100.1, the tested revision and
lockfile SHA-256 `737b7d669ad44da63ec621c70a05023d1cf7bcf31838cc4010be19ef0223b4fa`.
The adapter was Vulkan llvmpipe, LLVM 20.1.2, 256 bits, driver
Mesa 25.2.8-0ubuntu0.24.04.2 on an AMD Ryzen 9 3900X under WSL2.
The device enabled Int64 and both timestamp features with a 1 ns
period. WSL reported 33,609,101,312 bytes of system memory. The
software adapter uses host memory. No dedicated VRAM, clock readings or throttling counters
were measured for this software device.

Order seed 2821 yielded random/checker, random/checker,
checker/random, random/checker and random/checker. Each run verified
all 5,120 records before warming up. The checkerboard checksum was
`ed74fd3a1f2e0140` and the random checksum was `bca1ae4e6f0754f6`.
After 300 warmups per process, the ten processes recorded 18,000
measured submissions, each with four trace passes. The following
pooled times are milliseconds per submission on this shared host.

| Scene | Interval | Mean | Median | p95 | p99 | Max |
|---|---|---:|---:|---:|---:|---:|
| Checkerboard | Completed wall | 11.7642 | 11.4653 | 13.7887 | 17.4654 | 97.3907 |
| Checkerboard | Device trace | 9.9047 | 9.6350 | 11.6231 | 15.0835 | 95.1520 |
| Checkerboard | CPU encode | 0.0876 | 0.0843 | 0.1174 | 0.1623 | 0.7771 |
| Checkerboard | CPU submit | 0.0686 | 0.0663 | 0.0852 | 0.1345 | 0.8586 |
| Checkerboard | CPU wait | 11.6080 | 11.3056 | 13.6292 | 17.3024 | 97.2320 |
| Random layers | Completed wall | 7.0216 | 6.6812 | 9.4651 | 11.9316 | 33.1769 |
| Random layers | Device trace | 5.1661 | 4.8790 | 7.0933 | 9.6707 | 31.3924 |
| Random layers | CPU encode | 0.0963 | 0.0916 | 0.1309 | 0.1831 | 2.8203 |
| Random layers | CPU submit | 0.0687 | 0.0652 | 0.0850 | 0.1391 | 7.4460 |
| Random layers | CPU wait | 6.8567 | 6.5173 | 9.2769 | 11.7476 | 32.9403 |

The device interval overlaps the host timings. Comparing these scenes
does not isolate the cost of one codec. Their ray lengths, access
patterns and number of retained snapshots also differ.

| Run | Scene | Wall mean | Wall p99 | Device mean | Device p99 |
|---:|---|---:|---:|---:|---:|
| 1 | random | 7.2246 | 12.9408 | 5.3184 | 10.0570 |
| 2 | checker | 12.0526 | 21.3794 | 10.1206 | 16.9348 |
| 3 | random | 6.3091 | 8.4774 | 4.6463 | 6.4510 |
| 4 | checker | 11.5974 | 14.3213 | 9.7707 | 12.1609 |
| 5 | checker | 11.2404 | 13.4162 | 9.4943 | 11.4360 |
| 6 | random | 7.1560 | 11.0593 | 5.2518 | 8.9880 |
| 7 | random | 6.8791 | 9.7196 | 5.0618 | 7.4319 |
| 8 | checker | 11.9672 | 16.2992 | 10.0965 | 14.3513 |
| 9 | random | 7.5395 | 13.6657 | 5.5524 | 11.2043 |
| 10 | checker | 11.9634 | 17.0044 | 10.0412 | 14.6085 |

A separate read of all ten CSV files verified every frame index,
both pinned checksums in each pair, positive device intervals and
all pooled means, nearest-rank quantiles, maxima and slowest-1% rates.
The raw samples, manifest and summary remain local under
`D:\Lithium-Build\cm-unlit\b05-d844909-clean`. The SHA-256 of
`summary.json` is `18d1c6f13117ae07690dd26d99bf3a26f25335f9cdca332ab1269ab50b6c549c`.

## Hardware boundary

The named hardware check remained armed for 48 samples from 08:48 to
08:52 UTC on the NVIDIA GeForce RTX 3070 Ti, driver 621.47. The
`nvidia-smi` samples showed 28–79% overall utilization and 10–20%
encoder utilization. None qualified for the next idle-engine check.
No physical dispatch ran and no competing process was stopped.
Native Int64 and full Raw8 residency remain demonstrated on different
software adapters. Native Windows window interaction, mixed-monitor DPI,
forced driver loss, Apple runtime checks and physical performance
remain open. The main renderer still uses 16 cells per metre.
