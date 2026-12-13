# Centimetre development — next steps and session handoff

## Current checkpoint · 13 December 2026

| Item | State |
|---|---|
| Development branch | `hard-fork/1cm-foundation` |
| Implementation | [`db461d7b8379b8086a662b67d8eb2cb1ab442e44`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/db461d7b8379b8086a662b67d8eb2cb1ab442e44), tree `cd067ea8a0f9f2873f8f285f1a6969b80801d62d`, committed and pushed to the existing [draft PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) |
| Latest milestone | [Interactive viewer, controls and bounds](1cm-viewer.md) |
| Evidence | [Viewer checkpoint](1cm-viewer-checkpoint.md) and [hosted run 49133347859](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49133347859) |
| Workspace | No unrelated changes. Only this handoff and the viewer checkpoint belong to the evidence-only follow-up. Generated images, binaries and logs stay ignored in `target/` |
| Access | Git and draft PR access worked. No merge, force-push or independent VoxelFluids changes |

## What is implemented

```sh
cargo run --release --locked -p lithium-render --example cm_viewer
```

The example opens the checked frame and bars. WASD and E/Q move, arrows
or captured mouse look, Escape releases, `=` and `-` adjust FOV, brackets
change range and R resets the camera. T removes/restores the 4 cm bar, M
selects missing data, B switches the probe budget, P changes palette and
F5 recreates the surface.

The viewer validates all finite Q12 packets before publishing a changed
view. It preserves the last accepted image on rejection. Same-window
geometry updates retrace retained GPU packets against a new immutable
upload. Palette changes reconvert only, and idle views sleep. Rendering
is capped at 480×360 internal pixels with explicit growth and rebinding.
The [frame contract](1cm-gpu-frame.md), [perspective contract](1cm-perspective.md)
and [legacy consumer audit](1cm-frame-next-slice.md) remain relevant.
The game still uses the legacy 16-cells-per-metre renderer.

## Execution summary

The [checkpoint](1cm-viewer-checkpoint.md) gives exact commands, devices,
capture hashes, timing conditions and the scope of each check.

- Windows `cargo build --locked --release`, release viewer build, targeted
  Clippy and `cargo test --locked -p lithium-render --example cm_viewer`
  passed. The host run passed 14 tests and left 3 for explicit CPU Vulkan.
- WSL `scripts/check.sh` passed formatting, all-target Clippy, 1,718
  workspace tests / 0 failed / 90 ignored and the separate default-pack
  check. Standalone script formatting and 61 foundation tests passed.
- On WSL llvmpipe, `cm_gpu::gpu_tests` and the ignored viewer tests
  passed 9 + 3 suites serially. All three captures matched the earlier
  hashes. `python3 scripts/metal_check.py` passed 56 checks.
- Release windows ran on Windows SwiftShader and X11 llvmpipe.
  SwiftShader also passed all 9 existing and 3 viewer CPU Vulkan suites.
  The first X11 automation attempt lacked working window-manager shortcuts
  and timed out at exit. A corrected repeat passed, including minimize and
  restore. Serial release mean / p99 was 32.254 / 33.832 ms on llvmpipe
  and 181.329 / 259.938 ms on SwiftShader, including a blocking poll.
- Hosted [run 49133347859](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49133347859)
  passed on the exact implementation SHA. Both job logs were inspected.
  Hosted test totals, capture hashes and Metal counts match the local
  checks. The evidence-only follow-up changes no executable source.

## Ordered next actions and acceptance

1. **Complete target evidence when exclusive access is available.** Run
   the release viewer on Windows hardware, record the actual adapter,
   backend and driver, move between monitors with different DPI, test
   capture/release and resize/recreate while edited, and verify reset and
   restoration. Accept only if the view remains usable, no held inputs
   survive focus loss and the restored fixture matches the original.
   Keep RTX measurement separate from the CPU-only tests. Revisit the
   [R0 baseline](1cm-fork-preparation.md) before runtime scale changes.
2. **Next implementation milestone — validate a surface-position contract
   in isolation.** Define how the emitted Q12 origin, displacement and
   rational hit time determine a local surface point. Specify precision
   bounds against the CPU oracle, material/registry association and explicit
   initial, multi-face and unresolved states before connecting lighting.
   Keep the existing hit ABI, exact ticks and legacy path intact.
3. **Acceptance for that milestone.** Demonstrate CPU/GPU agreement over
   the same packets at odd sizes, region boundaries, after edits and after
   grow/shrink. Check pending, budget and both invalid states never produce
   a fabricated lit point. Preserve all three capture regressions and the
   viewer tests, run the full workspace, Metal and CPU Vulkan gates, and
   verify CI on the new source SHA before updating this page.

There is no pending design decision for the current viewer. The RTX was
already in use by other applications. Exclusive hardware time, a mixed-DPI
setup and an Apple GPU runtime remain needed for those checks. Actual
driver-loss recovery was not injected. The F5 check recreates the surface
on the same device. Streaming, persistence and global scale migration
remain open.

## End-of-session record

Update this handoff every session. Record the branch, exact implementation
revision, commit and push status, actual commands and results, unrun or
failed checks and why, remaining workspace changes, decisions and ordered
next actions with acceptance criteria. Link the checkpoint for that source
and distinguish later evidence-only commits. Include the next steps in
the closing response.
