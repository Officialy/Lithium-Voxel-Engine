# lithium-atmosphere

Experimental CPU references for homogeneous atmosphere transport, field-driven
lightning channels, bounded visual refinement, engineering current pulses and distributed procedural
thunder. This crate is an independent L0/reference foundation. The active
engine renderer and audio backend do not invoke it.

## Run the laboratory

From the repository root, with the workspace Rust toolchain:

```sh
cargo run --release -p lithium-atmosphere --example lightning_reference -- /tmp/lithium-lightning-reference 7
```

Arguments are output directory and integer seed. The example writes
the electrical `channel.csv`, `macro_lightning.svg`, `refined_channel.csv`,
refined `lightning.svg`, `pulse.csv`, `thunder.wav` and `report.json`.
The refined projection adds detail while retaining the macro endpoints and
branches. The WAV is a six-second, 48 kHz stereo PCM24 procedural listening
capture with a smooth broadband source. One capture-wide normalization gain is recorded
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
is no runtime channel renderer, cloud-light integration, Vulkan path, live
audio scheduler, voxel impact validation or serialized/network event schema.
Those are later integration stages with explicit resource and correctness gates.

- [Implemented system and budgets](../../docs/systems/atmosphere.md)
- [Numerical contracts](../../docs/systems/atmosphere-math.md)
- [Frozen R0.2 design](../../docs/atmosphere/specification-r0.2.md)
- [Current handoff and next steps](../../docs/atmosphere-next-steps.md)

Licensed under the workspace's Apache-2.0 terms. The numerical implementation,
fixture and procedural kernels are original; no implementation/assets from the
unlicensed visual references are included.
