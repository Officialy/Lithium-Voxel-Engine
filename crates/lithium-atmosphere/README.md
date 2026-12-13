# lithium-atmosphere

Experimental CPU references for homogeneous atmosphere transport, field-driven
lightning channels, bounded visual refinement, engineering current pulses and distributed procedural
thunder. This crate is an independent L0/reference foundation. The active
engine renderer and audio backend do not invoke it.

## Run graph-driven thunder

```sh
cargo run --release -p lithium-atmosphere --example thunder_graph_reference -- /tmp/lithium-thunder-r05 7
```

The example grows an electrical channel, maps current-pulse heating to a bounded
set of spatial sound regions, prepares the selected B sources and renders them
through an integer device-frame timeline. Full-current, half-current and farther
listener captures share one export gain so their relative levels are preserved.
Its graph/source exports and report expose the physical inputs, approximation,
clock mapping, memory and verification results. See the
[R05 contract](../../docs/atmosphere/thunder-graph-r05.md).

## Run the prepared thunder capture

The user preferred R03 B's sound over the original channel experiment. The
bounded Rust source bank and fixed-listener renderer now preserve that B model:

```sh
cargo run --release -p lithium-atmosphere --example thunder_prepared_reference -- /tmp/lithium-thunder-r04 29
```

This writes `preserved_b.wav`, `seed_variant.wav`, `intracloud.wav` and a report
with provenance, memory, arrival times and capture gains. Synthesis/resampling
and optional distance filtering happen during preparation; `render_add` reads
cached PCM into caller buffers. It does not install a live engine audio adapter.
See the [R04 checkpoint](../../docs/atmosphere/thunder-prepared-r04.md).

## Run the electrical and visual laboratory

From the repository root, with the workspace Rust toolchain:

```sh
cargo run --release -p lithium-atmosphere --example lightning_reference -- /tmp/lithium-lightning-reference 7
```

Arguments are output directory and integer seed. The example writes
the electrical `channel.csv`, `macro_lightning.svg`, `refined_channel.csv`,
refined `lightning.svg`, `pulse.csv`, `thunder.wav` and `report.json`.
The refined projection adds detail while retaining the macro endpoints and
branches. The WAV is a six-second, 48 kHz stereo PCM24 procedural listening
capture with the older R02 source, which the user rejected as unrecognizable
thunder. Keep it as a numerical coupling reference; use the prepared example
above for the selected sound model. One capture-wide normalization gain is recorded
in the report. Neither the capture nor the pressure weights have calibrated SPL.
Keep generated outputs outside tracked repository files.

The fixture shares a generated channel and event timestamps across its
visual/data/audio exports. Thunder weights use macro-edge length and the square
root of the propagated squared-current integral, with fixed reference scales.
Current amplitude, pulse shape, attenuation and branch allocation therefore
affect raw pressure. There is no per-event source normalization; the report
records the pressure-weight sum and raw capture peak before the final listening
gain. This is an engineering proxy without calibrated acoustic efficiency, and
the current waveform is not resampled into PCM. Fine visual tessellation does
reuse the acoustic plan; arbitrary electrical graph subdivision does not
preserve this example's sound.

## Public modules

- `transport`: scene-linear RGB segment radiance/transmittance and ordered composition.
- `lightning::field`: bounded binary64 Poisson solve, fixed boundaries and one floating conductor.
- `lightning::graph`: persistent append-only channel tree and per-origin arclength.
- `lightning::growth`: sequential six-neighbour, polarity-aware stochastic growth with explicit stop states.
- `lightning::pulse`: normalized Heidler envelopes, MTLE-inspired propagation and physical-time integrals.
- `lightning::refinement`: immutable macro endpoints, ancestor-only Hermite curves, stable dyadic detail, separate physical/visual coordinates and count/byte caps.
- `lightning::thunder`: bounded acoustic patches, causal random-access kernels, distance filtering and stereo panning.
- `lightning::thunder::prepared`: immutable B-model source bank, bounded worker preparation, optional fixed-listener filtering and allocation-free caller-buffer playback.
- `lightning::thunder::mapping`: bounded spatial regions from physical channel geometry and current-pulse heating, explicit pressure conversion and stable palette selection.
- `lightning::thunder::playback`: checked integer simulation/device epoch mapping, bounded event admission, deterministic mixing and retained completion with control-side reclamation.

Inputs and limits are documented on public Rust items. Distances use local
metres; graph anchors retain integer centimetres. Node/source timestamps use
integer microseconds relative to their event epoch. The crate has no GPU,
audio-device, geometry-query, window or engine-clock ownership and forbids
unsafe code.

## Verify

```sh
cargo test -p lithium-atmosphere --all-targets
cargo clippy -p lithium-atmosphere --all-targets -- -D warnings
```

Run the repository's `scripts/check.sh` for the complete workspace gate.
Tests establish reference numerical contracts; they are not a real-time
performance or perceptual-realism certification.

## Scope and documentation

The field uses authored charge, scalar permittivity and a six-neighbour grid.
It does not conserve evolving storm charge or resolve plasma microphysics.
The refined geometry has no subcell field or solid-clearance validation. There
is no runtime channel renderer, cloud-light integration, Vulkan path, active
audio-device adapter, voxel impact validation or serialized/network event schema.
Those are later integration stages with explicit resource and correctness gates.

- [Implemented system and budgets](../../docs/systems/atmosphere.md)
- [Numerical contracts](../../docs/systems/atmosphere-math.md)
- [Frozen R0.2 design](../../docs/atmosphere/specification-r0.2.md)
- [Current handoff and next steps](../../docs/atmosphere-next-steps.md)

Licensed under the workspace's Apache-2.0 terms. Field, graph, pulse, refinement,
transport and older reference kernels are original. The selected B source is an
explicitly attributed Apache-2.0 adaptation of Thoralf-M/thunder-synth; its
[origin and changes](src/lightning/thunder/source/ORIGIN.md) and full upstream
license are retained. No implementation/assets from the unlicensed visual
references are included.
