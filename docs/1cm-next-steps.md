# Centimetre development — next steps and session handoff

## Current checkpoint · 13 December 2026

| Item | State |
|---|---|
| Development branch | `hard-fork/1cm-foundation` |
| Implementation | [`3a9cfc2f5f221afa260f31f827cac87e29fda3d4`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/3a9cfc2f5f221afa260f31f827cac87e29fda3d4), tree `e67737f4fa97568aa84097b1100d8831fccb16f3`. Committed and pushed to [draft PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) |
| Current contract | [Registry-checked materials](1cm-materials.md) over [Q12 surface positions](1cm-surface.md) |
| Evidence | [Material checkpoint](1cm-material-checkpoint.md) and [hosted run 49154417383](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49154417383) |
| Working tree | The checkpoint and handoff are the only documentation follow-up. No unrelated changes. Generated logs and PNGs stay ignored in `target/` |
| Access | Git and PR access available. No merge, force-push or independent VoxelFluids changes |

## Current behavior

`CmMaterialPass` owns a reusable Q12 batch and surface pass. It checks
an immutable table against the complete 32-byte registry key before
changing bindings. A different upload invalidates the paired hit and
point results even if its metadata matches. A same-window edit reuses
packets and retraces. An appearance-only update reuses hits and points.
A repeated clean resolve skips GPU work. Rejected tables leave the prior
image and source usable. Resizing requires fresh packets, including a
change of shape at constant pixel count. Shrinking keeps capacity.

The material shader reads the actual point and hit. Its unlit RGBA8
image preserves alpha. R32Uint status retains every entry sign and
distinguishes initial and tied hits, miss, pending, budget and errors.
The [viewer](1cm-viewer.md) presents diagnostics. The main application
still uses 16 cells per metre.

## Build and reproduce

Use `D:\Lithium-Build` for Cargo output on this machine. The repository
and global Cargo configuration remain unchanged. Run from the repository
root with an isolated CPU Vulkan driver for the preview. See the
[Windows software driver setup](1cm-int64-checkpoint.md#windows-checks).

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --locked --release -p lithium-render --example cm_material_preview -- target/cm-material.png
```

In a separate shell with exclusive graphics access and no CPU driver
overrides, the built binaries are available directly.

```powershell
& 'D:\Lithium-Build\release\examples\cm_hardware_check.exe' 'NVIDIA GeForce RTX 3070 Ti'
& 'D:\Lithium-Build\release\examples\cm_viewer.exe'
```

## Verification

- Windows `cargo build --locked --release` and all six centimetre release
  examples passed. Git Bash `scripts/check.sh` passed formatting, all-target
  Clippy, 1,731 workspace tests with 0 failed and 94 ignored, then the
  separate default-pack check.
- `cargo test --locked -p lithium-render --lib cm_gpu::` passed 36 tests
  and ignored 13 for explicit execution. `rustc --edition=2024 --test
  scripts/cm_foundation.rs` with its test executable passed all 61 tests.
  The first Metal check caught a reserved shader name. The corrected
  `python scripts/metal_check.py` passed all 59 checks.
- Windows CPU Vulkan on SwiftShader used the fallback. All 13 query suites and 3 viewer suites passed.
  The new release preview checked 76,800 hit and point pairs against
  the CPU and 153,600 unlit color/status pairs across two appearances.
  The three earlier PNG hashes matched their original values.
- Hosted CI passed on `3a9cfc2`. The two completed job logs confirm the
  full SHA. Linux recorded 1,733 passed, 0 failed and 94 ignored, then
  passed the pack check. Standalone passed 61 tests. CPU llvmpipe passed
  13 baseline suites, 4 required native repeats and 3 viewer suites.
  Both material tests and the preview reported native Int64 enabled.
  All four capture hashes matched Windows. All 59 Metal checks passed.
- The hardware binary correctly rejected the CPU-only ICD. The RTX 3070 Ti
  remained in use. Windows GPU counters showed active NVIDIA Broadcast
  work even during low aggregate utilization. No hardware run occurred.

See the [execution checkpoint](1cm-material-checkpoint.md) for commands,
hashes, drivers and verification limits. The [previous checkpoint](1cm-int64-checkpoint.md)
records the original native arithmetic evidence.

## Ordered next actions and acceptance

1. **Verify the RTX 3070 Ti during an exclusive window.** Check both
   NVIDIA and Windows GPU engine activity. Run the release hardware
   check above. Record the adapter name, Vulkan backend, driver, enabled
   `SHADER_INT64`, storage and dispatch limits, exact 4,941-result
   agreement and a nonzero count of products exceeding 32 bits. Capture
   the output against this implementation SHA. Keep that evidence separate
   from software parity and any later timing run.
2. **Offer the unlit material image in the interactive viewer.** Keep the
   existing diagnostic mode as the default. Add a bounded mode switch and
   use the checked fixture registry. Preserve visible pending, budget and
   invalid diagnostics by reading the independent status channel. Keep the
   material pass optional and avoid tracing twice for one active view.
3. **Verify the viewer transition.** Compare each presented pixel in both
   modes against the corresponding offscreen output. Prove appearance-only
   updates preserve hits and points, a rejected table leaves the last
   usable frame visible and an edit retraces the retained packets. Exercise
   growth, shrink, same-area reshapes, capture release, focus loss, reset,
   minimize/restore and F5. Verify both UNORM and sRGB presentation,
   native and fallback software parity and all four capture hashes.
   Repeat the local, standalone, Metal and hosted gates on the exact source.
4. **Keep renderer migration separate.** Retain the original Q12 directions
   and entry signs when designing lighting. Complete the
   [R0 baseline](1cm-fork-preparation.md) before any runtime density change.

No material design decision is blocking the next slice. Mixed-monitor
DPI, forced driver loss, Apple execution and hardware performance remain
open. Shared lighting, temporal history, streaming, persistence and the
main game's scale migration are outside this checkpoint.

## End-of-session record

Update this handoff every session. Record the branch, exact implementation
revision, commit and push status, actual commands and results, unrun or
failed checks and why, remaining workspace changes, decisions and ordered
next actions with acceptance criteria. Link the checkpoint for that source
and distinguish later evidence-only commits. Include next steps in the
closing response.
