# Centimetre development — next steps and session handoff

## Current checkpoint · 15 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Committed and pushed implementation | [e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e1e124c) (B01/B09 and the V2 query), then [0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0dc1f53d8ab674bfb91e914046aa815b45fc7b2b), tree `712d805da869657226ac9d7453b1a51211171e4b` (wide rendering) |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [B01/B09 and wide rendering checkpoint](1cm-b01-checkpoint.md), [hosted workflow for e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49427914525), [hosted workflow for 0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49546747806) |
| Workspace | The pushed documentation-only follow-up contains this handoff and the checkpoint. No other changes remain. Logs, preview images and build products stay on D: outside Git. VoxelFluids is untouched |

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
  of both trees. Formatting, workspace all-target Clippy and the default pack check passed both times. Workspace tests passed 1,760 with 101 ignored on e1e124c and 1,764 with 102 ignored on 0dc1f53, with zero failures.
- WSL Mesa lavapipe (llvmpipe, LLVM 20.1.2, Mesa 25.2.8) with
  `SHADER_INT64` enabled matched 15,053 exact and 15,053
  one-probe-short B01/B09 pairs. The preview matched 541,728 pixels
  over 24 views at both anchors against the CPU tree, plane oracle
  and CPU points.
- Windows SwiftShader passed 17 explicit CPU Vulkan suites. It lacks
  Int64, so the wide paths only confirm the `Int64Required` refusal.
- All 64 Metal translation checks passed.
- Hosted CI passed both jobs on e1e124c and 0dc1f53, including the
  15,053-pair B01/B09 parity and wide reuse lines. It does not run the
  preview.
- The RTX 3070 Ti was busy: NVIDIA encoding at 17–18%, NVIDIA
  Broadcast on the 3D engine and Stremio decoding. No physical
  dispatch, viewer run or hardware timing ran. No process was stopped.

## Next actions and acceptance

1. **Record native RTX correctness during an exclusive interval.** Use
   the hardware check command above. Record the revision, adapter,
   backend, driver, `SHADER_INT64` and limits. Require 4,941 exact
   results and points and 9,882 color/status pairs. `cm_b01` opens
   only a CPU Vulkan device today. Add an adapter-name option that
   selects the named physical adapter, refuses any other and requires
   `SHADER_INT64`, as `cm_hardware_check` does. Then require 15,053
   parity pairs and the 24-view, 541,728-pixel preview on the RTX.
   Exclusive access needs the user to stop the `nvcontainer` encoding
   session, NVIDIA Broadcast and video playback.
2. **Exercise the native Windows viewer** as listed in the
   [viewer checkpoint](1cm-indexed-checkpoint.md): both modes, controls,
   focus, V/L/P, F5, minimize/restore and DPI where available.
3. **Measure physical B05 traversal** with the paired protocol on a
   clean revision and an uncontended host:

   ```powershell
   $env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
   python -B scripts/cm_b05_bench.py --hardware "NVIDIA GeForce RTX 3070 Ti" --compare-leaf --out D:\Lithium-Build\b05-leaf-rtx
   ```

   Require three checksums in both modes, 15 valid pairs and 9,000
   samples per scene and mode. Keep root traversal the default unless
   repeated hardware runs show a gain with identical records.
4. **Add a wide diagnostic or material pass.** Bind `WideSurfacePass`
   points to the existing material or diagnostic image path through a
   separately typed wrapper, without widening V1. Require byte-equal
   images at both B01/B09 anchors on lavapipe with native Int64, and
   refusal on SwiftShader.
5. **Measure B01 hierarchy skipping and surface generation.** Record
   probes per ray at each radius, against a flat root walk, and the
   cost of the 292,608,000 exposed faces against the traced surface.
   Report software results as software only.
6. **Build B03 forest.** The B01 views never see a side face. Thin and
   side geometry need a fixture with trunks and leaves, checked against
   a CPU oracle in both V1 and wide windows.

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
