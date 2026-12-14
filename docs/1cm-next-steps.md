# Centimetre development — next steps and session handoff

## Current checkpoint · 14 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Committed and pushed implementation | [d84490933d8c769e2234f2739dc90b28e2336851](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d84490933d8c769e2234f2739dc90b28e2336851), tree `47219ddeb42111fb77caef3b0440be8e739aa493` |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [B05 release benchmark](1cm-b05-bench-checkpoint.md), [hosted workflow](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49248913153), [earlier whole-region and Q12 checks](1cm-resident-checkpoint.md) |
| Workspace | The pushed documentation-only follow-up contains this handoff and execution checkpoint. No other changes remain. Logs, build products and raw samples stay outside Git. VoxelFluids is untouched |

## Completed work

A [dedicated measurement path](1cm-b05-bench.md) now verifies a full
CPU oracle and pinned checksum before timing each fixed scene. It
retains four Q12 batches and their immutable uploads. The reporting
script launches five fresh processes per scene with seeded pair order,
300 warmup submissions and 1,800 measured submissions each. Hit
captures, timing readbacks, report writes and per-frame packet
uploads are outside the timed loop. It records host intervals, optional
device intervals and setup costs separately.

The [B05 correctness fixture](1cm-b05.md) keeps its CPU-only adapter
selection and storage-limit checks. The new hardware mode and the
existing material check share a strict named discrete Vulkan selector
requiring `SHADER_INT64`. No shader, material, geometry, viewer
controls or runtime density changed.

## Reproduce

With a process-local CPU driver selected as described in the
[benchmark guide](1cm-b05-bench.md#run), use a fresh output directory.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
python -B scripts/test_cm_b05_bench.py
python -B scripts/cm_b05_bench.py --software --out D:\Lithium-Build\b05-software
cargo run --locked --release -p lithium-render --example cm_b05 -- --full-if-supported
```

The [viewer](1cm-viewer.md) still starts with the diagnostic frame and
bars. V selects registry-checked materials, L toggles directional light
and P switches palettes. Use a fresh shell with no driver overrides.

Use a process-local Cargo output directory. Launch from the repository
root with exclusive graphics access.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --release --locked -p lithium-render --example cm_viewer
```

WASD and E/Q move. Use arrows or left-click and mouse motion to look.
Escape releases capture. `=` and `-` change FOV, brackets change range
and R resets the camera. T toggles the 4 cm bar, M switches missing data,
B switches the probe budget and F5 recreates the surface.

For the physical check use a fresh shell with no software driver
overrides. Check NVIDIA and Windows GPU engine activity first.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --locked --release -p lithium-render --example cm_hardware_check -- "NVIDIA GeForce RTX 3070 Ti"
```

## Verification on `d844909`

See the [execution checkpoint](1cm-b05-bench-checkpoint.md) for
commands and detailed results.

- Windows `scripts/check.sh` passed on an LF archive verified against
  the source tree, including formatting, Clippy, 1,750 workspace
  tests passed, zero failed, 98 ignored and the default pack.
  All eleven B05 tests and seven Python reporting tests passed.
- Windows SwiftShader repeated 5,120 whole-region records and 1,152
  seam hits. The new smoke runs passed with device timestamps on both
  SwiftShader and Mesa llvmpipe. WSL also passed the release native
  material fixture, including 4,941 results and 9,882 color/status
  pairs. The initial WSL layer offset type error was corrected.
- The WSL release protocol recorded 9,000 completed submissions per
  scene on the native Int64 software device. Mean wall time and p99
  were 11.764 and 17.465 ms for checkerboard, 7.022 and 11.932
  ms for random layers. These are software timings on a shared host.
- Both [hosted jobs](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49248913153) passed on the exact implementation.
  Linux recorded 1,752 workspace passes, zero failures and
  98 ignored. The workflow also checked both native benchmark
  smoke scenes and required the explicit full-binding outcome.
- All 48 RTX samples showed active encoding, with 28–79% total GPU
  utilization. No physical GPU dispatch ran. Native Int64 with full
  residency on the same adapter remains open.

## Next actions and acceptance

1. **Record native RTX correctness during an exclusive interval.** Use
   the release command above. Capture the exact source revision, adapter,
   Vulkan backend, driver, enabled `SHADER_INT64`, storage and dispatch
   limits. Require 4,941 exact results and points, nonzero wide products
   and 9,882 color/status pairs with unchanged geometry. Keep software
   and physical results separate.
2. **Exercise the native Windows viewer.** Check controls, focus,
   cursor release, rejected range recovery, V/L/P, F5, minimize/restore
   and DPI changes where available. Capture diagnostic, unlit and
   shaded images from the same pose. Require stable silhouettes and
   unchanged unresolved overlays. A light-only draw must reuse the
   retained image. Record the surface format and scale factors.
3. **Establish physical B05 timing.** With sustained exclusive access
   and an uncontended host, use `python -B scripts/cm_b05_bench.py
   --hardware "NVIDIA GeForce RTX 3070 Ti" --out D:\Lithium-Build\b05-rtx`
   on a clean revision. Record thermal and power conditions, driver,
   clocks, settings and background workloads. Require two correct
   checksums in every pair and 9,000 measurements per scene. Retain
   all raw data and report mean and p99 wall and device intervals.
4. **Evaluate one previous-leaf reference per ray.** Use the
   [Texel Atlas findings](1cm-texel-atlas.md) to design a controlled
   comparison with the baseline. Keep traversal semantics identical
   on native and baseline arithmetic, including corrupt snapshots,
   minimum probe counts, one-probe-short exhaustion and all 1,152
   seam hits on capable adapters. Add a sparse long-ray workload and
   measure cache overhead on the seeded dense scene. Use interleaved
   variants with separate checksums and retain a change only with
   demonstrated benefit.
5. **Cover both full residency and native arithmetic together** on
   a CPU Vulkan adapter supporting both features when available. Check
   both device feature logs, all 5,120 original records and all 1,152
   seam hits. Keep B01 and B03 open until larger windows can represent
   those scenes faithfully.

Keep the [R0 baseline](1cm-fork-preparation.md) gate in place before a
runtime density change. The application still uses 16 cells per metre.
Apple runtime behavior, forced driver loss and mixed-monitor transitions
remain unverified. No user design decision is required for these checks.

## End-of-session record

Update this handoff every session. Record the branch, exact implementation
revision, commit and push status, actual commands and results, unrun or
failed checks and why, remaining workspace changes, decisions and ordered
next actions with acceptance criteria. Link the checkpoint for that source
and distinguish later evidence-only commits. Include next steps in the
closing response.
