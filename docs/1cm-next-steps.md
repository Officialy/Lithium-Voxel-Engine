# Centimetre development — next steps and session handoff

Keep this page current at the end of each development session. The closing
chat response should state the next concrete steps and point to this page.
Record completed work and its evidence before listing the next task, so a
later session can continue from the actual implementation boundary.

## R10 ordinary world storm preview · 15 December 2026

[431a6be](https://github.com/Officialy/Lithium-Voxel-Engine/commit/431a6be98c3d73bfccb8f619b23678d802ddeb43)
adds shadowed surface flashes, branching channels and material thunder paths
on the atmosphere branch. The separate cm viewer and world saves are unchanged.
[Storm handoff](atmosphere-next-steps.md) records the 2,006 passing tests,
targeted scheduling recheck, audio timings and software Vulkan captures.
Next, measure native frame and listener costs, then use immutable cm
snapshots to constrain channel growth and reproduce saved strikes.

## R09 application storm preview · 15 December 2026

[Implementation 5e78e08](https://github.com/Officialy/Lithium-Voxel-Engine/commit/5e78e08c6c2016b3808e4e00c2c18d5ec362acd9)
on `feat/atmosphere-lightning` builds on R08. The newer 1 cm foundation
head inspected for this session was `0bae80f`. It remains a separate branch.
Run `cargo run --release --locked -p lithium-app -- --no-title --storm-preview 7`.
See [application preview](systems/atmosphere.md#application-storm-preview).

The ordinary client now uses two initial intracloud discharges, then the live
weather multiplier and fresh worker-grown graphs. The preview retains B's
source bank and uses local clipmap obstruction, the rendered voice cursor
and directional sky/cloud illumination. The final shader applies cloud light
after temporal reconstruction to eliminate the eight-phase grid. World
density and save format are unchanged. The separate cm inspector retains
the detailed branching and contact renderer.

Local `scripts/check.sh` passed with 2,003 workspace tests passed, zero failed,
103 ignored, strict Clippy, formatting and pack load. After a shader-only
correction during the gate, the locked release app build, embedded Naga test,
63 Metal translations and software Vulkan captures passed on the final shaders.
[Hosted workflow](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49664170002)
started on the implementation commit. The local checks stand independently.

Two 33 s app mixes at 48 kHz matched byte for byte. At camera
`0,65,0,0,24`, low preset, three levels, window 9, simulation distance
12 m, hour 19 and seed 7, pulse frames were 17544 and 787144. Both events
retired. A temporary copy of the pack with 60 s storm period and duration
also completed a third weather event at pulse frame 1564744. The 384×216 sky
and 640×360 woodland captures show the first pulse between frames 21 and 22.
No physical RTX or audio-device timing was measured.

### Next work in order

1. Add transient, occlusion-aware light on terrain and foliage and resolve
   visible channel geometry in the app. Keep fast flashes out of retained
   lighting histories. Verify the woodland view in shadow and in the open.
2. Measure GPU timestamps, listener trace cost and physical playback on
   Windows/RTX. Establish quality tiers from those budgets.
3. Bind physical growth and replay to authoritative world snapshots, stable
   anchors and saved weather events. The current preview uses a local device
   clock, 48 m approximate first-hit audio and no persistent strike state.
4. Continue incremental field work and integrate the current centimetre
   backend with explicit material identity and unavailable-region handling.

## Previous workstream checkpoint: R08 physical storms and accepted-event replay

Development on 15 December 2026 is published on `feat/atmosphere-lightning`.
The full local workspace, release and three-mode capture matrix passed. The
implementation and checked tree are recorded below. Hosted CI passed for the
exact implementation; native target acceptance remains separate.

| Closeout field | Current state |
|---|---|
| R08 implementation commit | [`0bf29b00`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0bf29b00c51da7a9212c0c2f54b1490140833ca9) |
| Exact checked source tree | `701d32fc61b341ba90460d47a2f727c6a8a13d56` |
| Full workspace gate | Passed: **2,000 tests**, zero failed, 103 ignored; formatting, strict all-target Clippy and default-pack load passed |
| Final release build | Passed: `cargo build --release --locked` and all three release acceptance/viewer examples |
| Release captures, independent checkers and preservation hashes | Passed: all three 14-second modes; decoded records, resumed schedule, CPU/GPU geometry, replay and silence checks. R07 image/timeline/graph unchanged; audio differs only around the newly conservative wall-insertion handoff (see atmosphere handoff). |
| Publication and R08 hosted CI | Published; [49644149414](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49644149414) — **success** for `0bf29b00`; standalone and integrated jobs, including all CPU, Vulkan, thunder and Metal stages, passed |

The [R08 integration contract](atmosphere/storm-integration-r08.md) and current
[atmosphere handoff](atmosphere-next-steps.md) own the complete implementation,
resource limits, evidence and source identities. The five previous workstreams
have the following implemented outcomes:

1. **Physical attachment and branching:** bounded whole-segment queries against
   immutable centimetre snapshots and an explicit electrical profile precede
   random selection. Unknown data, missing bindings and budget exhaustion refuse
   the frontier. The grounded fixture retains exact surface contact separately
   from its field target and requires final convergence before an attachment-root
   pulse. Cubic26 normalizes drive by segment length. The new `--intracloud` mode
   uses constrained floating Cubic26 growth; the axial/all-clear R07 path remains
   available. See [physical growth](atmosphere/physical-growth-r08.md).
2. **Runtime work:** conservative physical-edge bounds reduce plasma work while
   preserving the reference image policy. Acoustic geometry traversal moves to
   a bounded shared Background lane with one submitted request, one coalesced
   replacement and complete stale-result identity checks. Live polling does not
   wait for queries; deterministic draining belongs to device-free capture.
   See [asynchronous acoustics](atmosphere/async-acoustics-r08.md).
3. **Cloud and surface transport:** admitted pulse-driven cloud irradiance and
   voxel-occluded surface flash use the exact Q12 snapshot decoder. Unknown or
   exhausted secondary queries retain uncertainty and add no guessed light.
   Cached visibility has explicit invalidation. This remains a bounded authored
   single-scattering tier; see [storm transport](cm-storm-transport.md).
4. **GPU electrical and ray-query prototypes:** a normalized-f32 field job is
   independently checked against original binary64 SI equations and charge.
   CPU growth remains authoritative. A separate explicit-adapter BLAS/TLAS
   fixture exercises the hardware ray-query API when run on suitable hardware;
   the storm compositor continues using compute Q12 traversal.
5. **Orchestration and target tooling:** versioned accepted-event records retain
   graph/pulse authority, preparation seed and stable identities; the viewer
   constructs both media from decoded records. Integer-time storm scheduling
   provides deterministic jitter, bounded catch-up and saved continuation.
   A [Windows/RTX acceptance helper](atmosphere/target-acceptance-r08.md) records
   automated results and separate manual observations. See [event records and
   schedules](atmosphere/event-records-r08.md). Native target acceptance has not
   been executed, and production weather ecology/network replication is outside
   this slice.

Focused R08 atmosphere verification passed 136 lightning tests. The GPU-field
CPU/oracle slice passed three tests, with its exclusive GPU test ignored in that
invocation. The updated shader-to-Metal gate passed. These focused results overlap the complete
2,000-test workspace pass. Five exclusive software-Vulkan regressions and three
release GPU-field fixtures also passed; generated MSL is translation evidence.

The previous R07 [hosted workflow
49226057489](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49226057489),
for source
[`9c34e139`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9c34e139dff37f3292b4cddb94e2063e628c0d24),
**succeeded in both standalone and integrated jobs**. Its historical pending
status below is superseded; those results validate R07, not current R08 changes.

B source synthesis, identities and resampling are untouched; there is no new
listening verdict. The ordinary application retains its legacy voxel density.
R08 does not establish native Windows window/DPI/minimize/recovery behavior,
physical RTX execution/timing, a physical audio-device run, DAC/display latency
or target-device performance. Those remain **not run**.

Next: run native target acceptance.
Production integration needs current world/snapshot binding, distinct weather
event admission, resolution/source-budget tiers, and incremental field work
checked against the CPU oracle. The inspection viewer remains capped at
320×240 internally; resizing its window does not establish native-resolution
performance. Preserve caller-owned world/provenance validation beyond this viewer.

The R07 and older sections below retain historical evidence and superseded plans.
Their “pending” states describe those recorded sessions.

## R07 historical workstream checkpoint: synchronized storm viewer

Development on 14 December 2026 is published on `feat/atmosphere-lightning` at
[`2345322`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2345322e7655ed3d551657ead052d540e475e6f6).
Its tree is `91c6cda306ae3e328988c9cda10a9b66db0fabf7`, exactly matching the
locally checked implementation. The [R07 contract](atmosphere/storm-viewer-r07.md)
and [atmosphere handoff](atmosphere-next-steps.md) own the behavior, resource
bounds, evidence and ordered next actions. The incorporated centimetre
foundation and its historical evidence remain preserved.

Completed: an opt-in windowed storm example and sequential capture through one
accepted camera/snapshot owner, direct lightning presentation, a shared rendered
sample clock, bounded prepared exposure, actual Kira playback, replay/retirement
and explicit material-path muting/restoration. Rejected camera or resize
proposals cannot move only the acoustic listener. Pending range corrections
accumulate while the accepted image continues receiving exposure updates.

The complete local gate passed: 1,949 workspace tests, zero failures and 100
ignored; formatting, strict all-target Clippy and default-pack load passed.
The R07 example contributes 32 CPU tests, with its separate software-Vulkan
owner regression also passing. The full release build and final 14-second
capture passed: 840 video frames, 672,000 audio frames, 460,800 exact ray/point
comparisons, identical replay flashes and nonzero 24,000-frame PCM prefixes,
unavailable-path silence, and two fully retired events. Final RGBA, WAV,
timeline and graph hashes match the preceding checked capture exactly.

The first [hosted R07 run](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49225364790)
passed its standalone job but failed a newer Clippy lint in an existing thunder
test. The test-only
[`9c34e13` followup](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9c34e139dff37f3292b4cddb94e2063e628c0d24)
passed 16 focused tests and strict local Clippy; its
[new hosted run](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49226057489)
is running as of 06:25:59 UTC on 14 December 2026: standalone passed and integrated
CPU checks are in progress. Runtime code is unchanged. Inspect this hosted run
before resuming implementation and resolve any concrete failure; its GPU/audio/
Metal stages were still pending when this checkpoint was recorded.
Local software Vulkan used llvmpipe, LLVM 19.1.7, Mesa 25.0.7-2+deb13u1.
No native window interaction, hardware audio, physical audio/display
synchronization, RTX performance or Apple runtime is established by those
checks. The ordinary application still uses its legacy density. This slice
adds neither voxel-constrained growth nor cloud scattering; surface flash
remains an unshadowed approximation. B source synthesis remains unchanged.

Next: add bounded candidate-segment voxel constraints and a reachable electrical
target fixture, then improve physical channel direction and attachment;
add conservative segment culling and asynchronous acoustic queries; integrate
cloud emission and occluded light; evaluate GPU field work and hardware ray
queries against CPU/software references; then finish target acceptance and
authoritative weather-event persistence. The atmosphere handoff records the
acceptance boundaries and order in detail.

This closeout changes only the two handoffs. The R06 and older sections below
are historical records; their pending-viewer plans are superseded by R07.

## R06 historical workstream checkpoint: coupled storm integration

Development on 14 December 2026 is published on
`feat/atmosphere-lightning` at `379cf432538ac5f9f067411ab2a97add265a64b1`,
incorporating foundation parent
`bc6484e91e42affb014bd30774aae85882ab657d`. The
[R06 contract](atmosphere/thunder-integration-r06.md) and
[atmosphere handoff](atmosphere-next-steps.md) own the complete implementation,
budgets, validation evidence, limitations and ordered next actions. The
[imported foundation handoff](1cm-foundation-imported-handoff.md) preserves the
other workstream's historical evidence; the combined source was checked anew.
The user explicitly approved publication to `Officialy/Lithium-Voxel-Engine`
on this feature branch on 14 December 2026. The published implementation has
the exact checked source tree `8100e67e973bc14debac5d7d835601677ac4c4f6` from
local `54bcdf070fbfd843acbf1abcd479ecdcd892233e`; the GitHub connector assigns
a new commit identity while preserving both merge parents.

Completed: owned thunder events; a bounded actual-Kira engine voice with
publication, completion, rate/reset acknowledgement and off-callback retirement;
moving-listener smoothing; exact centimetre material paths and a bounded cache;
shared physical graph/pulse input for sound and a Vulkan lightning composite;
an opt-in `--thunder-demo`; and a bit-preserving CPU field optimization.

The final repository gate passed: 1,917 workspace tests, zero
failures and 99 ignored, with fmt, strict all-target Clippy and
default-pack load passing. The full release build and actual application's
10-second thunder audio capture passed. Explicit software Vulkan verified the
new composite, imported centimetre/material/Int64/viewer cases and B05 slabs;
the full Metal translation passed. The new 320×240 image has 76,800 exact
CPU/GPU ray/point matches and zero composite byte error across primary,
restrike and late frames. The audio and GPU captures have identical physical
graph CSVs and matching current pulse times. Hardware audio/RTX/Apple runtime
was not tested; local evidence does not claim hosted CI success.

The normal application still has the legacy voxel density. The new inspection
scene is not a complete cloud renderer. Surface flash remains an unshadowed
approximation, coarse electrical growth is not voxel-conductor-coupled, and
the current linear segment scan has explicit admission limits. B's source
waveform is unchanged; new captures have no agent listening verdict.

Next: (1) present `CmLightningPass::color_view()` directly in a synchronized
windowed storm viewer, sharing camera/snapshot/clock with audio; (2) improve
physical channel direction and terrain/conductor attachment; (3) add segment
culling and bounded GPU field work against the CPU oracle; (4) implement cloud
emission and occluded lighting; (5) measure Windows/RTX/audio output and add
authoritative weather-event persistence. Do not reuse the material viewer's
status-color presenter unchanged: it would erase lightning over known air.

This closeout only edits the two handoffs. Executable source remains that
implementation. The prior R05 workstream record below is historical.

## R05 workstream checkpoint (historical)

Development on 13 December 2026 continues on `feat/atmosphere-lightning`, forked
from `hard-fork/1cm-foundation` at `c38ec36b8f32078ee82e1ad33dc029f223a90de4`.
The current implementation is [2d82925](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2d82925b29d7c242de688d1b34d66bcf470a0499),
based on R04 checkpoint `ab89580a0f99aa2a9da4333959f828d903b40841`.

The [R05 graph/scheduling path](atmosphere/thunder-graph-r05.md) now maps physical
channel geometry and current-pulse heating to a bounded set of spatial clap/roll
regions, preserving the selected B source. An exact integer simulation/device
epoch and fixed-capacity timeline schedule prepared events in stable ID order.
Completed owners remain retained and charged until control-side reclamation.
The render path neither allocates nor deallocates, including completion/errors;
fixed-listener direction and propagation gains add no pan modulation.

The generated fixture has 192 nodes, 191 edges, 54 branch points and eight mapped
source regions. Its final field solve converged and includes the complete graph.
Full/half-current and farther-listener captures share one export gain. Halving
current gives one quarter of the heating proxy and half the raw audio to float
roundoff; exported error is at most half a PCM24 step. Visual depths zero/five
produce 191/6,112 presentation segments with identical sound mapping, and 257/
1,024-frame callback partitions produce identical raw PCM. Zero current produces
no sources. The new arrangements await listening feedback; no agent listening
assessment was possible. B source synthesis/resampling is unchanged from R04.

Verification: 131 atmosphere all-target tests passed, zero failures/ignored. The
complete repository gate passed with 1,824 workspace tests, zero failures and
87 ignored; formatting, strict all-target Clippy and default-pack load passed.
The full release build and final release capture example passed. Two debug
allocator guards verify allocation/deallocation behavior for borrowed/filtered
playback and retained event completion. Decoded captures, CSV intervals and
source-diagram geometry passed independent checks; complete support and zero
clipped codes are verified. These test counts overlap. See the
[atmosphere handoff](atmosphere-next-steps.md) for exact counts, source identity,
resource accounting, provenance, actual timings and remaining limits.

The active audio engine has no installed thunder adapter. The new timeline is a
single-owner reference, not a cross-thread publication or hardware-clock reset
protocol. Banks, worker-unpublished events and caller output buffers still need
separate global ownership/budgeting. Moving-listener propagation, asynchronous
owner retirement and voxel acoustic queries remain work. Whole-edge spatial
quadrature, equal branch shares and independent pulse heating are explicit
approximations. The electrical and visual references retain their coarse
trajectory bias. GPU/Metal execution, audio hardware, Windows/RTX performance
and hosted CI were not run for this slice.

The separate foundation was observed at
`211d415e319ab2d0ca912a209ab8855b26598c78` during a read-only fetch. Its
[handoff at that revision](https://github.com/Officialy/Lithium-Voxel-Engine/blob/211d415e319ab2d0ca912a209ab8855b26598c78/docs/1cm-next-steps.md)
owns its evidence. Those changes have not been merged or validated here.
Reconcile that workstream before a viewer-hosted atmosphere adapter, then test
the combined source. Do not treat its GPU evidence as validation of this branch.

Next: make source/event ownership transferable, then add bounded publication,
completion and off-callback retirement to a dedicated engine voice. Connect a
real device epoch and explicit reset/rate handling before live output. Follow
with moving-listener/voxel propagation, visual frame exposure and field-growth
acceleration. Exact ordering and acceptance contracts are in the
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
implied by the diagnostic image or bounded laboratory viewers. The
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
