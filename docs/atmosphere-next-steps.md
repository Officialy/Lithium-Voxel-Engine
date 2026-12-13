# Atmosphere development — next steps and session handoff

## Current checkpoint

| Item | State |
|---|---|
| Branch | `feat/atmosphere-lightning` |
| Implementation commit | [`2b14a48`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2b14a48cbb032f4b4bd7f7c6df6c23c02b706425) |
| Separate Clippy cleanup | [`fd56820`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/fd56820541d76ba816488a3833b07023af73f05b) |
| Base | `hard-fork/1cm-foundation` at `c38ec36b8f32078ee82e1ad33dc029f223a90de4` |
| Session | 13 December 2026 |
| Implementation | Bounded CPU reference crate and reproducible lightning/thunder laboratory |
| Design | [Frozen R0.2 specification](atmosphere/specification-r0.2.md) |
| Implemented contract | [System](systems/atmosphere.md) and [mathematics](systems/atmosphere-math.md) |

This checkpoint starts the atmosphere workstream without replacing the
centimetre geometry workstream. The active renderer still uses the legacy
world. The new crate is a workspace member but no application runtime calls it.
The [centimetre handoff](1cm-next-steps.md) retains the fork's history.

A final fetch found concurrent foundation work: `hard-fork/1cm-foundation`
advanced to `72f1fd1eeae70d8ffea5e0190edc30e2857cd7a5`, including bounded
interactive-viewer code introduced by `db461d7`. Its
[separate viewer checkpoint](https://github.com/Officialy/Lithium-Voxel-Engine/blob/72f1fd1eeae70d8ffea5e0190edc30e2857cd7a5/docs/1cm-viewer-checkpoint.md)
is the authoritative record for that work. This atmosphere branch remains
based on `c38ec36`; the newer viewer/shader changes are outside its validation
and have not been merged. Before connecting atmosphere to that viewer, review
and integrate the foundation updates and validate the combined source. The
independent CPU channel-refinement step can proceed on the current branch.

## Delivered in this slice

- Analytic scene-linear RGB medium transport, exact zero-extinction limit and
  ordered near/far radiance/transmittance composition.
- Bounded binary64 Poisson grid with authored space charge, fixed potentials
  and a single floating equipotential conductor with a total-charge constraint.
- Sequential polarity-aware stochastic growth, seeded selection, an append-only
  channel tree, event-local stable IDs, integer-microsecond birth times and
  explicit budget, convergence, domain and attachment outcomes.
- Peak-normalized Heidler current, bounded interval integrals and MTLE-inspired
  pulse propagation by rerootable graph arclength and declared branch share.
- Immutable count/byte-bounded acoustic patches, causal reception-position
  delays, procedural finite kernels, three-component distance filtering and
  ordinary stereo output into caller-owned buffers.
- An original intracloud fixture that exports the electrical graph, its debug
  projection, current waveform, six-second stereo WAV and diagnostic report.
  Its raw pressure proxy depends on propagated squared-current integration;
  final listening normalization is separate and reported.

The example's 19-cubed grid is a coarse topology laboratory. It has visible
six-neighbour lattice bias. There is no fine channel reconstruction, rendered
cloud flash, voxel impact, Vulkan acceleration or engine audio scheduling.
No target-device performance or calibrated sound-pressure claim follows from
this reference. The implementation and procedural fixture contain no code or
assets copied from the unlicensed visual references.

## Reproduce the laboratory

From the repository root, using the workspace Rust toolchain:

```sh
cargo test -p lithium-atmosphere --all-targets --locked
cargo run --release -p lithium-atmosphere --example lightning_reference --locked -- /tmp/lithium-lightning-reference 7
```

On Windows, substitute an output path appropriate for that host. The argument
order is output directory, then seed. Keep generated output outside tracked
repository files. Inspect `report.json` before interpreting the image or WAV.

### Observed seed-7 output

| Measurement | Observed |
|---|---:|
| Field lattice | 19 × 19 × 19 nodes, 40 m spacing |
| Accepted channel | 192 nodes, 191 edges, 54 branch points |
| Leader polarity | 93 positive nodes, 98 negative nodes, one neutral seed |
| Stop reason | Declared node budget |
| Final field residual | 0.04981368507924344 V; requested tolerance 0.05 V |
| Report freshness | Final field explicitly solved for all 192 exported nodes |
| Floating charge | 9.825582188149884e-19 C for a requested neutral channel |
| Retained growth allocation | 415,963 bytes, excluding caller/export buffers |
| Acoustic plan | 191 patches, 9,288 retained bytes |
| First direct acoustic arrival | 1.8112968334585111 s after event epoch |
| First nonzero PCM frame | 86,944 / 48,000 = 1.8113333333333332 s |
| Last nonzero PCM frame time | 4.749520833333333 s |
| Capture | 288,000 stereo frames, 48 kHz, PCM16, six seconds |
| Generation wall time | 13.301 s on the shared development host |
| Offline audio wall time | 6.014 s on the same host |

These wall times are single offline observations while other build work was
running. They are neither controlled benchmarks nor gameplay-frame budgets.
The float capture separately occupies 2,304,000 bytes before WAV encoding.
The final listening gain is 9823.657, the raw peak is 0.00008347197, and the
pressure-weight sum is 0.10671860045940376. These arbitrary reference scales
are not pascals, electrical-to-acoustic efficiency or comparable absolute
loudness across independently normalized captures.

Canonical output SHA-256 values from this run:

```text
channel.csv   2b8142fd0d5cdaea61481bf3325502dad4b75561fa41de2b08b6110466b7a016
lightning.svg f80ccc56b09f264ddff9c522d41364f04f8a28f6e01afa4f6a46c0365d78d396
pulse.csv     3e1bb10b52be9edafc2307d34cac0cfb58f111e30d7bd05e744f6f467e5b91cf
thunder.wav   c5b14ae0f745b72296957ff6c3a81530b964e691ce9d032ca8b817738db1ea0f
```

The report includes variable wall times, so it is not a deterministic capture
hash. Floating-point solver and transcendental results are not promised
bit-identical across architectures. Authoritative replay must retain accepted
channel data rather than regenerate it independently on every client.

## Verification checkpoint

Executed on Linux x86-64 with Rust 1.95.0. The development/test profiles kept
the repository's optimisation settings; debug information and incremental
compilation were disabled, with three build jobs. Temporary userspace ALSA and
udev development files supplied the Linux link dependencies. An initial ALSA
link failure was corrected in that local setup, without changing repository
dependencies; a separate link-and-run check verified the correction.

| Command or check | Final result |
|---|---|
| Complete `scripts/check.sh` | **Passed:** formatting, strict workspace Clippy, workspace tests and standalone default pack |
| `cargo check -p lithium-app --locked` | **Passed** |
| `cargo test -p lithium-atmosphere --all-targets --locked` | **Passed:** 42 tests, zero failed/ignored |
| `cargo clippy -p lithium-atmosphere --all-targets --locked -- -D warnings` | **Passed** |
| Workspace formatting and Clippy from `scripts/check.sh` | **Passed** |
| `cargo test --workspace` from `scripts/check.sh` | **Passed:** 1,745 tests, zero failed, 87 ignored |
| Standalone default-content-pack gate in `scripts/check.sh` | **Passed:** one selected test, zero failures |
| `cargo build --release --locked` | **Passed** for the complete workspace |
| Release `lightning_reference` example, seed 7 | **Passed:** graph, pulse, SVG, WAV and report produced |
| Capture integrity | **Passed:** node/parent chronology, finite samples, PCM16 header/frame count, delayed first sample, completed tail and bounded peak |
| Staged diff whitespace and new local documentation links | **Passed** |

The 42 atmosphere tests comprise 36 library tests, five transport integration
tests and one example coupling regression. The workspace total includes the
first 41; the example regression is additional coverage, not another 42 unique
workspace cases. The standalone default pack load
passed as a separate command; it is not added to the 1,745 workspace total.

Rust 1.95 Clippy required small expression/iteration/match-guard cleanups in nine
existing files. They form a separate commit, retain existing assertions and
selection rules, and introduce no lint allowances. In particular, restore's
unloaded derived chunk still takes its original no-op path rather than falling
through into downsampling. The full workspace suite covers those files.

GPU runtime suites, Metal translation, interactive Windows checks, playback on
an audio device, calibrated sound pressure and RTX 3070 Ti performance were
**not run**. No WGSL shader or production render/audio adapter was added in
this slice. The 87 ignored tests remain ignored; they are not reported as
passes. Hosted CI was not run for this feature branch.

The evidence-only close-out changes this handoff and the general centimetre
handoff. Executable source is unchanged from the implementation commit linked
above. All required current-slice gates passed; no source edits remain pending.
The standalone capture package retains the successful test/build logs and
source identity. Generated captures, logs and build products are not committed.

## Next implementation: continuous channels and pulse-driven presentation

1. **Add deterministic continuous channel refinement.** Keep the accepted
   electrical graph and branch identity immutable. Refine each macro edge into
   a bounded polyline, with shared junctions, endpoint preservation, a seeded
   local basis and a defined relationship to the solved field. Expose arc
   length and birth/arrival intervals without changing electrical or acoustic
   identities. Test endpoint/junction continuity, cap rejection, prefix
   stability, seed repeatability and refinement-independent event energy.
   This directly addresses the visible lattice and detail limit of this slice.
2. **Add a small frame-exposure reference and renderer adapter.** Integrate the
   pulse over the actual frame interval and distribute emission along the
   refined channel. Declare metre-to-centimetre anchor conversion, pre-exposure,
   depth ordering, radiance/transmittance output and history invalidation.
   Use the existing volume transport oracle before coupling flashes to clouds.
3. **Port the field solve to bounded GPU compute against this oracle.** Begin
   with fixed-charge/fixed-boundary and floating-conductor parity fixtures;
   specify f32 residual/charge tolerances and memory accounting. Establish a
   bounded 64-cubed working domain only after resource admission is implemented.
   Keep sequential CPU growth as the reference; approximate GPU growth must
   report stale-field/batched-step differences. Shader changes require GPU
   comparisons and Metal translation checks. Vulkan ray queries are a later
   geometry-visibility capability, not a shortcut for the Poisson solve.
4. **Connect production thunder through a worker-built plan and host clock.**
   Define the simulation/audio epoch mapping, listener rebasing, render-block
   motion handling, queue admission, active/retired-plan limits, callback
   allocation prohibition and reclamation. Separate source pressure from final
   limiting. Add exact centimetre occlusion/material adapters with explicit
   unavailable/budget outcomes before claiming voxel acoustics.

Each step needs its own bounded work package and oracle. Do not combine all
four into an unreviewable renderer/audio rewrite. Real Windows/RTX 3070 Ti
measurements follow a working integrated path and exclusive measured runs.

## Other integration boundaries

- Explicit grid attachment targets in the laboratory are not world strikes.
  Authoritative attachment must validate exact voxel surface, material,
  snapshot revision and unavailable-data state through the command path.
- The present floating field accepts authored charge; it does not evolve or
  conserve meteorological charge reservoirs or resolve streamer physics.
- Fine visual tessellation must reuse the acoustic plan. Electrical graph
  subdivision needs a separate physical quadrature/coherence contract; only
  splitting an identical coherent acoustic patch has an exact current test.
- One plan's patch/byte cap is not a global event budget. Multiple overlapping,
  queued and retired plans must be admitted and accounted for together.
- CPU scalar references intentionally use f64. They are not GPU ABI layouts,
  callback-safe preparation routines or a cross-platform networking format.

## End-of-session obligations

Keep this page and `docs/1cm-next-steps.md` current. Record actual commands and
results, source identity, remaining changes and the next smallest acceptance
slice. Preserve earlier centimetre evidence as historical evidence; do not
relabel it as validation of new atmosphere or renderer source.
