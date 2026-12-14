# Centimetre development — next steps and session handoff

## Current checkpoint · 14 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Committed and pushed implementation | [9f7f23671f6c6a5c0fe720d0605ad8d10ad642f6](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9f7f23671f6c6a5c0fe720d0605ad8d10ad642f6), tree `1bd59fe81613df0195febc5f9692b54dc094ae7f` |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [Indexed viewer comparison](1cm-indexed-checkpoint.md), [hosted workflow](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49266533706), [previous B05 comparison](1cm-leaf-cache-checkpoint.md) |
| Workspace | The pushed documentation-only follow-up contains this handoff and execution checkpoint. No other changes remain. Logs, build products and raw samples stay outside Git. VoxelFluids is untouched |

## Completed work

The second [Texel Atlas experiment](1cm-texel-atlas.md) is available
through `cm_viewer --indexed`. The default diagnostic view and raw
material output are unchanged. Each indexed material pixel stores
the checked ID and existing flags in one R32Uint texel. Presentation
reads the active palette. A palette-only change queues a 1,024-byte
write and redraws without reconstructing points or resolving the
image again. The viewer saves 300 KiB at its initial resolution and
675 KiB at its cap. The [API](1cm-materials.md#indexed-presentation)
also permits a batch to replace its output kind on a retained trace.

Keep indexed lookup opt-in. It saved four bytes per internal pixel
and consistently shortened palette changes under CPU Vulkan. The
moving-frame means were within 0.2% of the raw path. The measurements
do not establish a hardware frame-time improvement.

## Reproduce

Use a fresh shell without software driver overrides for hardware
work. Launch the [viewer](1cm-viewer.md) from the repository root
with exclusive graphics access. Omit `-- --indexed` for the raw path.
Both modes start in diagnostics. V switches to materials, L toggles
directional lighting and P switches palettes.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --release --locked -p lithium-render --example cm_viewer -- --indexed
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

See [the paired comparison](1cm-palette-bench.md) for the
CPU-only release command, output format and driver isolation.

## Verification on `9f7f236`

[Execution details](1cm-indexed-checkpoint.md) include the exact
commands, limits, captures and measurement protocol.

- Windows Git Bash ran `scripts/check.sh` on a byte-verified LF
  archive of the source tree. All 1,753 workspace tests passed with
  zero failures and 100 ignored. Formatting, all-target Clippy and
  the default pack check passed. The initial focused Clippy run
  flagged three test iterators, corrected before commit.
- Windows SwiftShader passed four material suites and seven viewer
  tests. WSL llvmpipe passed eight release viewer tests with native
  Int64 enabled for the indexed and unlit viewer suites. All four
  native material suites and the 4,941-result registry fixture passed
  on Mesa. All 62 Metal checks passed.
- Two Xvfb window runs of the same release binary passed, one per
  mode. All 36 deterministic screenshots matched. A previous raw run
  timed out waiting for a resize title. Both modes passed after the
  harness checked the actual client sizes. The first cause is unknown.
- Five clean release runs completed 9,000 pairs on CPU Vulkan.
  An independent CSV check verified all 18,000 frame times. Mean
  palette-change time fell from 3.475 to 2.360 ms at 320×240 and
  from 4.109 to 2.838 ms at 960×720. Moving means rose by 0.08%
  and 0.16% respectively.
- Both [hosted jobs](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49266533706) passed on the implementation.
  The logs confirm 64 standalone passes, 1,755 Linux workspace passes,
  zero failures, 100 ignored, both indexed arithmetic paths and four
  unchanged preview hashes.
- The RTX 3070 Ti showed active encoding in all 48 samples. No
  physical dispatch, native Windows window or hardware timing ran.
  No competing client was stopped.

## Next actions and acceptance

1. **Record native RTX correctness during an exclusive interval.** Use
   the release command above. Capture the exact source revision, adapter,
   Vulkan backend, driver, enabled `SHADER_INT64`, storage and dispatch
   limits. Require 4,941 exact results and points, nonzero wide products
   and 9,882 color/status pairs with unchanged geometry. Keep software
   and physical results separate.
2. **Exercise the native Windows viewer.** Check both modes, controls, focus,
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
5. **Prepare B01 if hardware remains busy.** Quantify the root grid,
   packet bounds, extra storage and arithmetic required for the
   [120 × 120 m layered plane](project-bible/validation/15-benchmark.md)
   at each prescribed camera distance. Prove containment and translated
   hit equivalence at the world edge before adopting a separate wide
   query path. Preserve V1 limits and refusals. A cropped plane cannot
   stand in for the full B01 or B09 fixtures.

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
