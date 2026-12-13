# Atmosphere and lightning: CPU reference

`lithium-atmosphere` is an independent experimental crate containing an
analytic medium-transport reference, an electrical field and branching model,
current-pulse integrals, and distributed procedural thunder. Its implementation
is the L0/reference foundation for the
[R0.2 atmosphere design](../atmosphere/specification-r0.2.md). The
[mathematics page](atmosphere-math.md) specifies the implemented numerical
contracts; the design document includes later work and is not an implementation
inventory.

The crate has no engine-crate, GPU, audio-device or window dependency. The
application does not call it. It changes neither the existing cloud renderer
nor `lithium-audio`, and it does not mutate world geometry, schedule authoritative
weather or add a save/network format. Live cloud lighting, fine channel rendering,
Vulkan compute/ray queries, voxel attachment validation, material acoustics and
production audio scheduling remain integration work.

## Implemented components

| Component | Entry point | Contract |
|---|---|---|
| Homogeneous transport | `transport::{HomogeneousMedium, MediumSegment}` | Validated scene-linear RGB radiance and transmittance; ordered interval composition |
| Electrostatic field | `lightning::field::FieldGrid` | Bounded binary64 Poisson grid, prescribed outer/internal potentials and one floating conductor |
| Channel topology | `lightning::graph::ChannelGraph` | Append-only tree with stable event-local serials, local metre positions, integer-centimetre anchor and birth times |
| Sequential branching | `lightning::growth::SequentialGrowth` | One accepted frontier node per bounded converged field solve; explicit terminal reasons |
| Current pulses | `lightning::pulse::{HeidlerPulse, MtlePulse}` | Numerically peak-normalized envelopes and bounded interval integrals; per-pulse arclength propagation |
| Thunder reference | `lightning::thunder::ThunderPlan` | Immutable physical patches, causal straight-path delays, finite procedural kernels and ordinary stereo panning |

Paths are under `crates/lithium-atmosphere/src/`. Public input errors are typed;
the crate forbids unsafe code. All metric coordinates are local to the event.
The graph anchor is metadata for an eventual host adapter: subtract integer
anchors before converting to a common floating frame. This reference does not
perform engine-origin rebasing itself.

## Electrical growth and attachment

`FieldGrid` stores authored volume charge separately from node boundary
semantics. Free nodes participate in the Poisson solve. Fixed nodes hold a
prescribed potential. All floating nodes share one potential and total-charge
constraint. Charge values at fixed/floating nodes remain stored but dormant;
the model does not claim to conserve a storm's charge reservoirs.

`SequentialGrowth` owns the whole channel it installs into a field. It supports
a prescribed-potential leader or a floating bidirectional seed. A stable seeded
integer random stream selects from a polarity-aware frontier. The reference
uses six axis neighbours, rejects prospective loop/merger cells and exposes
its grid orientation bias. This is a stochastic engineering reference, not a
streamer/plasma simulation or a real-time growth implementation.

Only explicitly supplied fixed-potential target cells are eligible for
attachment. Reaching one converts the owned channel to that target potential
and performs a bounded field solve. A laboratory attachment is not an
authoritative voxel impact. A later engine adapter must validate exact geometry,
availability, revision and material before issuing any world command.

Stopping reasons distinguish node budget, zero driving weights, excluded domain
boundaries, insufficient solver convergence and accepted attachment. Adding a
node changes the conductor after the preceding solve; compare
`last_solve_node_count()` with the graph length. `solve_current_field()` explicitly
solves the final graph for diagnostics. An attachment can be accepted while its
subsequent field solve remains unconverged; inspect both results.

Node serials survive appends, and `distances_from()` derives arclength from a
chosen pulse origin without rewriting topology. A return pulse can therefore
start at an attachment rather than at the initiating seed. Floating-point field
solves and transcendental functions are not promised bit-identical across
architectures. Persist an accepted graph for authoritative replay; the current
CSV is a diagnostic export, not a versioned persistence or network schema.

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
The scalar sampling API supports a new listener position at each query;
the buffer-rendering helpers hold a listener pose fixed for that buffer.

The plan provides ordinary equal-power stereo panning, not an HRTF. It contains
no voxel queries, echoes, diffraction, local reverb, callback queue, voice pool
or global event scheduler. Its pure random-access kernels permit seeking
without a streaming random-number state or long buffers of silence. A host
still has to provide clock mapping, motion smoothing, event admission, lifecycle,
plan reclamation and final limiting. Count/byte limits are per plan; callers
must account for overlapping and retired plans together.

## Laboratory example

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
| `lightning.svg` | Static projection of the actual macro graph; debug colour distinguishes polarity |
| `pulse.csv` | Samples of the configured current envelope |
| `thunder.wav` | Six-second, 48 kHz stereo PCM listening capture |
| `report.json` | Seed, stopping reason, topology, final solver residual/charge, allocation accounting, source count, pressure-weight sum, raw capture peak, listening gain and measured offline wall times |

The example shares the generated topology and event timing across its exports.
It integrates the propagated squared current over a fixed physical-time window
at each macro-edge midpoint, including the declared branch share and arclength
attenuation. Edge length and the square root of that integral determine a
pressure proxy using fixed reference scales. Changing current amplitude or
pulse shape therefore changes raw sound amplitude. The weights are not
normalized per event, and the current waveform is not resampled into PCM.
This is an explicit engineering coupling, not a validated conversion of
electrical energy into acoustic pressure.

There is one acoustic patch per macro edge. Fine visual tessellation must reuse
the same plan; changing the electrical graph subdivision is not guaranteed to
preserve sound. The SVG is a macro-topology projection, not cloud rendering or
fine channel tessellation.

The WAV uses one capture-wide listening normalization gain, recorded in the
report. It preserves relative contributions within that capture but does not
provide calibrated sound pressure or comparable absolute loudness across
independently normalized captures. The library sampling functions themselves
do not normalize or limit output. Generated captures and reports belong outside
tracked repository files.

## Budgets and execution

There is no added application-frame CPU/GPU work or runtime allocation while
the crate has no host adapter. Reference calls are explicit offline/worker work;
their wall time is not a gameplay frame-time claim.

| Resource | Implemented bound or accounting |
|---|---|
| Field | Caller cell cap and absolute 128-cubed node limit; caller maximum sweeps and residual tolerance |
| Field storage | Three binary64 arrays, boundary array and cached floating indices; `allocated_bytes()` counts retained capacities |
| Graph | Caller capacity, capped at 65,536 nodes; fixed-capacity append storage |
| Growth | Bounded field, graph, cell maps and frontier scratch; `allocated_bytes()` reports owned retained storage |
| Pulse integration | At most 4,096 panels of sixteen quadrature evaluations per integral |
| Thunder plan | Caller patch/byte caps; hard limits of 4,096 patches and 16 MiB per plan, including supplied vector capacity |
| Thunder defaults | 512 patches and 1 MiB plan cap; finite source duration and maximum source distance |
| PCM output | Caller-owned buffer, separately budgeted; example allocates six seconds of stereo float samples before WAV encoding |

These binary64 CPU buffers must not be confused with the R0.2 design's f32 GPU
allocation arithmetic. Each growth step can perform many field sweeps, and
thunder sampling visits every retained patch. No per-frame GPU cost, real-time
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
cargo test -p lithium-atmosphere lightning::thunder
cargo test -p lithium-atmosphere --test transport
cargo test -p lithium-atmosphere --example lightning_reference
```

The tests exercise analytic fields, floating-conductor superposition, stopping
semantics, graph rerooting, pulse normalization/interval partitioning, acoustic
causality/seeking/coherent subdivision, homogeneous transport and the example's
raw pressure response to doubled peak current. See
[the session handoff](../atmosphere-next-steps.md) for executed verification and
remaining work. Repository-wide acceptance also requires `scripts/check.sh`.

Future work must separately establish fine-channel rendering, a bounded GPU
field/growth implementation, volume-light integration, centimetre visibility
adapters and production thunder scheduling. Preserve the reference models as
oracles and record approximation/fallback behaviour when adding those paths.
