# Centimetre development — next steps and session handoff

Keep this page current at the end of each development session. The closing
chat response should state the next concrete steps and point to this page.
Record completed work and its evidence before listing the next task, so a
later session can continue from the actual implementation boundary.

## Current workstream checkpoint

Development on 13 December 2026 continues on `feat/atmosphere-lightning`, forked
from `hard-fork/1cm-foundation` at `c38ec36b8f32078ee82e1ad33dc029f223a90de4`.
Runtime implementation remains [`cbdb381`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/cbdb3814297f500c917e9b551ab68c9bece802c7).
The current audition work starts from documentation checkpoint
`46fcebf0bbd02ae396a79ff47b7f20e424f8570a`. It adds original offline experiment
sources and provenance, without changing the Rust workspace, Vulkan shaders,
electrical graph or runtime audio. Physical source identity remains independent
of visual detail.

**The user rejected R02's thunder: "it still sounds nothing like thunder".**
Its passing FFT/PCM checks do not establish realism. The
[R03 comparison](atmosphere/thunder-audition-r03.md) now includes original
channel-shock synthesis (A), separately licensed Rust procedural texture (B),
and an unchanged CC0 real recording (C). An additional intracloud candidate is
in the capture package. No recording is mixed into the procedural candidates.
None is an accepted engine replacement; no agent could hear the files in this
session. The harness is reproducible in
[`scripts/atmosphere/thunder_audition`](../scripts/atmosphere/thunder_audition/README.md).

See the [atmosphere handoff](atmosphere-next-steps.md) for numerical contracts,
source identity, capture measurements, executed gates and ordered work packages.
The active application's renderer and audio engine still have no atmosphere
adapter. The coarse electrical laboratory retains its large-scale grid bias.

Current standalone verification: nine arrival-measure/admission tests passed,
all four original procedural captures passed PCM/onset/tail checks, external
source provenance matched and C remained byte-identical to its public original.
The complete repository gate was rerun and passed: formatting, strict all-target
Clippy, 1,760 workspace tests / zero failures / 87 ignored, and default-pack load.
Python syntax, standalone Rust-driver formatting, local links and whitespace
checks passed. Generated captures, reports, logs and bytecode are excluded from Git.
Prior R02 evidence remains 61 atmosphere all-target tests, 1,760 workspace tests
and the full release build passing, with 87 workspace tests ignored. Those
counts are numerical/build evidence, not perceptual acceptance. No hardware
playback, GPU/Metal suite, Windows/RTX performance or hosted CI was run here.

The separate foundation workstream was observed at
`c765ee8af221fe4e677ac8dee562f16cdd1b356e` during a read-only fetch.
Its [handoff at that revision](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c765ee8af221fe4e677ac8dee562f16cdd1b356e/docs/1cm-next-steps.md)
records that work's evidence. Those changes have not been merged here; review
and integrate them before a viewer-hosted atmosphere adapter, then validate the
combined source. Do not treat its GPU evidence as validation of this branch.

Immediate next actions are listening acceptance of a source approach, bounded
Rust worker preparation for that approach, then propagation/mixer integration.
If neither procedural candidate is usable, try a clearly labelled recorded-source
hybrid. A physical frame-exposure reference, trajectory fidelity and integration
with the independent viewer follow. GPU field parity and exact voxel visibility
remain separate gates, as ordered in the atmosphere handoff.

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
