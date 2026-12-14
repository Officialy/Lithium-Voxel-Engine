# Centimetre development — next steps and session handoff

## Current checkpoint · 14 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Pushed implementation | [b7f0eeb6403893b63676595fc677d307a1022ed9](https://github.com/Officialy/Lithium-Voxel-Engine/commit/b7f0eeb6403893b63676595fc677d307a1022ed9), tree `a2f1372ce324a73aeeb7e62f67e5ec021e5b8676` |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) is open in draft. No merge or force-push |
| Evidence | [Whole-region B05 and native Q12](1cm-resident-checkpoint.md), [hosted run 49239634556](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49239634556) and [bounded B05](1cm-b05-checkpoint.md) |
| Workspace | The pushed documentation follow-up contains the handoff, execution record and research note. No other changes remain. Captures and build output stay outside Git. VoxelFluids is untouched |

## What works

[Q12 traversal](1cm-perspective.md#exact-arithmetic-and-bounds) now
uses native u64 crossing products whenever the device has enabled
`SHADER_INT64`. The exact baseline comparator remains available.
Both share one traversal body and the same 48-byte inputs and hits.
Material and surface passes keep their existing registry and buffer
ownership checks.

The [B05 fixture](1cm-b05.md) keeps the 128 MiB refusal and four-layer
checks. An optional second CPU Vulkan device requests an exact
138,495,320-byte binding. The full upload must reproduce all 5,120
random records byte for byte. Another 1,152 rays start in air, cross
the internal Z seams and hit the adjacent occupied cell. No adapter
limit changes apply to the main application.

## Reproduce

Use an isolated Vulkan CPU driver for B05. Set `VK_DRIVER_FILES` and
`VK_ICD_FILENAMES` for this shell only to the CPU driver's JSON path.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo test --locked -p lithium-render --example cm_b05
cargo run --locked --release -p lithium-render --example cm_b05
cargo run --locked --release -p lithium-render --example cm_b05 -- --full
```

The last command fails explicitly on adapters below the required limit.
Use `--full-if-supported` to report the unsupported case and keep the
bounded results. All other failures remain errors.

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

## Actual verification on `b7f0eeb`

See the [execution checkpoint](1cm-resident-checkpoint.md) for exact
commands, limits, failures, recovery and logs.

- Windows `cargo build --locked --release`, seven examples and Git Bash
  `scripts/check.sh` passed. The workspace had 1,746 passed, zero failed
  and 98 ignored. The standalone suite passed 64 tests and
  `python scripts/metal_check.py` passed all 60 checks.
- Windows SwiftShader passed the 14 query and six viewer suites, four
  preview hashes and all three B05 modes. `--full` verified 5,120
  byte-identical random records and 1,152 seam hits without Int64.
- WSL lavapipe enabled native Int64. Three Q12 suites passed, including
  parity on 66 adversarial records. The software hardware-check fixture
  verified 4,941 results and points, 5,256 wide products and 9,882
  color/status pairs. Bounded B05 passed. The 128 MiB limit caused
  the expected strict refusal and conditional skip. The release viewer
  passed 42 Xvfb capture checks at 1.5 scale including ten unchanged
  reference views.
- Both hosted jobs passed on the exact implementation. Linux had
  1,748 workspace passes, zero failures and 98 ignored. The logs confirm
  64 standalone tests, 60 Metal checks, 14 query and six viewer suites,
  ten required Int64 cases, four preview hashes and both B05 checksums.
  The full binding was explicitly skipped on the 128 MiB adapter.
- The RTX 3070 Ti was busy during two sampling windows totaling
  270 samples and a later spot check. No physical dispatch ran. Native
  Int64 and full residency were tested on separate software adapters.

## Research

The [Texel Atlas review](1cm-texel-atlas.md) includes an independent
integer replay matching both B05 checksums. Consecutive lookups in the
same mixed leaf accounted for 69.62% of checkerboard visits and 0.41%
of seeded random visits. Test cache overhead on both scenes once
release measurements are available. Viewer palette packing would save
at most 675 KiB at the current internal resolution cap. Neither idea
changes the full snapshot binding requirement. No renderer behavior
changed as a result of this research.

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
3. **Build a release measurement path separate from B05 correctness.**
   Use the [R4 benchmark protocol](project-bible/validation/15-benchmark.md).
   Retain a fixed packet sequence, reuse query buffers and verify one
   untimed capture before measuring. Separate cold construction, upload,
   GPU execution and queue latency. Record adapter, seed, clock settings,
   memory and raw samples. Require warmup and five independent runs.
   Report unavailable counters explicitly. Keep per-frame readbacks
   and oracle checks outside the measured path.
4. **Cover both full residency and native arithmetic together** on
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
