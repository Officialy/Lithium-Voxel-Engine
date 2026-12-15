# Atmosphere development — next steps and session handoff

## R10 world lightning and acoustic paths · 15 December 2026

[Implementation 431a6be](https://github.com/Officialy/Lithium-Voxel-Engine/commit/431a6be98c3d73bfccb8f619b23678d802ddeb43)
on `feat/atmosphere-lightning`. Run
`cargo run --release --locked -p lithium-app -- --no-title --storm-preview 7`.
Use `--storm-kind ground` to force a contact attempt or `--storm-kind intercloud`
to see the horizontal discharge first. The opt-in application preview uses
the ordinary world, with no edits to save data or the separate cm viewer.

- Surface light uses one directional shadow query and a capped indirect
  approximation. Water has a directional highlight and foliage can transmit
  backlight. The transient stays out of accumulated direct RGB.
- Birth-timed, depth-tested channel pieces follow the same graph and
  voice cursor as the sound. The second pulse follows by 92 ms. Ground
  placement fits a plane solution to a solid top and checks refined lines.
  Horizontal charge separation approximates an intercloud event.
- B's bank is unchanged. Material thickness, short two-leg detours,
  enclosure probes and up to two delayed early reflections now contribute.
  See [budgets](systems/atmosphere.md#work-and-storage-limits).

### Evidence

Local `RUST_TEST_THREADS=1 bash scripts/check.sh` passed with 2,006
workspace tests passed, zero failures, 103 ignored and default pack load.
Concurrent builds and captures previously caused a resize streaming timeout.
No timeouts were changed. The full run started before the final scheduling
adjustment. Rechecked formatting, strict workspace Clippy, five targeted
application storm tests, locked release build and audio after that change.
63 Metal translations passed. The [hosted workflow](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49668999156)
was running at handoff.

Low preset, three levels, LOD window 9, simulation distance 12, hour 19,
seed 7. Software Vulkan at origin with FOV 108, 640×360, yielded mean
8-bit RGB in the bottom third of 26.22 at frame 21 and 140.35 at 22
(R09 measured 26.22 and 27.12). Directional tree shadows cross the snow.
The 768×432 sky camera `0,65,0,0,24` shows the 764-piece intracloud graph.
The ground example has 96 pieces. Cloud glow can wash out fine channels
and the coarse field grid is still visible in branch angles.

The 33 s 48 kHz origin mix had equal SHA-256 before and after moving
listener work to the frame tier. The two event means were 0.162 and
0.219 ms across 140 and 127 batches, with a worst of 5.779 ms. These
outdoor paths were unobstructed. A previous background-tier run under
load stalled for 2252 ms. Host load varied, so treat this as a scheduling
risk and a spot check. The timings exclude source construction and mixing.
Ground event batches averaged 0.290 and 0.269 ms and peaked at 5.995 ms.
At camera `0,12,0,0,0`, both events had all 16 direct paths obstructed
and no echoes. The decoded PCM matched a storm-disabled control exactly.
The two means were 0.136 and 0.132 ms with maximum 1.444 ms. Room measurements are still pending. No physical RTX or device playback was tested.

### Next work

1. Measure frame GPU timestamps, water highlights and moving listener
   tails in a furnished room on native Windows/Vulkan. Budget quality
   tiers from the results. Move path queries onto immutable world data
   if frame-tier waits remain significant.
2. Drive charge placement from cloud volumes and terrain-aware boundary
   conditions. Taper fine branches, reduce grid alignment and preserve
   contrast through peak cloud light.
3. Connect saved weather, stable event anchors and replay to authoritative
   centimetre snapshots with explicit unknown cells and material identity.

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

## Previous checkpoint: R08 physical storms, bounded transport and replay

R08 was published on 15 December 2026 to the existing feature branch. Local
workspace, release and capture evidence is complete. The implementation SHA
and checked tree below identify the source. Hosted CI passed for that exact
implementation; native target observations remain unexecuted.

| Item | State |
|---|---|
| Branch | `feat/atmosphere-lightning` |
| Starting published revision | [`602ab6e`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/602ab6e37429fa0d508e060a0bd33575afaf301f) |
| R08 implementation commit | [`0bf29b00`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0bf29b00c51da7a9212c0c2f54b1490140833ca9) |
| Exact checked source tree | `701d32fc61b341ba90460d47a2f727c6a8a13d56` |
| Publication | Published to the existing feature branch with the checked tree; hosted run below |
| Session | 15 December 2026 |
| Integration contract | [R08 storm integration](atmosphere/storm-integration-r08.md) |
| Physical growth and replay contracts | [Physical growth](atmosphere/physical-growth-r08.md), [event records and schedules](atmosphere/event-records-r08.md) |
| Runtime and transport contracts | [Asynchronous acoustics](atmosphere/async-acoustics-r08.md), [bounded storm transport](cm-storm-transport.md) |
| Target-machine entry point | [Windows/RTX acceptance](atmosphere/target-acceptance-r08.md) |
| Source direction | User-selected B sound synthesis, source identities and resampler retained; no new listening verdict |

### Outcomes across the five R07 workstreams

1. **Physical candidate admission and richer branching are implemented.** The
   atmosphere crate's generic segment contract classifies every driven admitted
   candidate before random selection or graph mutation. The centimetre host uses
   an immutable snapshot and an independently bound electrical material profile.
   Missing geometry, unbound electrical materials, identity changes and exhausted
   query work refuse the complete frontier. The grounded fixture places its
   electrical bottom sample at 10 cm, inside the 0–12 cm floor, and retains the
   actual surface contact separately. The complete attached conductor must
   converge before an attachment-root return pulse is published. Opt-in Cubic26
   directions normalize drive by physical length; the original axial/all-clear
   reference remains available. The new `--intracloud` viewer mode uses the
   floating dipole with Cubic26 and the same voxel constraints, preserving broad
   cloud topology without inserting artificial branches. Its factory rejects
   unknown or under-budget geometry instead of publishing that partial event.

2. **Runtime work is reduced under explicit ownership and bounds.** Conservative
   bounds over each physical edge skip plasma closest-point work while retaining
   canonical image accumulation and the R07 surface term. Acoustic material-path
   traversal runs on the shared Background lane. One submitted request and one
   coalesced replacement bound pending work; complete event/pose/scene/snapshot/
   registry/profile identity rejects stale results. Ordinary live polling does
   not wait for geometry work. Explicit device-free capture can drain the lane
   deterministically. Existing source cursors, initial unknown-path muting,
   motion ramps and off-callback retirement remain part of the audio contract.

3. **Cloud emission and voxel-occluded surface light are implemented.** An
   admitted transport tier gathers all physical-edge exposures into bounded
   emitter bins, caches an irradiance grid and integrates an authored cloud
   density with fixed work. Exact Q12 snapshot traversal supplies secondary
   visibility. Unknown, exhausted and invalid queries contribute no guessed
   light and retain uncertainty status. Exposure-only frames reuse visibility;
   camera, snapshot and resource changes follow explicit invalidation rules.
   This is pulse-driven isotropic single scattering, with a spatial sampling
   approximation; it is not a complete independently lit weather cloud or
   multiple-scattering solver.

4. **GPU electrical work and hardware ray-query acceptance have separate
   prototypes.** `storm_field` admits a normalized-f32 weighted-Jacobi job with
   prescribed boundaries and one floating conductor, then checks the original
   binary64 SI equations, boundary error and surface charge after readback.
   Nonfinite verification arithmetic is refused. The binary64 CPU solver still
   controls leader selection and final attachment convergence. A separate
   feature-gated AABB BLAS/TLAS ray-query fixture requires an explicitly named
   discrete Vulkan adapter for hardware acceptance. The storm compositor still
   uses compute Q12 traversal; the fixture does not establish a production RTX
   lighting backend or measured RTX speedup.

5. **Scheduling, persistence and target-acceptance tooling are implemented;
   native acceptance remains unexecuted.** `AcceptedEvent` stores accepted graph
   geometry, canonical pulses and their roots, stable lineage/serial identity,
   preparation seed and caller-owned provenance in a checked versioned record.
   The viewer builds both visual and sound preparation from the decoded record,
   with no regrowth. `StormSchedule` uses integer microseconds, deterministic
   interval jitter and preparation seeds, bounded FIFO catch-up and a checked
   save/load continuation. The sequential fixture schedules two replay intents
   and restores its schedule before the second. The Windows acceptance helper
   pins automated GPU stages to one exact discrete adapter and retains results;
   physical window/audio observations remain separate manual evidence. These
   are orchestration and persistence foundations, not network replication,
   production world-save integration or automatic weather charge evolution.

### Executed local evidence and publication closeout

The previous R07 hosted workflow is now closed: [run
49226057489](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49226057489),
for source
[`9c34e139`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9c34e139dff37f3292b4cddb94e2063e628c0d24),
**succeeded in both standalone and integrated jobs**. This supersedes the
historical R07 “running” statements below; it is not CI evidence for R08 source.

| Gate | Current state |
|---|---|
| R08 focused atmosphere lightning tests | Passed: 136 tests, including constrained dipole refusal, contact convergence, directional fixtures, record validation and schedule continuation |
| R08 GPU-field CPU/oracle tests | Passed: 3 tests; the exclusive GPU test was ignored in that focused invocation |
| R08 shader-to-Metal translation | Passed for the updated shader gate; generated MSL is not Apple runtime execution |
| Complete `scripts/check.sh` | Passed: **2,000 tests**, zero failed, 103 ignored; formatting, strict all-target Clippy and default-pack load passed. Final-source Clippy repeated after the validation-wrapper fix. |
| Final full release build | Passed: `cargo build --release --locked` and all three release acceptance/viewer examples |
| Final software-Vulkan acceptance and release capture matrix | Passed: grounded, intracloud and R07, each **840 frames / 672,000 PCM frames / 460,800 CPU–GPU geometry pairs**; five exclusive software-Vulkan regressions and all three release GPU-field fixtures passed |
| Independent capture verification, replay and B preservation hashes | Passed: accepted records, schedule restore, causal PCM, 24,000-frame replay prefixes, unavailable-path silence and both event retirements. R07 image/timeline/graph hashes preserved; see the explicit wall-insertion PCM delta below. |
| R08 hosted CI | [49644149414](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49644149414) — **success** for `0bf29b00`; standalone and integrated jobs, including all CPU, Vulkan, thunder and Metal stages, passed |
| Native Windows window/DPI/minimize/recovery | Not run |
| Physical RTX execution and timing | Not run |
| Physical audio device, listening pass and DAC/display timing | Not run |

Focused counts overlap the eventual workspace total. The preserved frozen axial
unit oracle is the 9³/seed-41, 24-node case from `602ab6e`: 23 unit edges, six
branch points and a converged final solve. It is distinct from the full
19³/192-node R07 viewer regression. The release captures used llvmpipe / LLVM 19.1.7 / Mesa 25.0.7 Vulkan CPU.
Grounded mode retained 24 physical edges, six branch points, 96 visual segments
and 14 acoustic components; intracloud retained 191 edges, 51 branch points,
764 segments and 30 components. Both use eight emitter bins and a 16³ grid,
retaining **11,035,120 additional logical GPU bytes** for transport.

R07 preservation compares the saved R07 PCM directly, not just a new render.
The raw image, timeline and physical graph remain byte-identical. Exactly 3,908
stereo frames differ, all within frames 120,801–125,411 (2.5166875–2.6127292 s),
around the inserted wall. Every sample outside that interval, including the
complete second replay, matches. Scene identity changes now bypass the 20 Hz
pose cadence: wall insertion is admitted at frame 150 / device frame 120,800,
whereas R07 waited until frame 151 / device frame 121,600. The 800-sample earlier
target starts the first differing ramp sample at 120,801; its filter state then
settles. Offline muting and the completed replacement drain at the same callback
boundary. The selected B synthesis is unchanged.
The whole R07 compatibility WAV therefore has a new hash and must not be called
byte-identical. Its current SHA-256 is
`b61bc3cf48a94c71d3d3c5783b3556aae03ba783ff6300b353c30fe3137b3f60`.

The actual software BLAS/TLAS fixture executed eight queries: five hits,
three misses, five candidates and zero CPU parameter error. The 19³ / 1 MV
GPU field fixture differed by at most 1.7456474 V (1.7456474×10⁻⁶ of scale),
with 0.15894572 V residual and 1.6328179×10⁻¹² C charge error. No GPU timestamp
or native performance claim follows from software execution.

### Boundaries and next concrete actions

The ordinary application retains its legacy voxel density and renderer; R08 is
the separate finite centimetre inspection path. Cubic26 remains a cubic lattice
with a conservative no-merger rule. Exact surface contact does not remesh the
electrical operator at that surface, and voxel blockers do not yet provide a
complete heterogeneous dielectric field. CPU growth and the blocking GPU field
prototype remain preparation work, not an established frame-time budget.

B synthesis is unchanged. Its native source remains 22.05 kHz/PCM16-equivalent;
48 kHz/PCM24 export does not create additional source bandwidth. The new graph,
transport and asynchronous ownership paths require their own acceptance evidence
and eventual user listening feedback.

Execute the separate
Windows/RTX/audio acceptance entry point on the target machine. Next production
work should connect current world/snapshot authority to event admission, add
resolution and source-budget tiers beyond this 320×240 inspection viewer, and
introduce a weather-state owner that prepares distinct bounded events. Incremental
GPU field/growth work needs CPU-oracle comparisons; full cloud rendering needs
background extinction and independently lit density. Native measurements should
guide the first frame-time budgets.

The R07 and older records below preserve their historical observations and
superseded plans. Their pending checks and implementation boundaries describe
those checkpoints, not the published R08 implementation.

## R07 historical checkpoint: synchronized storm viewer

| Item | State |
|---|---|
| Branch | `feat/atmosphere-lightning` |
| Implementation | [`2345322`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2345322e7655ed3d551657ead052d540e475e6f6) |
| Test-only compatibility followup | [`9c34e13`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9c34e139dff37f3292b4cddb94e2063e628c0d24) |
| Prior published checkpoint | `c4d578c78b3e0b3aadbc5bae83ec3a579df175cc` |
| Checked source tree | `91c6cda306ae3e328988c9cda10a9b66db0fabf7` |
| Session | 14 December 2026 |
| Publication | Published to the existing feature branch under the continuing authorization |
| Contract | [R07 storm viewer](atmosphere/storm-viewer-r07.md) and [numerical approximation](systems/atmosphere-math.md#r07-cumulative-exposure-approximation) |
| Source direction | Preserve the user-selected B source; no new listening verdict |

### Delivered behavior

`cm_storm_viewer` presents lightning and drives the actual Kira thunder voice
through one accepted runtime owner. One physical graph, pulse pair, exact Q12
camera, immutable centimetre snapshot and scheduled device-frame origin feed
both media. The window path opens hardware audio explicitly; `--silent` uses
a stepped inspection clock. Sequential capture exercises that same owner with
device-free Kira.

Complete visual proposals are validated before submission. Camera changes reuse
the pass; resize and snapshot changes stage replacements. Direct color
presentation preserves emission over known air. Rejected proposals retain the
accepted geometry and listener. Resize recovery preserves cumulative range
corrections, suppresses identical failures and advances accepted exposure so a
failed resize cannot freeze a flash.

Background preparation builds a cumulative exposure table on a 100 microsecond
grid. Runtime uses bounded interpolation without pulse quadrature or allocation.
Complete-bin energy is retained within numerical rounding; energy may be
redistributed within a bin. Exposure intervals follow the voice's rendered
sample counter and commit after image submission. Hidden and long-stalled views
discard stale intervals explicitly. This does not measure DAC/display timing.

Audio keeps the B waveform and source identity. Material queries use accepted
geometry and complete endpoint/snapshot/registry/profile cache identity under
fixed work allowances. Unknown paths receive zero-pressure targets. Initially
unknown components start muted and can resume at their current cursor; later
targets ramp over 50 ms. Replays receive new IDs only after prior ownership is
reclaimed. Device rate/epoch changes require restarting this example.

### Actual R07 verification

| Gate | Result |
|---|---|
| Complete `scripts/check.sh` | Passed: formatting, strict all-target Clippy, workspace tests and default-pack load |
| Workspace tests | 1,949 passed, 0 failed, 100 ignored |
| R07 example CPU suite | 32 passed, 0 failed, 1 GPU test ignored; included in workspace total |
| Explicit R07 software-Vulkan owner regression | Passed: 1 test, direct presentation, reuse, snapshot identity and rollback |
| Full `cargo build --release --locked` | Passed |
| Final release sequential capture and independent checker | Passed; RGBA, WAV, timeline and graph hashes unchanged from the preceding checked capture |
| Added documentation links and whitespace | Passed |
| Compatibility followup | Passed: 11 thunder-voice tests, 5 reference-capture tests and strict workspace all-target Clippy; runtime code unchanged |
| Hosted CI | Running at 06:25:59 UTC on 14 December 2026: [followup workflow](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49226057489); standalone passed, integrated CPU checks running; first run failed the newer Clippy rule described below |

The 14-second seed-7 capture has 840 video frames and 672,000 stereo sample
frames at 48 kHz. Six images supply 460,800 exact CPU/GPU ray-and-point
comparisons. Primary and restrike images match their replay images byte for
byte. The first 24,000 event-relative PCM frames also match and contain nonzero
audio. The checker verifies causal onset, finite pulse support, unavailable-path
silence, complete tails and two naturally retired events. Voice accounting
returns to its 1,750,808-byte baseline with zero event reservations.

The sequence moves the camera at 1–2.5 s, enables a wall at 2.5–5 s, makes
geometry unavailable at 3–3.5 s, restores the initial camera/scene at 5 s and
requests replay at 7 s. Each step renders PCM first, accepts its visual interval,
then publishes acoustic targets for later blocks. The 20 Hz path cadence and
50 ms ramp are explicit; camera/material switching is not sample-exact.

The fixture retains 191 physical edges, 54 branch points, 764 visual segments
and 24 acoustic components. The exposure table uses 918,384 bytes. Maximum image
size is 320×240, with at most 64 Mi pixel/segment visits admitted. The unchanged
linear shader still scans 58,675,200 pairs for a nonzero full-size exposure.
The accepted/staging camera vectors reserve 7,372,800 logical bytes. The fixed
acoustic cache retains 11,808 bytes; this capture records 35 path updates, 840
queries, 420 cache hits and 123,398 charged probes.

Local execution used Rust 1.95.0 and software Vulkan llvmpipe, LLVM 19.1.7,
Mesa 25.0.7-2+deb13u1. The ignored hardware/benchmark tests remain excluded from
the ordinary workspace gate. No native window interaction, physical audio
device, DAC/display latency, RTX performance or Apple runtime was tested.
The fixed sample clock and blocking capture readback are correctness evidence,
not a real-time performance measurement. No WGSL changed in R07; earlier Metal
translation evidence belongs to R06 until the hosted followup check completes.

The prior R06 hosted run reached a Rust 1.100.1 Clippy diagnostic for stereo
`chunks_exact(2)` inspection. R07 uses `as_chunks::<2>()` in that capture path.
The first R07 run exposed the same lint in an existing thunder test; the published test-only
followup updates that loop and two PCM24 inspection loops. Runtime sound and
rendering remain unchanged. Hosted results are recorded separately from local
validation.

### Remaining boundary and ordered next actions

On resumption, inspect that hosted run first and resolve any concrete failure.
Local gates above have completed; the hosted GPU/audio/Metal stages were still
pending when this checkpoint was recorded.

The main application retains its legacy voxel density. The storm viewer is a
finite centimetre integration laboratory. Physical growth still has visible
six-neighbour directional bias and no validated terrain/conductor attachment;
surface flash is unshadowed. Cloud-volume emission and actual RTX ray queries
remain unimplemented. B's native source remains 22.05 kHz/PCM16-equivalent;
48 kHz/PCM24 export does not create new source detail.

1. **Constrain physical candidates before changing their directions.** Add
   bounded snapshot/profile-bound checks for each proposed channel segment and
   a deliberately reachable grounded-target fixture. Preserve the six-neighbour
   field/current oracle first, with an unrestricted adapter reproducing the
   existing graph. Unknown geometry, unbound electrical materials and exhausted
   work remain explicit outcomes. Follow with orientation-bias fixtures and a
   separately validated richer candidate scheme; visual refinement stays out
   of electrical and acoustic authority.
2. **Reduce runtime work.** Add conservative tiled or hierarchical segment
   culling against unchanged composite/hit/status references. Move material-path
   queries to a bounded asynchronous lane with snapshot/pose generations so
   stale results cannot replace current targets.
3. **Integrate cloud emission and occluded light.** Inject pulse-driven channel
   emission into a cloud volume and replace the unshadowed surface proxy with
   bounded visibility queries. Give transport/scattering tiers explicit work
   and quality limits.
4. **Prototype GPU electrical work and hardware ray queries separately.**
   Compare residuals, charge constraints and growth outcomes with the CPU
   reference. Measure acceleration-structure build/update cost and feature-gated
   ray-query lighting on supported hardware, retaining the software fallback.
5. **Complete target acceptance and weather orchestration.** Exercise the native
   window, audio output, DPI/minimize/recovery and actual timing; collect listening
   feedback. Add stable persisted/replicated event identities and configurable
   storm scheduling after those contracts are established.

The immediate attachment fixture needs a deliberate geometry change.
`DipoleConfig::centimetre` places its 19-sample vertical field at 50–612.5 cm,
with 31.25 cm spacing, whereas the R07 floor occupies 0–12 cm. Existing lattice
targets cannot reach that floor. The roof occupies 208–220 cm between field
samples at 206.25 and 237.5 cm, so checking only candidate endpoints would miss
a crossing. Use segment-level centimetre queries and an explicitly bound
electrical material profile; the acoustic transmission table is not an
electrical conductor model. A later 26-neighbour mode must normalize drive by
physical edge length and define diagonal contact and new candidate/work bounds.
Off-grid growth requires a separate field/graph coupling contract.

The attachment slice must validate candidates before random selection or graph
mutation. An unavailable candidate cannot silently vanish from the probability
distribution. Retain exact contact cell/face/position separately from its field
cell; an approximate `RayHit::t_m` is not authoritative impact geometry. Require
a converged final field covering the complete attached graph before publishing
a return pulse. `GrowthStop::Attached` alone does not certify that solve. Route
the same pulse's root from the attachment node into both light and audio; the
current laboratory helper starts at `NodeId(0)`. An all-clear adapter must retain
the existing RNG order, graph/times, solver results and mapped source inputs.
Admit geometry queries and their cache separately; six directions at 192
accepted parent nodes bound directed candidate-edge entries to 1,152.

Generated media and evidence stay outside Git. This documentation closeout
changes only the two handoffs; executable source is the implementation above.
The following R06 and older sections retain historical evidence and superseded
plans. The R06 merge preserves the incorporated centimetre foundation history.

## R06 historical checkpoint: engine ownership, propagation and GPU exposure

| Item | State |
|---|---|
| Branch | `feat/atmosphere-lightning` |
| Implementation | `379cf432538ac5f9f067411ab2a97add265a64b1` (published source tree) |
| Prior atmosphere checkpoint | `526db4a5920e2508c013aa2bd8bf44f9edb5ab01` |
| Incorporated foundation parent | `bc6484e91e42affb014bd30774aae85882ab657d` |
| Session | 14 December 2026 |
| Publication | Explicitly approved on 14 December 2026; published to the existing feature branch |
| Source direction | Preserve the user-selected B source; no new listening verdict |
| Contract | [R06 engine, material propagation and GPU integration](atmosphere/thunder-integration-r06.md) |

### Completed implementation

All four R05 implementation tracks are now connected in a bounded integration
slice. `OwnedThunderEvent` transfers immutable source ownership without a
self-reference. `ThunderControl` and `ThunderVoice` use fixed publication and
retirement rings, pipeline-wide retained-byte admission and explicit sample
epochs. Completed, cancelled, late and rate-invalid owners stay charged until
control-side reclamation. Rendering, rate changes and owner return do not
allocate or deallocate on the callback. Explicit reset acknowledgement is
separate from an already-muted rate revision; stale epochs cannot unmute it.

The dedicated `PreparedStereo` Kira voice keeps the Events group/master limiter
but avoids applying another panner or reverb send. It is outside ordinary
emitter idle pools. The opt-in application flag `--thunder-demo [SEED]` installs
one full-size field-grown strike after worker preparation, steers it from the
camera at up to 20 updates per audio second, and drains retirement. Device
restart cancels this one-shot without replay. The default content path does not
add a thunder event.

`MovingThunderState` retains source cursors after onset and ramps gains/filter
coefficients. Pending arrivals can change; a started clap cannot restart when
the listener moves. Exact centimetre `material_path` measures every known
interval through a half-open segment, including uniform solids and the space
behind a barrier. Registry-bound authored acoustic tables derive attenuation
and low-pass transfer. Missing geometry, unbound materials and exhausted work
remain explicit outcomes. A fixed 64-entry cache reuses complete results keyed
by both Q12 endpoints and scene/snapshot/registry/profile identity.

The current centimetre foundation is merged with its material viewer, exact
Q12 surface reconstruction, native Int64 option and B05 fixtures. The new
`CmLightningPass` consumes its existing hit/surface packets and the physical
graph/current pulses shared with thunder. Pulse exposure and visual refinement
are separate from acoustic source identity. Zero exposure restores the material
image exactly; unavailable pixels retain base RGBA and independent status.
The host must submit before reusing one pass's uploaded bindings.

### Actual verification

| Gate | Result |
|---|---|
| Complete `scripts/check.sh` | Passed: fmt, strict workspace all-target Clippy, workspace tests, default-pack load |
| Workspace results in that gate | 1,917 passed, 0 failed, 99 ignored |
| Full `cargo build --release --locked` | Passed |
| Dedicated engine voice/failure/restart tests | 18 passed; included in workspace total |
| Atmosphere motion allocation guard | Passed; included in workspace total |
| New lightning CPU tests / explicit Vulkan test | 7 / 1 passed; CPU tests included above |
| Imported centimetre GPU suite | 14 passed on software Vulkan |
| Native Int64 surface/material subset | 5 passed; overlaps imported suite |
| Centimetre viewer GPU tests | 6 passed |
| B05 CPU example / release reference | 5 passed / passed |
| Complete shader-to-Metal translation | 60 translations passed |
| Release real-Kira capture / independent PCM checker | Passed: four PCM24 captures, shared gain, causal onset, complete tails and retirement |
| Actual application `--audio-render --thunder-demo 7` | Passed: 10 seconds at 48 kHz stereo; event finished and retired |
| Graph coupling / cache preservation | Audio and GPU graph CSVs identical; all four WAVs byte-identical before/after cache |
| Local documentation links / staged whitespace | Passed |

Test totals overlap. Ignored hardware/benchmark suites remain ignored in the
ordinary workspace gate; the explicitly listed software-Vulkan tests were run
separately. The hardware audio device, Windows runtime, RTX GPU and Apple
runtime were not available. The local CI workflow is extended to this branch.
The user explicitly approved publication to
`Officialy/Lithium-Voxel-Engine` on `feat/atmosphere-lightning` on 14 December
2026. The connected GitHub publication preserves both merge parents and the
exact checked source tree `8100e67e973bc14debac5d7d835601677ac4c4f6`; its commit
identity differs from local `54bcdf070fbfd843acbf1abcd479ecdcd892233e` because
the connector authors a new commit. Hosted CI results are not yet recorded
here; the local checks above remain the execution evidence.

The miniature capture has 191 physical edges, 54 branch points, 764 visual
segments and 24 mapped acoustic components. Its two pulses start at 115,500 and
155,500 microseconds. All 76,800 exact ray/point pairs matched CPU reference;
the primary/restrike/late GPU composites had zero byte error. Primary and
restrike change 5,560 and 4,728 pixels; the late image is the exact baseline.
Prepared visual host storage is 43,176 bytes, additional logical GPU storage
346,960 bytes. The linear shader visits 58,675,200 pixel/segment pairs in this
320×240 capture; software submission/readback timing is not an RTX frame budget.

The three-source bank retains 1,725,608 bytes. The normal-size voice capture
returns from 1,757,816 to 1,750,808 admitted bytes after retirement, with zero
event reservations. The moving fixture makes 1,560 path lookups, including
780 cache hits and 163,639 newly charged tree probes. Cache storage and caller
geometry/output remain separate from the voice budget. The wall/open total
energy ratio is 0.012400; its normalized first-difference energy ratio is
0.125591. These are authored-material capture measurements, not calibrated
acoustic properties.

The weighted-Jacobi residual pass now caches each next stencil target in its
existing scratch array. Serial interleaved release runs for seeds 7/11/42
observed growth speedups of 1.778×/1.919×/1.798×, with every graph/source CSV,
nine WAVs and non-timing report field unchanged. Average observed growth fell
from 8.468 to 4.625 seconds. The field is still CPU/reference work; no extra
field buffer was introduced. The scale regression verifies equal voltage,
residual, iteration count and branching, with charge scaled by geometric size.

### Remaining boundary and ordered next actions

The active application still uses its legacy 16-cells-per-metre world, so the
one-shot app demonstration has an explicit open acoustic path. Exact material
queries and GPU lightning run in the separate centimetre snapshot. The new
composite is not yet presented by a windowed storm viewer. Its surface flash is
an unshadowed direct-light approximation, and the field-grown channel is not
yet constrained by voxel conductors or validated ground attachment. The coarse
six-neighbour growth bias remains visible. B synthesis is unchanged; native
source information remains 22.05 kHz/PCM16-equivalent despite PCM24 export.
New arrangements still need user listening feedback.

1. **Add the synchronized windowed storm viewer.** Share one physical event,
   integer epoch, camera and snapshot between sound and `CmLightningPass`.
   Present `color_view()` directly: the existing material presenter replaces
   known-air misses and would erase plasma there. Preserve explicit resize,
   resource retirement, missing-geometry and queue-ordering behavior.
2. **Improve channel fidelity and voxel attachment.** Reduce the six-neighbour
   directional bias with a separately validated physical growth method, couple
   conductor/terrain queries and termination, and keep render refinement out
   of acoustic authority. Preserve the current CPU field/current oracle.
3. **Scale the visual and electrical work.** Add tiled/hierarchical segment
   culling against unchanged image references. Move bounded field work to GPU
   with residual/charge/trajectory acceptance checks and worker scheduling;
   retain the CPU fallback. Do not present current four-second growth or the
   software linear composite as real-time RTX performance.
4. **Add cloud-volume illumination and occluded surface light.** Reuse pulse
   exposure and segment bounds, then integrate the engine's accelerated ray
   path where supported. Cloud multiple scattering and real RTX execution
   require their own captures and target-device profiles.
5. **Finish host acceptance and weather orchestration.** Measure Windows audio
   output and RTX timing, handle physical DAC presentation/drift, persist and
   replicate authoritative weather events, and collect listening feedback.
   Reflections, diffraction, refraction and Doppler remain separate tiers.

This closeout changes only the two handoffs; executable source is the exact
implementation identified above. Generated captures, reports and logs remain
outside Git. The imported foundation history is preserved in
[its separate handoff](1cm-foundation-imported-handoff.md).

## R05 checkpoint: historical physical graph sources and timeline

| Item | State |
|---|---|
| Branch | `feat/atmosphere-lightning` |
| Implementation | [2d82925](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2d82925b29d7c242de688d1b34d66bcf470a0499) |
| Prior checkpoint | `ab89580a0f99aa2a9da4333959f828d903b40841` (R04 closeout) |
| Session | 13 December 2026 |
| Source direction | Preserve the user-selected B model; no new listening verdict yet |
| Current contract | [R05 graph and scheduling checkpoint](atmosphere/thunder-graph-r05.md) |

`MappedThunder` now derives a bounded set of source regions from the physical
`ChannelGraph` and current pulses. Per-pulse rerooting and equal outward current
splits feed analytically attenuated squared-current edge integrals. Fixed spatial
cells group weighted edge centroids into stable cached clap/roll keys. Pressure
uses a fixed reference heating and scales with current; excess gain rejects the
map instead of normalizing it. Visual refinement is not an input.

`DeviceClockEpoch` maps exact integer simulation timestamps to device frames.
`ThunderPlayback` admits prepared owners into fixed-capacity slots, mixes in
canonical event-ID order and requires contiguous, bounded output blocks. Errors
leave callback output/state unchanged. Completed events keep their slots and
heap charges until control-side reclamation. The debug guard verifies that
rendering, including completion and invalid calls, neither allocates nor
deallocates for borrowed and filtered sources.

The complete generated-graph capture uses 192 field-grown nodes, 191 physical
edges and 54 branch points. Eight source regions cover every edge: two clap and
six roll. The final field solve converged at 0.049814 V residual and includes all
192 nodes. This is a floating bidirectional discharge with authored charge
lobes, not an attachment validated against voxels.

Full-current (30 kA), half-current (15 kA), and farther-listener WAVs share one
export gain. The half-current heating proxy is one quarter of full, and the raw
signal scales by one half up to a half-minimum-f32-subnormal residual. Exported
PCM24 differs from half the full-current file by at most half a PCM24 step.
Visual depths zero/five produce 191/6,112 presentation segments with identical
mapping. Zero current produces no sources. Different callback block partitions
produce identical raw PCM. Exact integer epochs beyond `2^53` preserve the
1,000,003 µs offset as 48,001 frames at 48 kHz.

### R05 verification (historical)

| Gate | Actual result |
|---|---|
| Atmosphere all-target tests | 131 passed; zero failures/ignored |
| Complete `scripts/check.sh` | Passed: formatting, strict workspace all-target Clippy, workspace tests and default-pack load |
| Workspace tests in that gate | 1,824 passed; zero failures; 87 ignored |
| Full `cargo build --release --locked --offline` | Passed |
| Release generated-graph example | Passed on the final implementation; full/half/distant captures produced |
| Independent decoded-file checker | Passed: shared gain/current scaling, exact epoch/arrival intervals, complete support, no clipped codes, CSV and SVG parity |
| Callback allocation/deallocation guards | Two tests passed, including retained event completion and error paths |
| Independent mapper/playback reviews | No remaining blockers; stable pressure conversion hardening incorporated |
| Documentation links and whitespace | Passed |

The 131 atmosphere all-target tests comprise 101 library, 12 refinement, two
allocator guards, five transport and eleven example-target tests. The workspace
run includes the first 120, so these totals overlap and must not be added.
The separately invoked default-pack check is also already in the workspace
count. No GPU/Metal execution, audio hardware, Windows/RTX profile or hosted CI
was run for this CPU-only slice.

The cached three-source bank retains 1,725,608 bytes. Mapping retains 1,824 bytes
with a conservative 13,856-byte cumulative preparation bound. The filtered
eight-source event retains 5,138,576 bytes. Timeline storage is 3,544 bytes empty,
5,141,960 bytes with that completed event retained, then 3,544 bytes after
explicit reclamation. Bank/output/worker-unpublished owners remain separately
budgeted. Defaults/hard limits and approximation details are in R05.

One shared-host release run observed 5.80 s for channel growth, 309 ms for bank
preparation, 0.228 ms for mapping, 22.3 ms for near-event/timeline preparation and
0.965 ms for the full 7.285-second nearby timeline including travel silence.
These are observations, not controlled benchmarks or callback deadlines. Field
growth remains an offline/reference cost. The B synthesis and resampler are
unchanged; numerical pipeline checks do not establish realism of the new mix.

### R05 boundary (superseded)

The active `AudioEngine` still has no thunder voice. The new timeline is
single-owner and synchronous; it does not publish objects between threads,
read/reset a hardware clock, handle device-rate changes, or retire owners from
another thread. Prepared events still borrow their source bank. Moving-listener
retiming, voxel occlusion/material acoustics, live clouds, GPU field solving and
validated world impacts remain unimplemented.

Physical sources use whole-edge centroid quadrature and fixed cells; changes to
physical edge subdivision/cell width are not invariant. Equal branch-current
splitting and separate pulse integrals are engineering proxies, with no overlap
cross terms, resistance model or calibrated acoustic efficiency. Region bounds
expose their extended spatial support. The existing six-neighbour trajectory
bias and visual refinement contracts are unchanged.

The independent foundation was observed again at
`211d415e319ab2d0ca912a209ab8855b26598c78` by read-only fetch. Its
[own handoff](https://github.com/Officialy/Lithium-Voxel-Engine/blob/211d415e319ab2d0ca912a209ab8855b26598c78/docs/1cm-next-steps.md)
owns that evidence. It is not merged or validated here.

### R05 planned actions (superseded)

1. **Make prepared ownership transferable.** Introduce a bounded immutable owned
   source representation that preserves B and avoids a self-referential bank/
   event object. Account for shared bank storage, filtered copies and unpublished
   preparations together. Keep source generation and final destruction off the
   callback; prove lifetime and memory behavior before replacing borrowed APIs.
2. **Install a dedicated engine voice with bounded publication.** Define ingress,
   completion and retirement capacities, explicit backpressure and stable event
   IDs. Supply a real audio-device epoch, acknowledge rate/reset changes, and
   prewarm matching sources before playback. Existing `VoiceSound::process`
   invokes `set_sample_rate` on the callback; preparation must not move there.
   Exercise the actual Kira capture backend, final mixer limiting and device
   restart/missed-event paths before claiming live scheduling.
3. **Add moving-listener and voxel propagation.** Define retiming/crossfade
   behavior, frame/anchor rebasing and budgeted material/occlusion queries with
   explicit unavailable outcomes. Validate on Windows with the real device.
4. **Resume the coupled visual/GPU path.** Reconcile the independent centimetre
   foundation, add bounded pulse-frame exposure and a combined viewer capture.
   Profile/accelerate field growth separately while retaining the CPU oracle;
   improve physical trajectory fidelity without making audio follow render LOD.

The final closeout changes only the two handoffs. Executable source is exactly
the implementation commit linked above; generated audio, diagrams and logs stay
outside Git, with their exact source revision in the capture package.

## R04 checkpoint: historical B-model source and prepared playback

| Item | State |
|---|---|
| Branch | `feat/atmosphere-lightning` |
| Implementation | [63f5444](https://github.com/Officialy/Lithium-Voxel-Engine/commit/63f5444133abefe72727227b18b029a6c2fcfc0c) |
| Prior listening checkpoint | `9935dba699dd6c6ea3ff5054b23d5bdb8c172e4e` |
| Session | 13 December 2026 |
| User feedback | Significantly better; B preferred; A sounded like moving/wobbly wind |
| Current source/playback contract | [R04 checkpoint](atmosphere/thunder-prepared-r04.md) |

The B source is now an attributed Apache-2.0 Rust adaptation with fallible
cumulative allocation admission and stochastic-work limits. `PreparedThunderBank`
prepares and caches unique source keys; `PreparedThunderEvent` prepares fixed
listener delays, constant panning and optional distance-filtered copies, then
adds borrowed PCM into caller buffers without allocation or deallocation.
No source-generation work or resource retirement occurs in `render_add`.

All 198,150 native samples for the three original B inputs match the original
R03 PCM. The whole Rust B capture has zero alignment shift and at most one
PCM24-step decoded error. A seed variant and authored six-source cloud fixture
are also captured. All examples use fixed center pan; A's diffuse-body model
and recordings are absent. New variants await user listening feedback; no agent
could listen in this session. Native source precision remains 22.05 kHz/PCM16
equivalent despite 48 kHz/PCM24 delivery.

The six-source bank retains 3,451,168 bytes. Each unfiltered three-component
event adds 400 bytes, borrowing source PCM; the filtered cloud event adds
3,854,624 bytes. Default bank preparation has a conservative 80.125 MiB
payload/struct bound. One shared-host release run prepared the bank in 729.5 ms
and rendered an entire 8.3 s B capture in 1.70 ms; these are observations, not
controlled benchmarks or device-deadline claims.

### R04 verification (historical)

| Gate | Actual result |
|---|---|
| Atmosphere all-target tests | 95 passed, zero failures/ignored |
| Native B source comparison | 198,150 frames; zero PCM16-equivalent mismatches |
| End-to-end B waveform comparison | Zero frame shift; max error one PCM24 step; RMS error `8.156237302664683e-9` |
| Debug render allocator guard | Passed for borrowed and filtered sources; checks both allocation and deallocation |
| Complete `scripts/check.sh` | Passed: formatting, strict all-target Clippy, workspace tests and default-pack load |
| Workspace tests in that gate | 1,791 passed, zero failures, 87 ignored |
| Full `cargo build --release --locked --offline` | Passed |
| Release prepared-capture example | Passed; all three PCM24 captures have complete support, equal center channels and zero clipped codes |
| Independent source/resource/docs reviews | No remaining blockers; documentation storage-width clarification incorporated |
| Staged whitespace and local documentation links | Passed |

The 95 all-target tests are 69 library tests, 12 refinement tests, one debug
allocation/deallocation test, five transport tests, five legacy-example tests
and three new-example PCM tests. The workspace count includes the first 87,
not the eight example tests. The separately executed source-only checker has
eight tests already included in the library count, not eight additional tests.

No active `AudioEngine` adapter, automatic graph-to-source mapper, simulation/
device-clock bridge, moving listener, voxel acoustic query, asynchronous owner
retirement, GPU/Metal execution, Windows/RTX profile or hosted CI is demonstrated.
The cloud fixture's geometry and source times are authored. Retained-bank and
per-event limits are not a global concurrent/retired resource pool. The old
electrical/visual/reference APIs remain unchanged.

The independent foundation was observed at
`211d415e319ab2d0ca912a209ab8855b26598c78` during a read-only fetch. Its
[handoff at that source](https://github.com/Officialy/Lithium-Voxel-Engine/blob/211d415e319ab2d0ca912a209ab8855b26598c78/docs/1cm-next-steps.md)
owns that work's evidence. It has not been merged or validated here.

### R04 planned actions (superseded)

1. **Derive bounded sound components from the physical event.** Build a stable
   mapper from accepted channel geometry and current-pulse integrals to a small
   number of clap/roll regions. Specify energy/pressure weighting and timing;
   freeze source identity independently of visual tessellation. Avoid one long
   independent texture per fine channel segment. Validate zero/current scaling,
   deterministic ordering and unchanged sound across visual detail.
2. **Add the audio-clock and ownership adapter.** Prewarm a bounded source bank,
   schedule event-relative arrivals against the device sample counter, and use
   explicit active/queued/retired event limits. Define publication, completion,
   missed-budget behavior and off-callback reclamation before installing a
   dedicated host voice. The present borrowed event API does not implement an
   asynchronous ownership protocol.
3. **Extend propagation with separate acceptance gates.** Define moving-listener
   retiming/crossfade behavior, then exact-centimetre material/occlusion query
   adapters with explicit unavailable/budget outcomes. Keep source timbre and
   final mixer limiting separate; verify live output and scheduling on Windows.
4. **Resume visual/voxel integration.** Add bounded physical frame exposure,
   improve coarse trajectory fidelity separately, reconcile the independent
   foundation changes and validate the combined viewer before claiming live
   cloud/lightning integration.

This closeout changes only the two handoffs. Executable source is the exact
implementation commit linked above; generated audio, logs and reports are
outside Git. The complete source/model attribution is kept in the repository.

## R03 checkpoint: historical thunder listening reset

**R02 was rejected by the user: "it still sounds nothing like thunder".**
The earlier numerical checks must not be treated as perceptual acceptance.
Current work on 13 December 2026 remains on `feat/atmosphere-lightning`, starting
from `46fcebf0bbd02ae396a79ff47b7f20e424f8570a`. Runtime Rust source is unchanged
from `cbdb3814297f500c917e9b551ab68c9bece802c7`.

The [R03 audition checkpoint](atmosphere/thunder-audition-r03.md) and
[original harness sources](../scripts/atmosphere/thunder_audition/README.md)
preserve two different procedural approaches and real recorded references:

- A: compact coherent channel shocks over authored multi-kilometre paths,
  irregular return pulses and one event-level diffuse body; 14.5 s.
- B: an original arrangement of an externally licensed Rust procedural
  texture generator; 8.3 s. External revision and Apache-2.0 attribution are
  explicit. No new Cargo dependency or external implementation was imported.
- C: unchanged CC0 real thunder by Joseph SARDIN & Axeline T.; 17.1955 s.
  It is a recorded reference, not a claimed synthesis result.
- A2: a 15.6 s authored intracloud fixture using A's model, in the capture pack.

No recording is mixed into A/B/A2. The original channel experiment preflights
segment counts, preserves pressure measure when clipping fractional arrival
intervals and includes the full diffuse tail before fading. It still uses
authored geometry/strength/echoes, not solved electrical sources or calibrated
acoustics. B has no geometry-dependent propagation. NumPy/FFT allocation is
offline and is not a production memory or callback budget. The files are not
equal-loudness matched. Audio input is unavailable to this session; no listening
or realism assessment was performed by an agent.

### R03 verification (historical)

| Gate | Actual result |
|---|---|
| Standalone arrival-measure/admission tests | 9 passed, zero failures; also independently reviewed |
| Original channel captures | Four verified PCM24 files; finite peaks, no clipped codes, delayed onset, complete diffuse tail |
| Candidate assembly | External revision/license verified; source timelines fit; C bytes match original hash; recorded material absent from procedural candidates |
| Repository `scripts/check.sh` | Passed: formatting, strict all-target Clippy, 1,760 workspace tests / zero failures / 87 ignored, default-pack load |
| Python syntax / standalone Rust driver formatting / local documentation links / whitespace | Passed |
| Listening acceptance / real-time / GPU / target device | Not performed; no claim of realism or performance |

The full release build and 61 atmosphere all-target tests passed on the unchanged
R02 executable source in the previous checkpoint; they were not repeated here.
The current repository gate was rerun as required for scripts/docs changes.
Generated captures, reports, logs, Python bytecode and external implementation
files are excluded from Git. The original harness sources are tracked.

The separate foundation was observed at
`c765ee8af221fe4e677ac8dee562f16cdd1b356e` during a read-only fetch. Its
[handoff at that source](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c765ee8af221fe4e677ac8dee562f16cdd1b356e/docs/1cm-next-steps.md)
owns its evidence. It has not been merged or validated here.

### R03 planned actions (superseded)

1. **Obtain a useful listening comparison.** Ask whether A or B is an acceptable
   starting sound against C. If neither is recognizable enough, prototype a
   licensed recorded-source hybrid with deterministic variation. Keep any use
   of recordings explicit; do not report a reference recording as synthesis.
2. **Implement the accepted model in bounded Rust worker preparation.** Retain
   physical source identity independently of visual detail, explicit duration,
   event/count/byte limits, and cached source/propagation kernels. Add meaningful
   numerical parity checks and listening fixtures before changing the default.
3. **Connect propagation and the audio mixer.** Define event epochs,
   moving-listener delay/filter behavior, active and retired plan caps,
   allocation-free callbacks and explicit unavailable/budget outcomes for
   centimetre voxel occlusion. Verify runtime scheduling on the target device.
4. **Resume visual integration.** Add bounded physical frame-exposure
   integration, address coarse trajectory bias in a separate growth revision,
   reconcile the independent foundation work, and validate the combined viewer.

## R02 checkpoint: historical signal and visual revision

| Item | State |
|---|---|
| Branch | `feat/atmosphere-lightning` |
| Implementation commit | [cbdb381](https://github.com/Officialy/Lithium-Voxel-Engine/commit/cbdb3814297f500c917e9b551ab68c9bece802c7) |
| Previous CPU reference | [`2b14a48`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2b14a48cbb032f4b4bd7f7c6df6c23c02b706425) |
| Fork base | `hard-fork/1cm-foundation` at `c38ec36b8f32078ee82e1ad33dc029f223a90de4` |
| Session | 13 December 2026 |
| Implemented slice | Deterministic continuous channel refinement, revised thunder signal and PCM24 capture; sound subsequently rejected |
| Design and contracts | [R0.2 specification](atmosphere/specification-r0.2.md), [system](systems/atmosphere.md), [mathematics](systems/atmosphere-math.md) |

The crate remains an independent CPU reference. The application has no live
atmosphere renderer or audio adapter. This work preserves the original electrical
field/growth/pulse implementation and extends its presentation reference.

The separate foundation branch was observed at
`4052f749b444f2b678b0f78598599e56511326fc`, including Q12 surface reconstruction
and native 64-bit Vulkan arithmetic after the earlier interactive viewer.
Its [handoff at that revision](https://github.com/Officialy/Lithium-Voxel-Engine/blob/4052f749b444f2b678b0f78598599e56511326fc/docs/1cm-next-steps.md)
is authoritative for that work. Those changes have not been merged here and
are outside this branch's verification. Review and integrate the foundation
updates before connecting this atmosphere code to its viewer, then validate
the combined source. Do not overwrite the concurrent workstream.

## Delivered

- `RefinedChannel`: immutable physical graph input, ancestor-only Hermite
  backbone, seeded transverse dyadic detail and exact original endpoints.
- Stable point IDs and exact retained samples at finer detail on the same
  platform. Appending graph nodes preserves existing edge blocks at fixed
  detail, including their sampled geometry and timing.
- Separate canonical edge coordinate, physical macro distance, visual sampled
  arclength and integer birth time. Visual detail does not change pulse energy,
  physical source placement or acoustic patch identity.
- Explicit segment/depth/byte admission, checked sizing, fallible reservation
  and retained-capacity accounting. Defaults are depth 4, 262,144 segments and
  64 MiB; absolute limits are depth 10, 1,048,576 segments and 256 MiB.
- A smoother, DC-rejecting, softly band-pass thunder texture with redistributed
  low/mid/high energy and seed-varied bipolar onset. Source boundaries join silence
  with zero slope. Random access, coherent source splitting and causal timing
  remain intact without sample-time allocation or added plan memory.
- Standards-scaled signed PCM24 export, decoded-byte tests, macro/refined
  CSV/SVG comparisons and recorded capture diagnostics.

This refinement is presentation derived from the accepted field-driven graph.
It does not solve electrical growth between grid nodes, remove the large-scale
six-neighbour lattice bias or validate displaced geometry against solids. The
sampled polylines are position-continuous; their underlying finite curves match
endpoint derivatives with respect to physical macro distance at non-root
junctions. Arbitrary turns may overshoot/cross and finite rounding can collapse
visual segments. No cloud scattering, GPU field solve, Vulkan ray query, voxel
impact or production audio callback was added.

## Thunder feedback and measured revision

The previous listening capture was genuine 48 kHz stereo PCM16, with 22,817
distinct nonzero codes and no clipped values. Its very-low-frequency noise
body was a plausible contributor to the reported bitcrushed/artificial sound.
The primary correction changes the source spectrum and envelopes; exporting
24-bit PCM separately retains more of the quiet tail.

Both captures were measured over the same six-second window, using the stereo
channel mean, a Hann window and one-sided Parseval-weighted FFT energy:

| Measurement | Previous capture | Revised capture |
|---|---:|---:|
| Energy below 20 Hz | 77.8228% | 1.42781% |
| Encoding | PCM16 | PCM24 |
| Sample rate / channels / frames | 48 kHz / 2 / 288,000 | 48 kHz / 2 / 288,000 |
| Clipped PCM samples | 0 | 0 |
| First nonzero frame time | 1.8113333333333332 s | 1.8113333333333332 s |
| Last nonzero frame time | 4.749520833333333 s | 5.090729166666667 s |

The earlier active-window diagnostic was 78.699% below 20 Hz; it uses a
different analysis window and must not be mixed with the common-window table.
Longer nonzero tail retention is influenced by both source and encoding changes.
The two captures use separately reported peak-normalization gains, so they are
not calibrated loudness comparisons. These numerical checks do not establish
the cause of every playback impression or perceptual equivalence to recordings.
No audio-device listening assessment was performed in this environment.

## Reproduce and inspect

```sh
cargo test -p lithium-atmosphere --all-targets --locked
cargo run --release -p lithium-atmosphere --example lightning_reference --locked -- /tmp/lithium-lightning-reference 7
```

Arguments remain output directory, then integer seed. Keep output outside tracked
files. The example writes `channel.csv`, `macro_lightning.svg`,
`refined_channel.csv`, `lightning.svg`, `pulse.csv`, `thunder.wav` and
`report.json`. The standalone capture package additionally contains the previous
WAV, measured audio diagnostics, comparison plots, analysis scripts and test logs.
It does not duplicate repository source.

### Seed-7 evidence

| Measurement | Observed |
|---|---:|
| Physical lattice | 19 cubed, 40 m spacing |
| Electrical graph | 192 nodes, 191 edges, 54 branch points |
| Leader polarity | 93 positive, 98 negative, one neutral seed |
| Final field residual | 0.04981368507924344 V at all 192 exported nodes |
| Floating charge for neutral target | 9.825582188149884e-19 C |
| Refined presentation | Depth 5; 6,112 segments, 6,303 endpoint-inclusive point records |
| Retained refinement allocation | 464,592 bytes |
| Physical macro length | 7,640 m |
| Sampled visual length | 8,207.700636642168 m; not used for pulse/audio |
| Retained growth allocation | 415,963 bytes |
| Acoustic plan | 191 patches, 9,288 retained bytes |
| Pressure-proxy weight sum | 0.10671860045940376 |
| First direct acoustic arrival | 1.8112968334585111 s |
| Raw capture peak / listening gain | 0.00006857605 / 11957.526 |
| Float PCM buffer | 2,304,000 bytes, owned by the example |

The macro graph and pulse CSV are byte-identical to the first reference capture.
The refined visual length never replaces physical distance. The pressure proxy
retains fixed scales and is not pascals or calibrated acoustic efficiency.

The final shared-host capture recorded generation 9.561 s, refinement 79.218 ms
and offline audio 4.912 s. An earlier run of the same refinement measured
1.006 ms while other work differed. This scheduling-sensitive spread is not a
controlled benchmark or an engine/audio deadline claim. No RTX 3070 Ti or Windows
measurement was performed.

Deterministic output SHA-256 values for this source on this host:

```text
channel.csv         2b8142fd0d5cdaea61481bf3325502dad4b75561fa41de2b08b6110466b7a016
refined_channel.csv 02f86e3bfbc9f81c3c218ca24b5418acbed408b6ffaad02a04515a7dcacb62aa
pulse.csv           3e1bb10b52be9edafc2307d34cac0cfb58f111e30d7bd05e744f6f467e5b91cf
lightning.svg       86afe408f69377168573477df260c3eaa2b65b873b6b3c2507a380ae35e9f344
thunder.wav         7a2e9d0525191a1fbeb4acfcdcbe346afed3b748cb21c1be14a2700240d8d61d
```

Report wall times vary. Floating-point solvers/transcendentals are not promised
bit-identical across architectures; accepted physical graph data remains the
replay authority. CSVs are diagnostic exports, not a versioned network/save format.

## Verification

Linux x86-64, Rust 1.95.0; repository optimization profiles, three Cargo jobs,
debug information and incremental compilation disabled. Existing local ALSA/udev
development dependencies supplied Linux linking without repository changes.

| Gate | Result |
|---|---|
| `cargo test -p lithium-atmosphere --all-targets --locked` | Passed: 61 tests, zero failed/ignored |
| Complete `scripts/check.sh` | Passed: formatting, strict Clippy, workspace tests and default pack |
| Workspace tests inside that script | Passed: 1,760 tests, zero failed, 87 ignored |
| Standalone default-content-pack gate | Passed: one selected test, zero failures |
| Final strict workspace all-target Clippy | Passed with `-D warnings` after PCM24 review correction |
| Final workspace formatting | Passed |
| `cargo build --release --locked` | Passed |
| Final release example | Passed; corrected PCM24 encoder used |
| Capture validation | Passed: unchanged physical graph/pulse, finite ordered points, exact endpoints, valid PCM24, no clipping, delayed onset and completed tail |
| Independent implementation/integration review | No remaining blockers; PCM scaling and derivative documentation corrections incorporated |
| Staged whitespace / added local documentation links | Passed |

The 61 atmosphere tests are 39 library tests, 12 refinement tests, five transport
tests and five example tests. Workspace `cargo test` includes the first 56; its
count does not include the five example tests. The final all-target example and
Clippy checks cover the small PCM export correction made while the unchanged
library/workspace suite was running. The separate default-pack test is not
added to the workspace total.

GPU/Metal suites, hardware audio playback, target-device performance and hosted
CI were not run. No shader or active host adapter changed. Generated captures,
scripts, logs and build products remain outside tracked repository files.

The close-out commit changes only this handoff and the general centimetre
handoff. Executable source is the implementation commit linked above.

## R02 planned actions (current priority is listed above)

1. **Add a bounded frame-exposure reference.** Integrate each pulse over the
   real frame interval, use fixed physical macro-edge quadrature, then partition
   emission by canonical measure across visual detail. Test total emission at
   multiple frame rates and detail levels; visual midpoint sampling must not
   change the physical source integration. Keep cloud scattering separate until
   this oracle is established.
2. **Improve physical trajectory fidelity in a separate growth revision.**
   The 40 m, six-neighbour laboratory still has visible large-scale lattice bias.
   Evaluate richer field-guided/off-grid candidates against bounded electrical
   fixtures and acceptance criteria. Preserve accepted topology and explicit
   convergence/resource outcomes; do not treat cosmetic jitter as solved physics.
3. **Integrate the latest foundation and build a viewer adapter.** Reconcile
   the separate Q12/viewer work, define integer-centimetre anchor subtraction,
   pre-exposure, depth/volume ordering and history invalidation, then display the
   pulse-driven channels in the viewer. Validate combined source before claiming
   live voxel-engine integration.
4. **Prepare production thunder on workers and audition it.** Exercise near,
   distant, intracloud and multiple-return-pulse fixtures. Establish epoch mapping,
   bounded cached kernels/propagation, active/retired plan caps and allocation-free
   callbacks. Preserve causal timing, branch/source coherence and separate final
   limiting. Add moving-listener and exact-centimetre material/occlusion adapters
   with explicit unavailable/budget outcomes before claiming voxel acoustics.
5. **Port bounded field work to GPU against the CPU oracle.** Begin with fixed
   charge/boundaries and floating-conductor parity, explicit f32 tolerances and
   working-set admission. Record stale-field/batched-growth approximations.
   Vulkan ray queries serve later geometry visibility; they do not replace the
   Poisson solve. Shader work requires GPU comparisons and Metal checks.

Keep these as separate reviewable slices. Measure real Windows/RTX 3070 Ti and
audio callback deadlines only after the relevant integrated path exists.
