# Centimetre development — next steps and session handoff

## Current checkpoint · 13 December 2026

| Item | State |
|---|---|
| Development branch | `hard-fork/1cm-foundation` |
| Implementation | [`740026e63c1a28c7753e90278ad1e4be1f2a0560`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/740026e63c1a28c7753e90278ad1e4be1f2a0560), tree `10da79af41296b3a694c74635e25b229b648d0e4`, committed and pushed to [draft PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) |
| Current contract | [Q12 surface positions and device selection](1cm-surface.md) |
| Evidence | [Native integer checkpoint](1cm-int64-checkpoint.md) and [hosted run 49150920421](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49150920421) |
| Working tree | Only the checkpoint and handoff form the documentation follow-up. No unrelated changes. Generated logs and images stay ignored in `target/` |
| Access | Git and PR access worked. No merge, force-push or independent VoxelFluids changes |

## What is implemented

The opt-in `CmSurfacePass` uses native `u64` for the Q12 displacement
product, rounding bias and division when `wgpu::Features::SHADER_INT64`
is enabled. The frame preview requests it on supporting adapters.
Devices without it use the exact fallback. Both paths use the same
32-byte point, the same 48-byte `CmHit` and the same receipt identifying
the uploaded snapshot and material registry. The error bound is half a
tick per component, with exact entry planes. The original query,
diagnostic presentation and main application's 16 cells per metre
remain unchanged.

## Run and build

Use `D:\Lithium-Build` for this machine's Cargo output. The system-wide
environment and repository configuration were left unchanged. In a new
PowerShell session select the directory before running Cargo.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
# With an isolated CPU Vulkan ICD, prints the enabled feature and verifies the image
cargo run --locked --release -p lithium-render --example cm_frame_preview -- target/cm-surface.png
# On a desktop with exclusive graphics access
cargo run --locked --release -p lithium-render --example cm_viewer
```

The [viewer](1cm-viewer.md) displays the diagnostic image. The frame
preview exercises the position pass. Look for
`Q12 surface SHADER_INT64 enabled: true` in its output on a supporting
CPU Vulkan device. The [Windows reproduction steps](1cm-int64-checkpoint.md#windows-checks)
select SwiftShader explicitly and should report `false`. Current Windows release executables
are in `D:\Lithium-Build\release\examples`.

## Verification

- An early compiler invocation ran before the shader split was complete.
  Repeating it passed. Windows `cargo build --locked --release`, the
  viewer and all three release previews passed. With two test threads, Git Bash
  `scripts/check.sh` passed formatting, all-target Clippy with warnings
  denied, 1,727 workspace tests with 0 failed and 92 ignored, and the
  separate default-pack load.
- Standalone script formatting and `rustc --edition=2024 --test
  scripts/cm_foundation.rs` followed by its test executable passed 61
  tests. `python scripts/metal_check.py` passed 58 checks including both
  surface variants.
- Windows SwiftShader reported `shaderInt64 = false`. Explicit
  `cm_gpu::gpu_tests` and viewer tests passed 11 + 3 software suites.
  All three release captures matched the original hashes. The frame
  verified 153,600 complete records.
- Local WSL llvmpipe executed Naga's native SPIR-V in a separate Vulkan
  harness. All 2,063 synthetic records matched the independent reference.
- Hosted CI passed on `740026e`. Linux had 1,729 passed, 0 failed and
  92 ignored, then passed the default-pack repeat. Both job logs recorded
  the full implementation SHA. Standalone passed 61 tests. The llvmpipe
  job passed all 11 baseline, 2 required native and 3 viewer suites.
  Both native repeats and the preview printed `SHADER_INT64 enabled: true`.
  The preview validated 153,600 final records. All three capture hashes
  matched Windows and all 58 Metal checks passed.

See the [execution checkpoint](1cm-int64-checkpoint.md) for the commands,
driver evidence and limits. The [previous checkpoint](1cm-surface-checkpoint.md)
documents the initial point pass.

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
