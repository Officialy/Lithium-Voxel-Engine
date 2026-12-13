# Centimetre development — next steps and session handoff

## Current checkpoint · 13 December 2026

| Item | State |
|---|---|
| Development branch | `hard-fork/1cm-foundation` |
| Implementation | [`3a9be09bca574d58275b3201785ac7ab16e318e6`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/3a9be09bca574d58275b3201785ac7ab16e318e6), tree `3094cd7c064218f857c8eac359e91b781aa84ff2`, committed and pushed to [draft PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) |
| Current contract | [Q12 surface positions](1cm-surface.md) |
| Evidence | [Execution checkpoint](1cm-surface-checkpoint.md) and [hosted run 49138219854](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49138219854) |
| Working tree | No unrelated changes. This handoff and the checkpoint comprise the documentation-only follow-up. Generated captures, binaries and logs stay ignored in `target/` |
| Access | Git and PR access available. No merge, force-push or independent VoxelFluids changes |

## What is implemented

The optional `CmSurfacePass` records the exact Q12 trace and derives one
32-byte point record per active ray. The error bound is half a tick per
axis, with exact entry planes. The 48-byte `CmHit` remains authoritative
for cell and time. Initial and tied hits retain their signed faces.
Unresolved or invalid queries expose no point. The receipt identifies
the upload, registry and window. Rebind after count or storage changes.
The [frame API](1cm-gpu-frame.md) still requires submission before reuse.

The [frame preview](1cm-surface.md#reproduce) exercises the point pass.
The [interactive viewer](1cm-viewer.md) keeps its existing diagnostic path.
The main game still renders 16 cells per metre.

```sh
# With an isolated CPU Vulkan ICD
cargo run --release --locked -p lithium-render --example cm_frame_preview -- target/cm-surface.png
# On a desktop with exclusive graphics access
cargo run --release --locked -p lithium-render --example cm_viewer
```

## Verification

- On Windows, `cargo build --locked --release`, formatting and all-target
  Clippy with warnings denied passed. The first parallel workspace check
  exhausted memory in `lithium-core`. With `RUST_TEST_THREADS=2`,
  `scripts/check.sh` passed all 84 workspace summaries with 1,726 passed,
  0 failed and 92 ignored, then passed the separate default-pack check.
- `rustc --edition=2024 --test scripts/cm_foundation.rs` with an explicit
  output path and the resulting executable passed 61 tests. The scripted
  formatting checks passed. `python scripts/metal_check.py` passed 57
  translation and pattern checks.
- Windows CPU Vulkan used only SwiftShader. The explicit ignored
  `cm_gpu::gpu_tests` run passed 11 suites. The three viewer suites also
  passed. The two new tests checked 1,941 perspective and 22 boundary
  and status records. Release captures reproduced all three PNG hashes
  and validated 153,600 final hit, point and diagnostic records.
- Hosted CI passed on `3a9be09`. Both completed job logs identify the
  exact source SHA. Linux passed 1,728 workspace tests, 0 failed and
  92 ignored, including two Linux-only tests absent on Windows.
  Standalone, the pack repeat, all 14 CPU Vulkan suites, three capture
  checks and 57 Metal checks passed.

The [checkpoint](1cm-surface-checkpoint.md) records commands, platform
differences, hashes, limitations and the previous viewer evidence.

The system drive filled during close-out. Local Cargo intermediates
were cleared after testing, leaving release executables and evidence.
Launch `.\target\release\examples\cm_viewer.exe` directly or use a
build target on a drive with sufficient space before rebuilding.

## Ordered next actions and acceptance

1. **Verify the target hardware when available.** Reserve exclusive Windows
   graphics access. Record the actual adapter, backend and driver. Exercise
   the [viewer](1cm-viewer.md) across different monitor scales, including
   capture, focus loss, resizing during an edit, restoration and F5.
   Verify the original image returns and no held input survives. Keep
   hardware measurements separate from software Vulkan. Finish the
   [R0 baseline](1cm-fork-preparation.md) before any runtime scale change.
2. **Implement the next isolated material consumer.** Bind an explicit
   immutable material table to a matching registry and validate it before
   recording. Consume the point buffer and exact hit metadata in queue
   order. Start with a deterministic unlit output and an independent status
   channel. Keep initial and tied hits explicit. Avoid legacy inverse
   projection, implicit ID translation and any changes to gameplay scale.
3. **Acceptance for that milestone.** Prove two registries can give the
   same numeric ID different appearances. Reject mismatched tables before
   replacing usable output. Verify a material-only update reuses points
   and hits, while geometry edits retrace retained packets. Compare every
   output to a host oracle after growth, shrink and edits. Pending, budget
   and invalid results must stay distinguishable without a material lookup.
   Preserve the three PNG hashes and exact hit/point parity. Repeat the
   workspace, standalone, CPU Vulkan, Metal and hosted checks on that SHA.

No design input is required to resume. Exclusive RTX time, a mixed-DPI
setup and an Apple GPU remain unavailable for those checks. Driver loss
has not been injected. Shared lighting, temporal history, streaming,
persistence and the main game's scale migration remain open.

## End-of-session record

Update this handoff every session. Record the branch, exact implementation
revision, commit and push status, actual commands and results, unrun or
failed checks and why, remaining workspace changes, decisions and ordered
next actions with acceptance criteria. Link the checkpoint for that source
and distinguish later evidence-only commits. Include the next steps in
the closing response.
