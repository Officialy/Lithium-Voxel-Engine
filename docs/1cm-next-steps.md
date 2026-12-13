# Centimetre development — next steps and session handoff

Keep this page current at the end of each development session. The closing
chat response should state the next concrete steps and point to this page.
Record completed work and its evidence before listing the next task, so a
later session can continue from the actual implementation boundary.

## Current workstream checkpoint

Development on 13 December 2026 continues on `feat/atmosphere-lightning`, forked
from `hard-fork/1cm-foundation` at `c38ec36b8f32078ee82e1ad33dc029f223a90de4`.
The current implementation is [63f5444](https://github.com/Officialy/Lithium-Voxel-Engine/commit/63f5444133abefe72727227b18b029a6c2fcfc0c),
based on listening checkpoint `9935dba699dd6c6ea3ff5054b23d5bdb8c172e4e`.

The user found R03 significantly better, preferred B, and described A as moving/
wobbly wind. The [R04 prepared Rust path](atmosphere/thunder-prepared-r04.md)
now preserves B through an attributed Apache-2.0 source adaptation with bounded
fallible synthesis, an immutable source cache, worker FIR resampling and
fixed-listener event preparation. Playback adds cached samples into caller-owned
blocks without allocation or deallocation. Spatial direction and propagation gains remain
fixed within the plan; the new examples add no stereo modulation.

Native comparison matches all 198,150 original B input frames exactly. The
whole Rust B capture has zero timing shift and at most one PCM24-step decoded
error. New seed and authored cloud variants are available but still await
listening feedback. No agent listening assessment was possible. Source precision
remains native 22.05 kHz/PCM16-equivalent; resampling does not create extra detail.

Verification: 95 atmosphere all-target tests passed, zero failures/ignored. The
complete repository gate passed with 1,791 workspace tests, zero failures and
87 ignored; formatting, strict all-target Clippy and default-pack load passed.
The full release build and release capture example passed. The debug allocator
guard verifies both allocation and deallocation for borrowed/filtered playback.
All captures have complete support and zero clipped codes. See the
[atmosphere handoff](atmosphere-next-steps.md) for exact counts, source identity,
resource accounting, provenance, actual timings and remaining limits.

The active audio engine has no installed thunder adapter. Physical channel/
pulse-to-source mapping, simulation/device epoch handling, moving-listener
propagation, global active/retired budgets, asynchronous owner retirement and
voxel acoustic queries remain work. The old electrical and visual references
are unchanged, including their coarse trajectory bias. GPU/Metal execution,
Windows/RTX performance and hosted CI were not run for this slice.

The separate foundation was observed at
`211d415e319ab2d0ca912a209ab8855b26598c78` during a read-only fetch. Its
[handoff at that revision](https://github.com/Officialy/Lithium-Voxel-Engine/blob/211d415e319ab2d0ca912a209ab8855b26598c78/docs/1cm-next-steps.md)
owns its evidence. Those changes have not been merged or validated here.
Reconcile that workstream before a viewer-hosted atmosphere adapter, then test
the combined source. Do not treat its GPU evidence as validation of this branch.

Next: derive a bounded number of stable sound components from the accepted
physical graph and current pulses; add bounded prewarming, audio-clock scheduling
and off-callback lifetime handling; then moving-listener/voxel propagation and
visual frame exposure. Exact ordering and acceptance contracts are in the
atmosphere handoff. This closeout edits only these handoffs; executable source
is the implementation commit above.

The earlier centimetre checkpoint below is retained as history at the fork
point. Its historical GPU evidence does not validate the new atmosphere code.

## Previous centimetre checkpoint

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Implementation | [`e8206d7`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e8206d7474a98f4131c09a1d987af7e76e37ba31), published to the existing draft PR |
| Session completed | 12 December 2026 |
| Execution evidence | [GPU frame checkpoint](1cm-frame-checkpoint.md) and [successful hosted run](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48907846491) |
| Current work | Reusable bounded Q12 query batches and a GPU diagnostic image pass |
| Current slice validation | Local and hosted gates passed: 1,704 workspace tests / 0 failed / 87 ignored, 9 explicit GPU suites, 61 standalone tests and 55 Metal checks; all three capture hashes match |
| Remaining implementation changes | None; the close-out only updates the execution checkpoint and this handoff |
| Source and acceptance plan | [Frame integration source audit](1cm-frame-next-slice.md) |

The implemented boundary includes immutable centimetre snapshots, exact
bounded GPU queries, explicit Q12 perspective sampling, reusable GPU query
batches and diagnostic images, and checked offscreen captures. The
application's primary renderer still uses the legacy world. The [perspective contract](1cm-perspective.md) describes the
ray authority, rounding, bounds, and remaining integration boundaries.

## Previous centimetre session

The reusable batch, GPU diagnostic pass and GPU-composed preview are
implemented and published. The new ownership/reuse suites and full local
and hosted gates passed. Both completed hosted logs identify `e8206d7`;
the evidence-only close-out leaves that executable source unchanged.
The two software-Vulkan environments produced identical frame,
perspective and orthographic captures. The new preview checks all 153,600
final hits and color/status pixels against the CPU oracles.

The implementation contract records active-range admission, snapshot
identity, retained queued resources, growth/rebinding and submission
order. The repository agent guide now requires this handoff and a closing
next-steps summary after every session. No current-slice gate remains
pending. The [pull request](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1)
remains in draft. Windows interaction, target-device performance and Apple
runtime checks have not been executed; they remain separate acceptance
work for the following milestones.

## Historical plan at the fork: an isolated interactive viewer

The next useful implementation is one bounded viewer example that
presents `CmDiagnostic::color_view()` through a small textured fullscreen
pass. Keep the checked fixture, exact Q12 ray authority, explicit status
output and declared resource limits.

1. **Add GPU presentation and a window owner.** Use the lifecycle pattern
   in `lithium-app/src/app/mod.rs` and the surface setup in
   `lithium-app/src/gfx.rs::Gfx::create`, with a separate owner that does not
   construct the legacy world/renderer. The render crate can use the
   workspace's existing winit version as a dev-dependency for a viewer
   example. Reuse `present.rs::choose_surface_format` and the fullscreen
   triangle pattern, with a new narrow texture binding. Specify how
   diagnostic UNORM bytes map to an sRGB fallback surface.
2. **Give the viewer explicit camera and work state.** Retain window-local
   Q12 integer ticks as the authoritative camera position, construct
   `RayOrigin` through integer division/remainder, and use `Camera` for
   orientation/FOV. Declare movement/range bounds and reject a proposed
   camera state if any finite ray leaves the exported window; preserve
   the previous usable frame and show why. Reuse packet storage, release
   held input on focus loss, and make cursor capture reversible.
3. **Exercise live geometry and resizing.** Keep a mutable fixture world
   and toggle a known bar/cell through revision-checked `edit` or
   `fill_box`. Upload the new immutable snapshot, rebind, and retrace
   existing packets when the window is unchanged. Pause at zero window
   size. For accepted internal dimensions, check the pixel budget,
   grow/rebind explicitly when needed, resize diagnostic targets and
   regenerate camera packets. Expose a missing-root fixture and a reduced
   work allowance to demonstrate pending/budget output.
4. **Validate before treating it as interactive integration.** Headlessly,
   test the camera/dirty-state transitions, texture presentation shader,
   edit/restore images, odd sizes, growth followed by shrink, and exact
   hit/status preservation on software Vulkan. Run Metal translation and
   the full repository gate. On the target Windows machine, separately
   verify the real window, mouse capture, DPI, minimize/restore and surface
   recovery. Record hardware performance only from an exclusive measured
   target run.

The viewer's invalidation rules should be explicit: camera/FOV/size/range/
work/window changes regenerate packets and trace; same-window geometry
changes retrace existing packets; palette changes only reconvert; unchanged
inputs retain the GPU image. Submit a batch's encoder before reusing its
input buffer. Use `cm_frame_preview.rs::View` as the current ownership
starting point, not as an already implemented general frame scheduler.

## Later integration boundaries

A legacy G-buffer bridge requires a shared ray/surface-position contract:
existing lighting reconstructs positions from inverse-projection
directions, whereas centimetre hits belong to emitted Q12 packets. It
also needs declared material/registry and unavailable-data mappings.

Metre-camera adaptation, jitter, wider windows, streaming and target-device
performance each need their own contract or measurement. They are not
implied by the diagnostic image or the planned viewer. The
[frame source audit](1cm-frame-next-slice.md) records the concrete legacy
consumer differences.

## End-of-session update template

Replace the current checkpoint and immediate steps above with the actual
state before ending a session. Keep this compact record in the close-out:

| Field | What to record |
|---|---|
| Implementation identity | Branch, implementation commit or exact uncommitted source state, and whether it has been published |
| Delivered behavior | The concrete user-visible or API change, with its contract/checkpoint links |
| Verification | Commands actually executed, pass/fail/ignored totals where relevant, software/hardware adapter identity, and links to retained evidence |
| Pending checks | Each unexecuted or failed gate and the concrete reason |
| Remaining workspace changes | Files still in progress and their owner/purpose, without discarding unrelated changes |
| Next action | The smallest useful implementation or verification task and its acceptance oracle |
| Decisions or blockers | Only decisions that need user input, and any unavailable environment or capability |

Use **passed**, **failed**, **running**, or **not run** consistently.
Separate an implementation commit from later evidence-only documentation.
Do not carry forward an earlier test result as proof for newly changed
source. Software Vulkan and generated MSL establish their stated checks;
target Windows/RTX performance and Apple runtime behavior require separate
execution evidence.
