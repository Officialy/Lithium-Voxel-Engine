# Atmosphere and lightning: reference models and engine integration

`lithium-atmosphere` is an independent experimental crate containing an
analytic medium-transport reference, an electrical field and branching model,
current-pulse integrals, deterministic visual refinement and distributed
procedural thunder. Its implementation
is the L0/reference foundation for the
[R0.2 atmosphere design](../atmosphere/specification-r0.2.md). The
[mathematics page](atmosphere-math.md) specifies the implemented numerical
contracts; the design document includes later work and is not an implementation
inventory.

The crate has no engine-crate, GPU, audio-device or window dependency. Its
consumers now live in `lithium-audio` (owned events, bounded publication, a
real Kira voice, moving listeners and centimetre acoustic queries) and
`lithium-render` (a separate exact-visibility lightning compute composite).
The application installs a voice only with `--thunder-demo`. It does not mutate
world geometry or install authoritative weather, a save/network event format or
cloud-volume lighting. The active world remains 16 cells per metre. The
[R06 integration contract](../atmosphere/thunder-integration-r06.md) separates
these implemented adapters from the remaining production integration gates.
The opt-in [R07 storm viewer](../atmosphere/storm-viewer-r07.md) now presents the
composite and drives the voice from one accepted camera/snapshot/sample-clock
owner, including a sequential device-free capture mode. It does not replace the
ordinary application renderer. The [R08 integration](../atmosphere/storm-integration-r08.md)
adds grounded and constrained intracloud Cubic26 fixtures, asynchronous acoustic
queries, bounded cloud/occluded surface light, accepted-event/schedule persistence
and separate GPU-field/ray-query acceptance prototypes.

The user rejected R02's thunder and preferred B in the
[R03 listening comparison](../atmosphere/thunder-audition-r03.md), describing A
as wobbly/wind-like. The [R04 prepared path](../atmosphere/thunder-prepared-r04.md)
now preserves B's source character in bounded Rust preparation and a
fixed-listener block renderer. New variants still need listening feedback.
Signal-integrity checks alone do not establish perceptual realism.

## Implemented components

| Component | Entry point | Contract |
|---|---|---|
| Homogeneous transport | `transport::{HomogeneousMedium, MediumSegment}` | Validated scene-linear RGB radiance and transmittance; ordered interval composition |
| Electrostatic field | `lightning::field::FieldGrid` | Bounded binary64 Poisson grid, prescribed outer/internal potentials and one floating conductor |
| Channel topology | `lightning::graph::ChannelGraph` | Append-only tree with stable event-local serials, local metre positions, integer-centimetre anchor and birth times |
| Sequential branching | `lightning::growth::SequentialGrowth` | One accepted frontier node per bounded converged field solve; explicit terminal reasons |
| Current pulses | `lightning::pulse::{HeidlerPulse, MtlePulse}` | Numerically peak-normalized envelopes and bounded interval integrals; per-pulse arclength propagation |
| Visual refinement | `lightning::refinement::RefinedChannel` | Bounded curves with exact macro endpoints, stable dyadic IDs, nested detail and separate physical/visual coordinates |
| Thunder reference | `lightning::thunder::ThunderPlan` | Immutable physical patches, causal straight-path delays, finite procedural kernels and ordinary stereo panning |
| Prepared thunder bank | `lightning::thunder::prepared::PreparedThunderBank` | Unique model/kind/seed source cache, bounded fallible synthesis and rational FIR resampling on a worker |
| Prepared thunder event | `lightning::thunder::prepared::PreparedThunderEvent` | Fixed-listener arrival/pan, optional owned distance-filtered copies and allocation-free borrowed block playback |
| Physical thunder mapping | `lightning::thunder::mapping::MappedThunder` | Bounded spatial regions from rerooted current shares and integrated physical-edge heating; independent of visual detail |
| Owned thunder event | `lightning::thunder::prepared::OwnedThunderEvent` | Transferable immutable bank/filtered PCM owner; preparation overlap accounted before publication |
| Moving thunder | `lightning::thunder::motion` | Worker-produced fixed-size targets, continuous gain/filter ramps, retained active source cursors and a finite tail |
| Shared laboratory | `lightning::laboratory::DipoleDischarge` | One field-grown physical graph and pulse description shared by audio and GPU captures |
| Thunder timeline | `lightning::thunder::playback::ThunderPlayback` | Exact supplied simulation/device epoch, canonical event-ID mixing, aggregate retained-event budget and explicit control-side reclamation |

Paths are under `crates/lithium-atmosphere/src/`. Public input errors are typed;
the crate forbids unsafe code. All metric coordinates are local to the event.
The graph anchor must be subtracted in integer space before a host converts
positions to a common floating frame. The centimetre acoustic and GPU adapters
perform that conversion explicitly; the independent graph owns no engine origin.

## Electrical growth and attachment

`FieldGrid` stores authored volume charge separately from node boundary
semantics. Free nodes participate in the Poisson solve. Fixed nodes hold a
prescribed potential. All floating nodes share one potential and total-charge
constraint. Charge values at fixed/floating nodes remain stored but dormant;
the model does not claim to conserve a storm's charge reservoirs.

`SequentialGrowth` owns the whole channel it installs into a field. It supports
a prescribed-potential leader or a floating bidirectional seed. A stable seeded
integer random stream selects from a polarity-aware frontier. The reference
defaults to six axis neighbours; an explicit Cubic26 mode adds length-normalized
diagonals. Both reject prospective loop/merger cells in their selected neighbourhood
and retain a declared cubic-grid orientation bias. This is a stochastic engineering reference, not a
streamer/plasma simulation or a real-time growth implementation.

Only explicitly supplied fixed-potential target cells are eligible for
attachment. Reaching one converts the owned channel to that target potential
and performs a bounded field solve. The `CandidateConstraint` interface validates driven candidate geometry before
selection. `lithium_render::cm_electrical` supplies exact voxel traversal,
registry-bound electrical roles and retained contact cell/face/position receipts.
Physical contact remains separate from the field sample. These inspections issue
no world mutation; a production host must validate persistent authority before
issuing an impact command.

Stopping reasons distinguish node budget, zero driving weights, excluded domain
boundaries, insufficient solver convergence and accepted attachment. Adding a
node changes the conductor after the preceding solve; compare
`last_solve_node_count()` with the graph length. `solve_current_field()` explicitly
solves the final graph for diagnostics. A geometric contact receipt may exist after an exhausted solve, but `Attached`
now requires convergence of the full final graph. `GroundedDischarge` exposes its
attachment-root pulse only after that gate passes.

Node serials survive appends, and `distances_from()` derives arclength from a
chosen pulse origin without rewriting topology. A return pulse can therefore
start at an attachment rather than at the initiating seed. Floating-point field
solves and transcendental functions are not promised bit-identical across
architectures. Persist an accepted graph for authoritative replay; the current
CSV remains diagnostic. AcceptedEvent provides a separately validated versioned
graph/pulse record; StormSchedule provides bounded integer-time continuation.
These formats are not the ordinary engine world-save/network protocol.

## Continuous presentation geometry

`RefinedChannel` derives a worker-built polyline for every accepted macro edge.
An ancestor-only Hermite backbone rounds corners, and seeded transverse detail
adds smaller scales. Original nodes and junctions retain their exact positions,
identities and birth times. The input electrical tree is immutable. At a fixed
detail level, appending descendants or side branches leaves all existing edge
blocks exactly unchanged. Finer dyadic levels retain the old point identities,
positions and physical coordinates on the same platform; they insert points
between them rather than moving the old samples.

Each sample exposes canonical edge coordinate, seed-rooted physical macro
arclength, edge-local sampled visual arclength and integer birth time. Pulse
propagation and physical source measure use the macro coordinate. A pulse from
another origin needs its own rerooted macro-distance mapping. The visual length
changes with detail and must not drive current propagation, energy or sound.
The legacy electrical example keeps one acoustic patch per physical edge at
every visual level. The newer graph-driven prepared example groups physical
edge contributions into bounded spatial source regions.

The underlying finite curves share endpoint derivatives with respect to physical
macro distance at non-root junctions;
their exported line segments are position-continuous. The fixed-depth detail
envelope bounds displacement from the Hermite backbone, not excursion from the
macro chord. Arbitrary turns can overshoot or cross. This is presentation
derived from field-driven topology, with no subcell field solve, new electrical
branches, collision guarantee or voxel attachment validation. The accepted
coarse lattice remains visible in the large-scale topology.

## Pulse and sound relationship

`HeidlerPulse` validates its shape, caches a numerical peak normalization and
integrates current or squared current across intervals. `MtlePulse` adds delay,
attenuation and an explicit branch allocation. The integrals are worker/reference
operations; they are not intended for an audio callback. Channel resistance,
optical conversion and calibrated acoustic efficiency are not supplied.

`ThunderPlan` consumes physical acoustic patches independently of render
tessellation. Each patch supplies its position, emission time, pressure weight
and stable procedural seed. Sampling evaluates a causal finite kernel at a
retarded time using the listener's reception position. It applies regularized
distance spreading and three independently attenuated source components.
The source uses a smooth, DC-rejecting random lattice with audible low/mid/high
body components and a seed-varied bipolar onset. It is continuously evaluable
without streaming state or a per-sample allocation. Its smooth spectral rolloff
is not an ideal anti-alias filter, and short configured attacks require a host
sampling policy before production use.
The scalar sampling API supports a new listener position at each query;
the buffer-rendering helpers hold a listener pose fixed for that buffer.

The plan provides ordinary equal-power stereo panning, not an HRTF. It contains
no voxel queries, echoes, diffraction, local reverb, callback queue, voice pool
or global event scheduler. Its pure random-access kernels permit seeking
without a streaming random-number state or long buffers of silence. A host
still has to provide clock mapping, motion smoothing, event admission, lifecycle,
plan reclamation and final limiting. Count/byte limits are per plan; callers
must account for overlapping and retired plans together.

## Prepared thunder source and playback

The preferred B source is an attributed Apache-2.0 adaptation of the pinned
Thoralf-M/thunder-synth model. Native 22,050 Hz, soft-knee limiting and
PCM16-equivalent float samples preserve the selected sound. No recording is
used. Source generation retains its tuned clap/roll construction while adding
fallible capacity admission and a shared iteration cap for random-event loops.
Its [origin and modification notice](../../crates/lithium-atmosphere/src/lightning/thunder/source/ORIGIN.md)
separates upstream provenance from Lithium verification.

`PreparedThunderBank` prepares unique source keys sequentially, resampling to
22.05/44.1/48/96 kHz with a centered Kaiser FIR and integer rational phase
addressing. It validates the complete minimum retained requirement before
synthesis and rechecks actual capacities. Source keys remain independent of
visual detail; callers retain model revision and rate with kind/seed identity.

`TextureEmission` supplies a source key, physical local position, event-relative
microsecond time and fixed gain. `PreparedThunderEvent` validates all sources,
listener/propagation settings and complete memory requirements before allocating.
It stores travel delay as a frame offset. Unfiltered PCM is borrowed from the
bank; only distance-filtered copies allocate new waveform storage. Arrival
rounds upward by less than one computed output-frame interval. Panning remains
constant for that fixed listener snapshot.

`render_add` adds intersecting cached source samples in stable input order.
It has no synthesis, allocation, deallocation, locks, normalization, pan
modulation or resource retirement. Output overflow is rejected before writes;
arbitrary block partitions produce identical samples. Caller-owned buffers,
mix headroom and final limiting stay with the host. The debug allocator guard
checks both allocation and deallocation, including borrowed/filtered sources,
onsets, endings and invalid timestamp rejection.

Run the prepared listening example:

```sh
cargo run --release -p lithium-atmosphere --example thunder_prepared_reference -- /tmp/lithium-thunder-r04 29
```

It writes B preserved through the Rust pipeline, a seed variant, and an authored
cloud-source fixture, with exact physical and trimmed timing, per-source cost,
memory and one constant capture gain. This R04 example retains its borrowed
fixed-listener path. The R06 owned event, dedicated engine voice, moving state
and centimetre material adapter are additive consumers; reflections remain
unimplemented. Owners must remain alive for borrowed rendering and all PCM
destruction stays outside playback. See [R04](../atmosphere/thunder-prepared-r04.md)
for the exact source revision, waveform comparison and reproduction details.

## Physical source mapping and bounded scheduling

`MappedThunder::prepare` takes the accepted physical graph and a bounded set of
current pulses. Each pulse starts after every supplied node exists and specifies
its own origin, integration window, current share, propagation speed and
attenuation length. Rerooting follows physical graph arclength. Incoming current
is divided equally between outward edges at each junction; that rule is an
explicit engineering allocation, not an electrical circuit solve.

The squared-current integral is evaluated once per pulse. Analytic attenuation
along each edge gives a heating proxy and weighted centroid. Fixed local spatial
cells group those contributions, producing a small deterministic set of cached
clap/roll source keys. Visual refinement is never consulted. The mapper conserves
summed edge heating across groups up to floating-point roundoff and applies a
fixed square-root conversion to unnormalized pressure gain. Excess gain, count,
work, time or memory rejects the whole result; it does not normalize the event
or discard selected branches to fit a budget.

A macro edge belongs wholly to its centroid's cell. This spatial quadrature
approximation is limited by an explicit maximum edge length and reports each
region's endpoint bounds. It does not promise unchanged audio when the physical
graph is resampled. The proxy supplies no channel resistance or calibrated
acoustic efficiency. Graph anchors remain integer-centimetre metadata for a host
to place both source and listener in a common local frame.

`DeviceClockEpoch` maps caller-supplied integer simulation microseconds to sample
frames without a floating conversion of the absolute timestamps.
`ThunderPlayback` preallocates slots and admits owned prepared events on the
control side. Slot ordering by stable event ID preserves accumulation order
regardless of insertion order. A late event is rejected while its owner remains
with the caller. Rendering requires contiguous frames and a bounded block size;
bad ranges leave output and state unchanged.

The timeline marks events pending, active or completed. Completed owners retain
their slots and byte charge until `take_completed` transfers them out on the
control side. Rendering neither releases filtered PCM nor shifts owners. This
is a single-owner reference for scheduling and lifecycle, not an asynchronous
device publication protocol. Source banks, worker-prepared events not yet
admitted, output buffers and other timelines remain separate host budgets.

Run the complete generated-graph reference:

```sh
cargo run --release -p lithium-atmosphere --example thunder_graph_reference -- /tmp/lithium-thunder-r05 7
```

It grows a field-driven branched graph and renders full-current, half-current
and farther-listener captures through the mapper, prepared source bank and
timeline. One shared export gain preserves the intended level comparisons.
The example checks zero-current silence, unchanged mapping across visual depths,
current scaling, callback partition identity and explicit owner reclamation.
Its report and graph/source exports retain geometry, physical/device timing,
capacity accounting and observed wall times. See the
[R05 contract](../atmosphere/thunder-graph-r05.md).

## Engine voice, movement and centimetre presentation

The [R06 contract](../atmosphere/thunder-integration-r06.md) specifies the
complete ownership, rate-reset and frame-exposure rules. `ThunderControl`
reserves unpublished work, `ThunderVoice` consumes bounded SPSC commands and
returns completed owners, and control polling releases their byte charge.
Unfiltered PCM is shared once. The Events group and master limiter remain active;
`PreparedStereo` prevents a second panner, low-pass or reverb pass.

Listener targets ramp continuously while each started source retains its cursor.
Pending travel may change, but this tier does not model Doppler. Complete exact
centimetre material paths supply authored thickness-dependent attenuation and
filter targets; unknown materials, missing regions and work exhaustion remain
explicit unavailable outcomes. Neither snapshots nor traversal enter callbacks.

The independent GPU pass composites refined channel cores and glow against
actual Q12 voxel hit depth. It preserves unresolved base pixels and status, copies
zero-energy frames exactly and sleeps when unchanged. Its surface flash is an
unshadowed authored approximation in the R07 mode. R08 adds a separate bounded
cloud/occluded-light mode and separately checked field/ray-query prototypes.
The original R06 path's clouds, RTX queries and field solving are
not part of this first compute consumer.

Pipeline defaults are 16 events, 32 commands, 64 MiB and 2,048 scratch frames.
Motion has 64 fixed component states. Acoustic workers admit at most64 paths,
1,048,576 total probes and65,536 probes per path. GPU preparation defaults to256
physical edges,2,048 segments,eight pulses and4MiB; exact byte/work contracts
and current measurements are recorded in R06 and the session handoff.

## Electrical and visual laboratory example

For the synchronized windowed laboratory, use:

```sh
cargo run --release -p lithium-render --example cm_storm_viewer
```

Its [R07 contract](../atmosphere/storm-viewer-r07.md) lists controls, the explicit
silent mode, capture/checker commands, sample-clock/exposure approximation and
current ownership boundaries.

From the repository root:

```sh
cargo run --release -p lithium-atmosphere --example lightning_reference -- /tmp/lithium-lightning-reference 7
```

The arguments are output directory and integer seed. Omitting both uses a
temporary-directory destination and seed 7. The fixture uses an authored
two-lobe charge distribution, a floating seed and no attachment targets. It
checks final-field convergence and exports:

| File | Contents |
|---|---|
| `channel.csv` | Canonical node/parent positions, birth times, polarity, seed-rooted arclength and branch-share proxy |
| `macro_lightning.svg` | Static projection of the accepted electrical graph; debug colour distinguishes polarity |
| `refined_channel.csv` | Stable point/edge IDs, positions, canonical coordinates, separate physical/visual arclength and birth times |
| `lightning.svg` | Projection of the refined presentation geometry with the same electrical branches |
| `pulse.csv` | Samples of the configured current envelope |
| `thunder.wav` | Six-second PCM24 capture of the older R02 source, rejected by the user; retained as a numerical coupling reference |
| `report.json` | Seed, stopping reason, topology, final solver residual/charge, visual detail/counts, separate lengths, allocation accounting, source count, pressure-weight sum, raw capture peak, listening gain and measured offline wall times |

The example shares the generated topology and event timing across its exports.
It integrates the propagated squared current over a fixed physical-time window
at each macro-edge midpoint, including the declared branch share and arclength
attenuation. Edge length and the square root of that integral determine a
pressure proxy using fixed reference scales. Changing current amplitude or
pulse shape therefore changes raw sound amplitude. The weights are not
normalized per event, and the current waveform is not resampled into PCM.
This is an explicit engineering coupling, not a validated conversion of
electrical energy into acoustic pressure.

There is one acoustic patch per macro edge. Fine visual tessellation reuses
the same plan; changing the electrical graph subdivision is not guaranteed to
preserve sound. The default laboratory refines each edge into 32 segments. Its
SVG shows the curve geometry without cloud rendering or pulse-exposure shading.

The WAV uses one capture-wide listening normalization gain, recorded in the
report. Its uncompressed 24-bit encoding retains quiet source tails with a
maximum half-step rounding error within the representable signed PCM range;
positive full scale saturates at the largest positive code. It preserves relative
contributions within that capture but does not
provide calibrated sound pressure or comparable absolute loudness across
independently normalized captures. The library sampling functions themselves
do not normalize or limit output. Generated captures and reports belong outside
tracked repository files.

## Budgets and execution

The ordinary application does not create a thunder event. The opt-in audio
demonstration prepares once on the Background pool and publishes bounded camera
updates only when due and changed. Field growth, source preparation and GPU
exposure integration are worker work; their wall time is not a gameplay frame
claim. The centimetre GPU pass remains a separate explicit consumer.

| Resource | Implemented bound or accounting |
|---|---|
| Field | Caller cell cap and absolute 128-cubed node limit; caller maximum sweeps and residual tolerance |
| Field storage | Three binary64 arrays, boundary array and cached floating indices; `allocated_bytes()` counts retained capacities |
| Graph | Caller capacity, capped at 65,536 nodes; fixed-capacity append storage |
| Growth | Bounded field, graph, cell maps and frontier scratch; `allocated_bytes()` reports owned retained storage |
| Pulse integration | At most 4,096 panels of sixteen quadrature evaluations per integral |
| Visual refinement | Caller segment/byte caps; absolute depth 10, 1,048,576 segments and 256 MiB; requested counts checked before allocation, retained capacities checked after fallible reservation |
| Refinement defaults | Depth 4, 262,144 segments and 64 MiB; flat edge/point buffers, no retained graph copy; example uses depth 5 |
| Thunder plan | Caller patch/byte caps; hard limits of 4,096 patches and 16 MiB per plan, including supplied vector capacity |
| Thunder defaults | 512 patches and 1 MiB plan cap; finite source duration and maximum source distance |
| B native source preparation | Cumulative vector-capacity default 64 MiB/hard 256 MiB; random-event iteration default 8,192/hard 65,536; explicit error on exhaustion |
| Prepared bank | Default 16 sources/16 MiB; hard 64/128 MiB; complete admission before synthesis, actual retained capacities checked; resampler allowance 128 KiB |
| Prepared event | Default 16 descriptors/16 MiB; hard 64/128 MiB excluding shared bank; only filtered copies own PCM, travel silence is an offset |
| Prepared playback | Work is bounded by admitted descriptors plus overlapping source frames; no sample-time allocation or synthesis; host owns concurrency and final limiting |
| Physical mapping | Defaults 8,192 nodes/four pulses/16 regions/32,768 edge visits/2 MiB cumulative vector payload plus owner; hard 65,536 nodes/eight pulses/64 regions/16 MiB |
| Mapping geometry | Default 500 m cells/250 m maximum edges; explicit maximum edge no longer than cell width; local coordinates within ±1e9 m and rerooted paths at most 1e7 m |
| Timeline retention | Default 16 events/64 MiB including pending, active and completed retained owners; hard 128/512 MiB; bank storage and unpublished owners excluded |
| Timeline callback | Default maximum 2,048 frames/hard 65,536; contiguous cursor, bounded event/descriptor loops, no allocation/deallocation/ownership transfer |
| PCM output | Caller-owned buffer, separately budgeted; legacy laboratory captures six seconds, R04 captures at most twenty seconds, R05 full timeline captures at most thirty seconds before silence trimming |

Field and geometry metric data use binary64 CPU storage, while prepared PCM is
binary32. These allocations are separate from the R0.2 design's GPU accounting.
Each growth step can perform many field sweeps, and
legacy thunder sampling visits every retained patch. The six-source prepared
example retains 3,451,168 bank bytes; an unfiltered three-component event adds
400 bytes, and the filtered cloud fixture adds 3,854,624 bytes. Its configured
preparation bound is 80.125 MiB, conservatively counting cumulative source
allocation rather than measuring peak memory. One shared-host release capture
prepared the bank in 729.5 ms and rendered 8.3 s of cached B audio in 1.70 ms;
these observations are not target-device benchmarks. No per-frame GPU cost, real-time
audio deadline or target RTX performance has been established by these APIs.
The example reports actual host wall times for its own fixture only.

## Validation and next integration gates

Run the whole crate or individual model groups:

```sh
cargo test -p lithium-atmosphere --all-targets
cargo test -p lithium-atmosphere lightning::field
cargo test -p lithium-atmosphere lightning::graph
cargo test -p lithium-atmosphere lightning::growth
cargo test -p lithium-atmosphere lightning::pulse
cargo test -p lithium-atmosphere --test refinement
cargo test -p lithium-atmosphere lightning::thunder
cargo test -p lithium-atmosphere --test thunder_no_alloc
cargo test -p lithium-atmosphere --test transport
cargo test -p lithium-atmosphere --example lightning_reference
```

The tests exercise analytic fields, floating-conductor superposition, stopping
semantics, graph rerooting, pulse normalization/interval partitioning, acoustic
causality/seeking/coherent subdivision, source continuity/spectral balance,
dyadic detail/append stability, refinement resource admission, homogeneous
transport and the example's physical-source invariance and raw pressure response
to doubled peak current. Binary PCM tests decode actual header/sample bytes.
The prepared path adds cumulative work/capacity failure tests, a SciPy-derived
FIR reference fixture, causal fixed-pan/block-partition tests and an allocation/
deallocation guard. Same-host native comparison preserves all baseline source
samples; the full B capture differs from R03 by at most one PCM24 step. These
tests preserve the selected source; new listening fixtures remain subject to
user feedback. See
[the session handoff](../atmosphere-next-steps.md) for executed verification and
remaining work. Repository-wide acceptance also requires `scripts/check.sh`.

The inspection paths below now provide bounded GPU field computation,
cloud-volume flash transport, synchronized presentation and persisted event
scheduling. Production work still needs GPU-assisted leader growth, large-world
admission, independently lit weather clouds and a weather-state owner. Preserve
the reference models as oracles and record each approximation and refusal path
when extending those implementations.

## R08 execution and replay boundaries

The full [R08 contract](../atmosphere/storm-integration-r08.md) specifies the current
viewer paths. The atmosphere crate remains engine/device-independent. Host voxel
constraints, GPU field compute and flash transport live in lithium-render; exact
material acoustics remain in lithium-audio. A sleeping dispatcher feeds a bounded
Background lane so ordinary accepted-view polling performs no traversal or wait.
Explicit offline capture alone drains worker results before advancing PCM.

The viewer serializes and decodes its accepted graph/pulses before building both
consumers. Capture schedules two repeat-template intents, saves/reloads scheduler
continuation before the second, and checks distinct persisted serials and a common
fresh device-frame origin. Source generation, geometry validation and graph growth
stay outside rendering and audio callbacks. B source synthesis is unchanged.

Cloud flash uses authored single scattering and trilinearly sampled retained
irradiance, with bounded canonical emitter bins and exact Q12 shadow queries.
The GPU field prototype reads back for an independent binary64 residual/charge
check; CPU growth remains authoritative. A separate procedural-AABB ray-query
fixture exercises Vulkan acceleration structures without replacing the storm
transport backend. Native presentation/audio and RTX timing require target runs.

## Application storm preview

Use `cargo run --release --locked -p lithium-app -- --no-title --storm-preview 7`.
The default mixed sequence starts with a vertical dipole and then a horizontal
dipole. A third eligible slot attempts a grounded return stroke. To inspect
one family immediately, append `--storm-kind intracloud`, `--storm-kind intercloud`
or `--storm-kind ground`. A grounded request without a valid surface is skipped.
Look above the horizon for the dipoles. Use `--offscreen --audio-render storm.wav
--audio-seconds 33` for an offline mix. The original `--thunder-demo` remains a
single isolated discharge.

The first two slots bypass the weather gate. Later slots require wind storm
multiplier ≥1.5 both before and after worker growth. The schedule uses the
audio device cursor. A 60 Hz image capture advances 800 stereo frames at
48 kHz per frame. A live device is required for interactive presentation.
One active event prevents overlapping bursts. While idle, at most one fresh
field solve can be outstanding. Capture joins the task for reproducibility.
World saves and network replication do not store this local presentation.

Each graph supplies two current pulses and one refined line set. A vertical
or horizontal dipole uses a 26-neighbour field. The grounded model first
solves against a local conducting plane. The host translates its terminal
point to a raycast solid top face, trying five ranges, rejecting intersections
of the refined lines with the loaded world. Terrain does not enter the field
equations. The ordinary clipmap's unloaded-as-air fallback and coarse LOD
remain limitations. Use the separate centimetre viewer for immutable snapshot
constraints during physical growth.

### Work and storage limits

- Two precomputed templates, at most 192 nodes and 764 refined pieces each.
  One prepared bank, 16 MiB voice limit, 1 MiB mapping budget per template,
  at most 30 direct regions and two reflected sources. Event admission owns
  its emission list until voice retirement.
- Each listener batch runs at most 20 Hz on the frame tier of the engine pool. The
  presentation thread waits for borrowed-world queries to finish. Six
  enclosure probes and at most 32 layer queries plus eight diffraction legs
  per direct path. At most two reflection visibility checks. Echo construction
  is a separate six-direction search at admission. No geometry access or
  allocation in the audio callback.
- GPU sky uniform 14,016 bytes, 704 uploaded without projected channels.
  Up to 64 groups of 12 segments. The light pass can add one shadow ray
  per eligible pixel during the burst. No new texture or dispatch. Ground
  checks are bounded by five placements times the refined segment count.
  Physical GPU and app-thread timings still require target measurements.
