# Centimetre development — next steps and session handoff

## Current checkpoint · 14 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Committed and pushed implementation | [ecc632ac80e7cacee96fb63ba273899858a7800c](https://github.com/Officialy/Lithium-Voxel-Engine/commit/ecc632ac80e7cacee96fb63ba273899858a7800c), tree `1b2d3f4d7f7c2b6d3e4cdb97c42eb136b4f12bac` |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [B05 last-leaf comparison](1cm-leaf-cache-checkpoint.md), [hosted workflow](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49258870582), [earlier whole-region and Q12 checks](1cm-resident-checkpoint.md) |
| Workspace | The pushed documentation-only follow-up contains this handoff and execution checkpoint. No other changes remain. Logs, build products and raw samples stay outside Git. VoxelFluids is untouched |

## Completed work

The first [Texel Atlas experiment](1cm-texel-atlas.md) now has an
opt-in Q12 pipeline. It retains the previous mixed leaf only while
the same ray remains inside its aligned 8³ cells. Every material
still passes the decoder and consumes its full logical probe budget.
Changing pipelines on the same upload retains the packet and hit
buffers, bindings and receipt identity. The default stays at the root.

[B05](1cm-b05.md) adds long rays through a 64 cm band with one
occupied cell per leaf. Both traversal modes must return identical
records for each scene and when given one probe too few. A new
[paired release protocol](1cm-b05-bench.md#compare-last-leaf-reuse)
checks the complete CPU reference before timing each process.
Reuse helped consistently on checkerboard and sparse rays. The
random workload gave mixed results. The viewer and main application
keep their previous behavior.

## Reproduce

With a process-local CPU driver selected as described in the
[benchmark guide](1cm-b05-bench.md#run), use a fresh output directory.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
python -B scripts/test_cm_b05_bench.py
python -B scripts/cm_b05_bench.py --software --compare-leaf --out D:\Lithium-Build\b05-leaf-software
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

## Verification on `ecc632a`

See the [execution checkpoint](1cm-leaf-cache-checkpoint.md) for
commands, environment, exact results and timing distributions.

- Windows ran `cargo test --locked -p lithium-render --example cm_b05`
  and `python -B scripts/test_cm_b05_bench.py` with 13 and 12 passes.
  `python scripts/metal_check.py` passed all 62 checks, including both
  arithmetic modes with the cache enabled.
- `scripts/check.sh` passed 1,752 workspace tests with zero failures
  and 98 ignored, plus fmt, all-target Clippy and the pack check.
  A first run failed the session step timing assertion during a WSL
  build. It passed five isolated reruns and the full repeat unchanged.
- Windows SwiftShader passed all 14 explicit centimetre suites and
  `cm_b05 --full`. Both traversal modes matched on 15,360 full and
  15,360 reduced budgets, then 5,120 full-region records and 1,152
  seam hits on a second device. SwiftShader used baseline arithmetic.
- WSL Mesa enabled native Int64 and passed the same bounded B05
  checks, three explicit Q12 suites and the registry-checked fixture
  with 4,941 results and points and 9,882 color/status pairs. Its
  binding limit of 134,217,728 bytes caused an explicit full-region skip.
- Both [hosted jobs](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49258870582) passed on the implementation.
  Linux recorded 1,754 workspace passes, zero failures and 98 ignored.
  All six native smoke cases, four preview hashes and 62 Metal checks
  passed.
- On the clean WSL release build, all 54,000 samples were verified
  from 30 CSVs. Last-leaf reuse reduced mean wall time by 15.19% for
  checkerboard and 10.76% for sparse over five pairs each. The random
  mean fell 2.47% overall but rose in three pairs. These are CPU
  Vulkan results on a shared host.
- The RTX 3070 Ti showed active video encoding in all 48 samples
  and in later spot checks. No physical dispatch or interactive
  Windows check ran. No other client was stopped.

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
3. **Measure physical B05 traversal.** With sustained exclusive access
   and an uncontended host, run the paired protocol on a clean revision.

   ```powershell
   $env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
   python -B scripts/cm_b05_bench.py --hardware "NVIDIA GeForce RTX 3070 Ti" --compare-leaf --out D:\Lithium-Build\b05-leaf-rtx
   ```

   Confirm three checksums in both modes, 15 valid pairs, 9,000
   samples per scene and mode, mean and p99 for wall and device time.
   Record driver, power, clocks and background workloads. Capture
   registers, spills and active threads separately where available.
   Keep root traversal as the default unless repeated hardware runs
   show a gain across representative scenes with identical records.
4. **Cover both full residency and native arithmetic together** on
   a CPU Vulkan adapter supporting both features when available. Check
   both device feature logs, all 5,120 original records and all 1,152
   seam hits. Keep B01 and B03 open until larger windows can represent
   those scenes faithfully.
5. **If hardware remains busy, test deferred palette lookup** as a
   viewer-only experiment. Preserve the raw material outputs. Require
   exact presented pixels across unlit, lit and diagnostic views,
   invalid IDs and both color transfers. Verify that a palette change
   reuses geometry. Compare storage and frame cost at native size and
   when upscaling before retaining an alternative path.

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
