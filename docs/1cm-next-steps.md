# Centimetre development — next steps and session handoff

## Parallel tree research · 14 December 2026

Branch: `research/procedural-trees`, based on
`1c59567eab2bd7c73543dc3803f297533180d55a` from
`hard-fork/1cm-foundation`. The source revision below remains the engine
checkpoint; this research branch does not advance its implementation gates.

Published research commit: `d8bdecccc5682bdb876de815791eeeab8add8370`,
tree `7005e5c025309398c53aefd48ca8a9dc9ae5f155`. The remote branch was
verified at that commit with byte-identical files to the checked local tree.
This publication record is a later documentation-only follow-up. No merge or
force-push was performed.

The [procedural tree research](research/procedural-trees.md) compares
architectural rules, space colonization, self-organizing growth and reference
fitting. It proposes explicit English-oak and coast-redwood profiles, six
specimen targets, a stable branch graph, physically sized foliage, and bounded
hierarchical voxelization for a 10,000-variant catalogue. The source audit
records the existing metre-space generator, coarse oak foliage dimensions,
current centimetre APIs, and the 10.24 m-per-axis GPU preview limit.

This checkpoint changes documentation only. No new trees have been generated,
and no runtime code, content settings or shaders have changed. The local
`bash scripts/check.sh` attempt stopped at `cargo fmt` because Cargo is not
installed. Rust checks and GPU validation remain unrun for this research
branch; previous engine results below are historical evidence for their named
revision, not a new test run.

Documentation checks passed for 52 local links across the three changed
documents, balanced code fences, whitespace and dimensional arithmetic.
`git diff --check` passed. The research proposal received separate source/API
and algorithm reviews; their two wording refinements are included.

Next tree work, independently of the engine tasks below:

1. Implement stable branch/bud IDs and explicit physical profiles in an
   isolated `lithium-gen` module. Require valid topology and repeatable hashes.
2. Generate the three oak and three coast-redwood fixture recipes, with
   leafless and foliated previews. Compare the simple scaffold against
   constrained crown growth before expanding the algorithm.
3. Produce one native 1 cm branch-junction crop and one foliage/spray crop.
   Check exact occupancy, negative coordinates and adjacent-region agreement.
4. Measure graph, leaf and scratch memory before designing the bounded bulk
   importer and baking representative full-size trees. Keep larger-scene
   renderer work separate; the current GPU window cannot hold those trees.

## Current checkpoint · 13 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Pushed implementation | [779d95891b7eeff3e87e64a532318080b0cdef77](https://github.com/Officialy/Lithium-Voxel-Engine/commit/779d95891b7eeff3e87e64a532318080b0cdef77), tree `9d699f458365a19ee0e4f1c65e41e8bb015b3b05` |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [Lighting and recovery](1cm-lighting-checkpoint.md), [hosted run 49178396978](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49178396978) and [unlit baseline](1cm-unlit-viewer-checkpoint.md) |
| Workspace | Documentation follow-up only. The handoff, both checkpoints and the range-control clarification are separate from the tested implementation. Generated captures and logs remain ignored. No independent VoxelFluids changes |

## What works

The [viewer](1cm-viewer.md) starts in diagnostic mode. Press **V** for
registry-checked materials, **L** to switch directional light on or off
and **P** to switch the palette. V remembers the lighting selection.
A lighting change draws from the retained material color and status.
The six directional gains use the actual signed entry faces. Initial
and tied hits keep their unlit colors. Pending, exhausted and invalid
results keep their diagnostic patterns. No extra image is allocated.

Rejected resizes preserve the last accepted image. Repeated **[** presses
can reduce the attempted range across several redraws. A rejected
increase rolls back to the accepted range. An expose preserves retry
state and restoring the original size clears it. The named Vulkan checker
now validates two material tables as well as the exact Q12 geometry.

## Reproduce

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

## Actual verification on `779d958`

- The Windows release workspace and six centimetre examples built.
  Git Bash `scripts/check.sh` on the verified LF archive passed
  formatting, all-target Clippy, 1,735 Windows workspace tests with
  0 failed and 98 ignored, and the separate default-pack check.
- `cargo test --locked -p lithium-render --example cm_viewer` passed
  18 host tests. The `--lib cm_gpu::` filter passed 36. The standalone
  foundation executable built by `rustc --edition=2024 --test
  scripts/cm_foundation.rs` passed 61. `python scripts/metal_check.py`
  passed 59 translation and pattern checks.
- SwiftShader on Windows used the compatibility arithmetic. The ignored
  example and `cm_gpu::gpu_tests` runs with `--test-threads=1` passed
  six viewer and 14 query suites. Four preview hashes matched their
  previous values. The discrete CLI rejected the CPU-only loader.
- The native CPU Vulkan fixture passed in WSL with 4,941 exact queries
  and points, 5,256 wide component products and 9,882 color/status pairs.
- Both hosted jobs passed on `779d958`. Linux recorded 1,737 passed,
  0 failed and 98 ignored. The 61 standalone tests, pack check, 59 Metal
  checks, 14 baseline query suites, six viewer suites, seven required
  native Int64 cases and four capture hashes passed.
- The WSL release viewer passed the isolated X11 window check
  with 42 captures and native shader Int64 on CPU Vulkan.
- The separate release `measure_serial_camera_updates` diagnostic sample
  on WSL llvmpipe recorded 35.46 ms mean and 41.15 ms p99 under host
  load. No physical-device or directional-mode timing is inferred.
- The guarded RTX 3070 Ti check recorded 205 samples without exclusive
  access. Separate checks also showed concurrent 3D and video workloads.
  Hardware execution is pending. No competing process was stopped.

See the [execution checkpoint](1cm-lighting-checkpoint.md) for commands,
exact job links, capture hashes and environment limits.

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
3. **Prepare the [R4 benchmark fixtures](project-bible/validation/15-benchmark.md).**
   Start with B05, which fits one 5.12 m region. Require deterministic
   checkerboard and random-material queries, CPU parity, bounded
   admission and explicit memory accounting. Keep B01 and B03 open
   until their larger scenes can be represented faithfully. Record
   correctness captures separately from release timings.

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
