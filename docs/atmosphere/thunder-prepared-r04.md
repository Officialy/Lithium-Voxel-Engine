# Thunder R04: the selected B source in bounded Rust preparation

## Listening decision and implemented boundary

The user found the R03 comparison **significantly better**, preferred **B over
A**, and described A as wind moving back and forth or sounding wobbly. This
selects B as the development direction. It is not acceptance of every seed,
propagation setting or future weather fixture.

`lightning::thunder::prepared` now provides an immutable source bank and a
fixed-listener event renderer in `lithium-atmosphere`. Source generation,
resampling and optional distance filtering happen during explicit preparation.
Playback only adds cached samples to caller-owned stereo blocks. No recording
or A's diffuse-body implementation is used. Panning is fixed for each emission;
the new captures keep every emission centered, adding no stereo movement.

This is an implemented Rust source/playback boundary, not an installed active
engine adapter. It does not create worker threads, publish events to Kira, map
simulation time to device time, track a moving listener, query voxels, or derive
acoustic clusters automatically from `ChannelGraph`. The cloud capture uses
authored positions and emission times. The existing electrical/visual references
and the older `ThunderPlan` remain unchanged.

## Source provenance and preservation

The source implementation is an attributed adaptation of
[Thoralf-M/thunder-synth](https://github.com/Thoralf-M/thunder-synth/tree/55f605981cdc27d81b5740acc9ada133715eaab5),
version 0.1.0, commit `55f605981cdc27d81b5740acc9ada133715eaab5`, under Apache-2.0.
The [origin/change notice](../../crates/lithium-atmosphere/src/lightning/thunder/source/ORIGIN.md)
and complete upstream license are included with the adapted files. This code is
not represented as entirely original Lithium synthesis. No code or assets from
the unlicensed visual reference projects are used.

The adaptation preserves native 22,050 Hz synthesis, source constants, random
draw order, the original soft knee, truncating PCM16 conversion and `/32768`
decode. The resulting samples are floats with PCM16-equivalent source precision.
Output resampling/export does not add original source bandwidth or precision.

Lithium changes are resource controls: every vector uses a fallible reservation
charged to a cumulative capacity budget, random-event loops share an explicit
iteration budget, small filter definitions use fixed storage, and percentile
sorting is in place. Rain, WAV convenience functions and thread-spawning APIs
are omitted. A budget failure returns a typed error without publishing a partial
source; the model is not silently shortened to fit.

On Linux x86-64/Rust 1.95, every native sample matched the original R03 input
WAVs for clap seed 42, roll seed 7 and roll seed 1234: **zero mismatches across
198,150 frames**. This is same-host source preservation, not a cross-platform
transcendental or perceptual guarantee.

The worker resampler uses a centered rational FIR with a Kaiser window, beta 5,
matching the [SciPy `resample_poly` construction](https://docs.scipy.org/doc/scipy/reference/generated/scipy.signal.resample_poly.html)
used for R03 B. An independent boundary fixture checks the interpolation math.
The complete new B capture has the same timing as R03 and maximum decoded
sample error `1.1920928955078125e-7`, one PCM24 step. RMS error is
`8.156237302664683e-9`; the difference is final floating-point/PCM rounding.
These checks establish preservation of the user-selected source, not the
realism of the new cloud/seed variants.

## Public boundary

| Type or method | Ownership and behavior |
|---|---|
| `SourceKey` | Kind and seed, interpreted with `SOURCE_MODEL_REVISION` and bank output rate |
| `SourceLimits` | Per-source cumulative allocation and stochastic-iteration admission |
| `PreparedThunderBank::prepare` | Sequentially synthesize/resample unique keys once; reject duplicate keys and incomplete admission |
| `PreparedThunderBank::source` | Borrow immutable mono PCM by stable source key |
| `TextureEmission` | Source key, local position, integer-microsecond emission time and fixed linear gain |
| `PreparedThunderEvent::prepare` | Validate all descriptors and a listener snapshot; compute arrival/panning and optional filtered copies |
| `PreparedThunderEvent::render_add` | Add an integer frame interval to caller-owned stereo PCM without allocation, deallocation, locks, synthesis or ownership transfer |

For example, prepare on a worker/control thread, then render only while the
owners remain alive:

```rust
use lithium_atmosphere::lightning::thunder::prepared::*;

let key = SourceKey { kind: SourceKind::Clap, seed: 42 };
let bank = PreparedThunderBank::prepare(48_000, &[key], BankLimits::default())?;
let emissions = [TextureEmission {
    source: key,
    position_m: [0.0, 0.0, 343.0],
    emission_time_us: 0,
    gain: 0.5,
}];
let event = PreparedThunderEvent::prepare(
    &bank, &emissions, ListenerPose::default(),
    PropagationConfig::default(), EventLimits::default(),
)?;
let mut block = [[0.0_f32; 2]; 257];
event.render_add(48_000, &mut block)?; // frame address is relative to this event
```

The event borrows the bank and owns only descriptors plus any filtered copies.
Destruction must happen outside rendering. The final asynchronous host adapter
still needs a publication/completion/retirement ownership protocol; borrowing
here does not establish that protocol. Cache admission must include simultaneous
banks, active events, filtered copies and retired owners.

## Propagation and amplitude

Arrival uses straight-line range and configured sound speed, with microsecond
emission time converted separately to integer and fractional sample frames. The
computed arrival rounds upward, with less than one output-frame quantization.
Travel silence is an offset and consumes no PCM storage.

Pressure gain is `emission_gain * near / max(range, near)`. Equal-power left/right
gains are constant for the listener snapshot. Optional distance coloring applies
only beyond the reference distance, using a one-pole cutoff
`clamp(base * near / range, 80 Hz, 0.45 * sample_rate)`. This is an authored
approximation, not calibrated atmospheric absorption. The source continues with
zero input for the admitted finite filter tail and ends at exact zero.

`render_add` keeps stable emission order, touches only intersecting source/frame
ranges, and checks frame-range overflow before writing. Different block sizes
produce identical samples. It performs no per-block normalization or limiter;
the caller owns final mix headroom. Fixed gains and cache reuse preserve source
character without adding independent stereo or envelope modulation.

## Budgets and measured example

| Resource | Default | Hard boundary |
|---|---:|---:|
| Native synthesis cumulative vector payload | 64 MiB per sequential source | 256 MiB |
| Stochastic iterations | 8,192 per source | 65,536 |
| Cached sources | 16 | 64 |
| Bank retained capacity, including owner/descriptors | 16 MiB | 128 MiB |
| Resampler coefficient/owner allowance | 128 KiB | Fixed |
| Event descriptors | 16 | 64 |
| Event retained capacity, excluding shared bank | 16 MiB | 128 MiB |
| Source output rate | 48 kHz in the example | 22.05, 44.1, 48 or 96 kHz |
| Filter tail | 0.35 s | 0.05–2 s when enabled |
| Emission timestamp | Event-relative microseconds | 128 s; travel additionally bounded to `2^40` frames |

Allocation accounting checks requested sizes before reservations and actual Vec
capacities afterward. Per-source cumulative allocation receives no credits when
temporaries drop; it conservatively bounds simultaneously live vector payload.
It excludes stack, static tables and allocator bookkeeping. The bank's complete
preparation bound is its retained limit plus one sequential source allocation
limit plus the fixed resampler allowance: **80.125 MiB at defaults**. This is a
configured upper bound, not measured peak memory.

The six-source example retains **3,451,168 bytes** in the bank. Each unfiltered
three-component event retains **400 additional bytes** and borrows the cached
PCM. The six-component filtered cloud event retains **3,854,624 additional
bytes**. Output capture buffers are separately reported and are not library
playback allocations.

One release run on this shared host prepared the six sources in **729.5 ms**.
Event preparation took **0.135 ms** for B and **12.0 ms** for the filtered cloud
fixture. Rendering entire 8.3-second B and 11.405-second cloud captures took
**1.70 ms** and **1.26 ms** respectively, excluding encoding. These are single
observations, not controlled benchmarks, device callback deadlines or RTX/Windows
performance. Prewarm/cache sources; do not depend on propagation lead time to
finish synthesis for a nearby strike.

## Reproduce and listen

```sh
cargo test -p lithium-atmosphere --all-targets --locked
cargo run --release -p lithium-atmosphere --example thunder_prepared_reference --locked -- /tmp/lithium-thunder-r04 29
python3 scripts/atmosphere/thunder_audition/check_r04.py /tmp/lithium-thunder-r04 --reference-b /path/to/Thunder_B_Procedural_Texture.wav --require-reference-parity
```

The prior B reference is optional unless numerical preservation is being checked.
The Python checker requires NumPy. Captured reference comparison used NumPy
2.3.5; the earlier R03 resampling used SciPy 1.17.0.

| File | Purpose |
|---|---|
| `preserved_b.wav` | Selected B arrangement through the Rust pipeline, 8.3 s |
| `seed_variant.wav` | Same arrangement with seeds 29/30/31, 8.3 s |
| `intracloud.wav` | Six authored cloud sources, geometric arrival spread and distance filtering, 11.405125 s |
| `report.json` | Source provenance, per-source costs, event geometry/times/gains, memory and observed timings |
| `capture_checks.json` | PCM integrity, support, center-channel equality, hashes and optional B parity |

The cloud's actual first geometric arrival is at frame 416,077. The listening
file removes 394,477 leading frames to put it at 0.45 s, preserving all relative
arrivals and the full tail. Each capture uses one reported peak-normalization
gain; the files are not equal-loudness matched or calibrated SPL comparisons.
No agent could listen to them in this session. B's previous user feedback is
the source-selection evidence; the new variants still need listening feedback.

## Verification and next work

The current all-target atmosphere run passes 95 tests, including 14 fixed-listener
event tests, eight source-budget tests, four bank tests, four FIR tests and a
debug allocation/deallocation guard. Counts include three PCM-helper tests in
the new example. Source preservation, complete capture support and zero clipped
PCM codes were checked. Full repository/build gate outcomes belong in
[the handoff](../atmosphere-next-steps.md).

Next implement a stable physical channel/pulse-to-source-cluster mapper, with
explicit energy/weight aggregation and no dependence on visual tessellation.
Then add bounded worker publication, mixer scheduling and off-callback retirement
to the host. Moving-listener retiming, centimetre material/occlusion queries,
atmospheric variation, reflection/reverb and calibrated acoustic power are later
independent contracts. The listener must remain stationary within each current
prepared plan.
