# Centimetre development — next steps and session handoff

## Current checkpoint · 14 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Pushed implementation | [bc6484e91e42affb014bd30774aae85882ab657d](https://github.com/Officialy/Lithium-Voxel-Engine/commit/bc6484e91e42affb014bd30774aae85882ab657d), tree `7ebb1be80fea523fe5b7aabda1beaf71ab9483d6` |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [B05 execution](1cm-b05-checkpoint.md), [hosted run 49186462241](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49186462241) and [previous viewer checkpoint](1cm-lighting-checkpoint.md) |
| Workspace | The handoff and execution record are a documentation-only follow-up. No other checkout changes remain. Build products and captures stay out of Git. VoxelFluids is untouched |

## What works

The [B05 fixture](1cm-b05.md) materializes a complete 5.12 m
checkerboard and seeded random-material region in turn. The new
[Tree64 generator](1cm-tree.md#whole-region-generation) stages one
8³ leaf at a time under the existing live resource budgets. It publishes
a single revision only after success.

A full checkerboard fits the default storage binding. The 138,495,320-byte
random pack must fail that check and preserve the previous GPU results.
Four independent 128 cm Z layers cover the random queries. All rays
stay in their layer and use the complete CPU scene as their reference.
The 10,240 results include exact hits, misses, signed entry faces,
rational times and minimum probe allowances. Timings, general cross-layer
rays and full Raw8 residency are outside this fixture.

## Reproduce

Use an isolated Vulkan CPU driver for B05. Set `VK_DRIVER_FILES` and
`VK_ICD_FILENAMES` for this shell only to the CPU driver's JSON path.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo test --locked -p lithium-render --example cm_b05
cargo run --locked --release -p lithium-render --example cm_b05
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

## Actual verification on `bc6484e`

- Windows `cargo build --locked --release` and the release viewer,
  hardware checker and B05 example built. Git Bash `scripts/check.sh`
  passed on the byte-verified LF archive, including formatting,
  all-target Clippy, 1,743 Windows tests, 0 failed, 98 ignored and
  the extra default-pack check. All 64 standalone foundation tests and
  59 Metal translation and pattern checks passed.
- `cargo test --locked -p lithium-render --example cm_b05` passed five
  host tests after refreshing stale core dev artifacts. The release
  B05 run passed on both Windows SwiftShader and WSL llvmpipe. The
  same 10,240 exact results and checksums passed on hosted llvmpipe.
- Windows CPU Vulkan passed 14 query and six viewer suites and
  reproduced all four preview hashes. Native Int64 ran separately on
  WSL llvmpipe through `native_fixture_on_software_vulkan`, verifying
  4,941 results and points, 5,256 wide products and 9,882 color/status
  pairs. The named CLI rejected the CPU-only Windows loader.
- The hosted standalone and integrated jobs passed on the exact source,
  including 1,745 Linux workspace tests, 0 failed, 98 ignored, seven
  required native Int64 cases and 59 Metal checks.
- Two checks of the RTX 3070 Ti recorded 240 and 60 samples with
  concurrent 3D and video workloads. No exclusive interval was found.
  Physical dispatch and native Windows interactions remain pending.
  No competing process was stopped.

The [execution checkpoint](1cm-b05-checkpoint.md) records the commands,
software adapters, counts, capture hashes and job links.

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
3. **Extend the B05 checks to a full random binding on capable devices.**
   Query adapter limits before requesting exactly the larger size for
   an opt-in run. Keep the default 128 MiB rejection and layer checks.
   Require identical results for all 5,120 existing random packets
   against the complete CPU scene, then add rays that actually cross
   the Z layer seams. Report unsupported adapters explicitly.
4. **Measure separately under the [R4 protocol](project-bible/validation/15-benchmark.md).**
   Record adapter, limits, exact seed, peak memory, allocation lifetime,
   cold and warm phases, and raw timings. Keep correctness readbacks
   outside the timing path. B01 and B03 remain open until larger
   windows can represent their full extent.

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
