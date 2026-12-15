# Centimetre development — next steps and session handoff

## Current checkpoint · 15 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Committed and pushed implementation | [e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e1e124c) (B01/B09 and the V2 query), [0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0dc1f53d8ab674bfb91e914046aa815b45fc7b2b) (wide rendering), then [d13829d](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d13829d29d4ca7c7fbb6ac1b0a8e3ce9f4aaae08), tree `092cec68b94bb5c4cccdcd6988b582c55ddffd41` (wide material pass and `--hardware`), then [5f65a90](https://github.com/Officialy/Lithium-Voxel-Engine/commit/5f65a90), tree `98978a0091d373b136d262027108a39b8b19306a` (exact B01 orbit lens), then [589e8b4](https://github.com/Officialy/Lithium-Voxel-Engine/commit/589e8b4), tree `0d892349bd98243b404f49435c8340de530cd755` (B01 CPU work counts, `cm_b01 --measure`), then [0e8fad5](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0e8fad5) (shared exact walk, `RationalLens::from_triples`) and [3e82ae1](https://github.com/Officialy/Lithium-Voxel-Engine/commit/3e82ae1), tree `41f9f56696167c0e56c134072df463e9a007abb6` (B03 stage 1, `cm_b03`), then [04d9a2b](https://github.com/Officialy/Lithium-Voxel-Engine/commit/04d9a2b), tree `4e2de8f10945d5d2533dfa11c38849cc6c4b957e` (`TreeSnapshot::export_shared` and the B03 forest, `cm_b03 --forest`), then [34e291d](https://github.com/Officialy/Lithium-Voxel-Engine/commit/34e291d), tree `2fd37f05c355b48e37cf82f05208f8245318f5c7` (`cm_b03 --hardware` and RTX forest timing) |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [First RTX 3070 Ti runs](1cm-rtx-checkpoint.md), [B01/B09 and wide rendering checkpoint](1cm-b01-checkpoint.md), [hosted workflow for e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49427914525), [hosted workflow for 0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49546747806), [hosted workflow for d13829d](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49563841061), [hosted workflow for 56d4881](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49590838254) (exact lens; printed the pinned digest on hosted Linux) |
| Workspace | No uncommitted changes remain. Logs, preview images and build products stay on D: outside Git. VoxelFluids is untouched |

## Completed work

- The [full B01/B09 fixture](1cm-b01.md) builds the 120 × 120 m
  three-layer plane at the origin and at the world edge. It counts
  292,608,000 exposed unit faces. A CPU plane oracle checks every
  entry cell, parameter and distance.
- The separate [native Int64 V2 query](1cm-b01.md#native-wide-v2-query)
  admits windows of up to 24 roots per axis and requires
  `SHADER_INT64`. V1 still admits only two roots and refuses V2 words.
- [Reusable wide rendering](1cm-wide-render.md) adds `WideQ12Batch`,
  `WideTraceReceipt`, `WideSurfacePass`, `wide_surface_point` and
  `WidePerspectiveQ12`. They reuse the V1 machinery without widening
  any V1 type. `cm_b01 --preview DIR` renders every prescribed orbit
  view at both anchors and verifies every pixel.
- `WideMaterialPass` and `wide_material_pixel` give wide traces a
  registry-checked unlit image under the V1 material contract.
  `CmDiagnostic` binds wide hits unchanged. The preview now saves the
  GPU material and diagnostic images and requires them byte-identical
  at both anchors and equal to the CPU references.
- `cm_b01 --hardware NAME` and `--preview DIR --hardware NAME` select
  only the single discrete Vulkan adapter with that exact name and
  require `SHADER_INT64`. SwiftShader refuses them, and both passed on
  the RTX.
- The first physical RTX 3070 Ti runs, on revision 86494ac, passed
  the native Q12/material fixture, B01/B09 parity and the full preview.
  The B05 last-leaf comparison ran on the same device. The native
  Windows viewer passed its controls in raw and indexed modes, and the
  user reported passing focus-loss and multi-monitor DPI tests by hand. See the
  [RTX checkpoint](1cm-rtx-checkpoint.md).
- `RationalLens` builds directions from an integer basis and a rational
  half-FOV tangent with correctly rounded arithmetic only.
  `WidePerspectiveQ12::with_lens` samples it; the V1 producer and the
  viewers keep the angle camera. Every B01 view now uses an exact lens
  with a 33/43 tangent (75.008°), and `ORBIT_DIGEST` pins the 24-view
  packets at `0x5667df38adf01389`. Windows (release and debug tests),
  WSL (release and debug tests) and the RTX gave that digest, the same
  15,053-pair parity and the same 541,728 preview pixels. All six RTX
  images are byte-identical to lavapipe's. Under WSL, debug builds of
  the four V1 frame, material, perspective and orthographic previews
  still match the workflow's pinned SHA-256 values. `scripts/check.sh`
  on an LF archive of tree `98978a0` passed 1,773 tests with 0 failed
  and 103 ignored, plus the pack check. The angle-camera test now hides its constants from the
  compiler, because folded and runtime `sin`/`tan` differed in the last
  bit under Linux.
- The [Texel Atlas notes](1cm-texel-atlas.md#regression-checks-for-b01)
  record the DDA tie and exposed-face checks adopted from the review.
  No code was imported.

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

## Verification

[Execution details](1cm-b01-checkpoint.md) list the exact commands,
adapters and results.

- Windows Git Bash ran `scripts/check.sh` on byte-verified LF archives
  of all three trees. Formatting, workspace all-target Clippy and the
  default pack check passed each time. Workspace tests passed 1,760,
  1,764 and 1,767, with 101, 102 and 103 ignored and zero failures.
- WSL Mesa lavapipe (llvmpipe, LLVM 20.1.2, Mesa 25.2.8) with
  `SHADER_INT64` enabled matched 15,053 exact and 15,053
  one-probe-short B01/B09 pairs. The preview matched 541,728 pixels
  over 24 views at both anchors against the CPU tree, plane oracle,
  CPU points and, from d13829d, the material and diagnostic references.
- Windows SwiftShader passed 18 explicit CPU Vulkan suites. It lacks
  Int64, so the wide paths only confirm the `Int64Required` refusal.
- All 65 Metal translation checks passed.
- Hosted CI passed both jobs on e1e124c and 0dc1f53, including the
  15,053-pair B01/B09 parity and wide reuse lines. Both jobs also passed on d13829d, including the wide material line and
  the unchanged V1 material preview hash. It
  does not run the preview.
- On the RTX 3070 Ti (Vulkan, NVIDIA 621.47, `SHADER_INT64` enabled)
  the hardware check matched 4,941 results and points and 9,882
  color/status pairs. `cm_b01 --hardware` matched 15,053 exact and
  15,053 one-probe-short pairs. The RTX preview matched all 541,728
  pixels. Its material sheets were byte-identical to lavapipe's; one
  diagnostic pixel differed because Windows and Linux computed view 5's
  camera yaw one ulp apart. The exact lens removed that difference.
- `cm_b01 --measure` gives the B01 benchmark metrics as CPU work
  counts at both anchors: minimal tree probes against flat 1 cm,
  32 cm and 512 cm walks, the export payload by level, and the
  extractable exposed surface against the top cells the orbit reaches. Its probe totals
  equal the GPU totals. Each probe replaces 87, 274 and 453 unit-cell
  steps at 2, 10 and 50 m. Windows and WSL print identical output. See
  [B01 work counts](1cm-b01.md#cpu-work-counts). `scripts/check.sh` on
  an LF archive of tree `0d89234` passed 1,778 tests with 0 failed and
  103 ignored, plus the pack check. No workflow step runs `--measure`.
- [B03 stage 1](1cm-b03.md) builds one thin-leaved tree with
  `generate_region` from an integer membership function, at the origin
  and at the world edge. All 60,198 ground-walk and seam rays match an
  independent brute-force 1 cm walk, including two- and three-face tied
  entries. On lavapipe, V1 and wide records are byte-identical at both
  anchors and equal to the CPU tree, with minimal probes (1,655,513)
  and one-probe-short budgets. This is the first wide fixture with
  mixed leaves. One tree interns 20,425 leaf references to 3,426 unique
  leaves. `scripts/check.sh` on an LF archive of tree `41f9f56` passed
  1,782 tests with 0 failed and 103 ignored, plus the pack check. The
  workflow runs `cm_b03 --software` and pins its totals.
- `TreeSnapshot::export_shared` gives identical canonical leaves one
  export index; the GPU packers need no change. The [B03 forest](1cm-b03.md#forest)
  repeats the tree 256 times in a 13 × 4 × 13-root window. Volume,
  exports and all 45,144 ten-metre rays match the brute-force walk at
  both anchors, and on lavapipe the shared wide uploads give exact,
  minimal records (4,548,254 probes). Leaves shrink from 5,228,800
  copies (356,927,488 bytes) to 3,426 shared (185,672 bytes). Each probe
  replaces 8.12 unit-cell steps, against 87–453 on B01. The CPU
  lane-utilization proxy is 0.311. The forest runs locally, not in
  hosted CI. Hosted [run 49603707788](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49603707788)
  passed both jobs on 4d89b9d with the stage-1 B03 parity line.
  `scripts/check.sh` on an LF archive of tree `4e2de8f` (commit
  04d9a2b) passed 1,785 tests with 0 failed and 103 ignored, plus the
  pack check, in a fresh build directory. In the shared
  `D:\Lithium-Build` directory the same run failed in clippy: it kept a
  stale `lithium-core` without `export_shared`, although `cargo check`,
  tests and per-package clippy saw the new method. The cause is not
  known. With the user's approval, `cargo clean -p lithium-core` removed
  that package's cached output there, after which workspace clippy
  passed in that directory too. After `WideSnapshotGpu::size_bytes`
  (each forest upload measures 27,348,952 bytes on lavapipe), the same
  gate on tree `94d841a` again passed 1,785 tests with 0 failed and 103
  ignored. Hosted [run 49618034898](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49618034898)
  passed both jobs on c7bbab4. Both re-pinned B03 lines matched (eight
  uploads), and the integrated job took 21 min 12 s of its 45 min limit.
- The RTX B05 suite reproduced all three checksums in 30 runs. Leaf
  reuse cut pooled device time by 14.66% on the checkerboard and
  16.23% on the sparse band, in every round, and left random layers
  unchanged (−0.20%, with wall time +5.30%). The host was shared, with
  the user's agreement, with NVIDIA Broadcast, TeamSpeak, Stremio and
  an 18–19% encoder session. No process was stopped.
- Two repeat RTX B05 suites at bb09b88 (order seeds 2821 and 2822)
  reproduced all three checksums in 60 runs. Leaf reuse cut pooled
  device time by 15.08% and 16.50% on the checkerboard and by 14.19%
  and 13.72% on the sparse band, in every round. Random layers
  changed by +14.84% and −1.27%, driven by run-to-run state, not
  traversal. Clocks were unlocked but recorded, and desktop
  applications kept the GPU 21–24% busy before the start. No process
  was stopped.
- `cm_b03 --hardware NAME` runs the B03 parity on one named discrete
  adapter; the B05 timestamp clock moved to `examples/support/cm_clock.rs`
  for both examples. On the RTX the tree and forest reproduced the
  lavapipe records, probes and budgets exactly. Two
  [forest timing runs](1cm-b03.md#rtx-forest-timing) gave median device
  times of 2.21 ms for all 45,144 rays, and 0.19, 1.73 and 1.99 ms for
  the lowered, level and raised pitches. Those times order with each
  set's longest ray (167, 1,924 and 2,336 probes), not its total
  probes. The host conditions matched the B05 repeat suites.
  `scripts/check.sh` on an LF archive of tree `2fd37f0` (commit
  34e291d) passed 1,789 tests with 0 failed and 103 ignored, plus the
  pack check.

## Next actions and acceptance

1. **Profile the B05 shaders and repeat on an idle host** before
   changing any default. Two more [RTX suites](1cm-rtx-checkpoint.md#two-repeat-suites)
   with recorded clocks confirmed a 14–17% device-time gain from leaf
   reuse on the checkerboard and sparse band in every round, and no
   resolved difference on random layers. The host still ran desktop
   applications (21–24% GPU busy), clocks were unlocked, and no shader
   profile exists: Nsight Compute does not profile Vulkan compute, so
   register use, spills and active lanes need Nsight Graphics or an
   equivalent, which is not installed. Root traversal stays the
   default. The same profile should measure active lanes on the B03
   forest, whose timing points to its slowest rays, and set them
   against its 0.311 CPU lane proxy.
2. **Add a wide indexed material output** only if a wide consumer needs
   deferred palette lookup. Wrap `CmIndexedOutput` as `WideMaterialPass`
   wraps the raw output, with the same extent override, and require
   byte-equal indexed words at both anchors on lavapipe and the RTX.
3. **Share identical branches in the export** if forest payload matters:
   256 identical trees keep 172,518 branch records. Measure before
   changing the format.
4. **Time B01 on the RTX** once B05 runs under controlled conditions:
   GPU timestamps for the preview views at each radius, against the
   probe counts above, under the benchmark protocol.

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
