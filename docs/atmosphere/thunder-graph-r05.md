# R05: physical thunder sources and sample-clock scheduling

This slice connects the selected B source to accepted electrical geometry and
current pulses, then renders prepared events against an explicit device-frame
epoch. It remains a CPU reference with no installed audio device, active game
weather hook or renderer integration. The B synthesis and resampler are unchanged
from [R04](thunder-prepared-r04.md).

## Physical source mapping

`lightning::thunder::mapping::MappedThunder::prepare` consumes a `ChannelGraph`,
current-pulse descriptors, a fixed clap/roll palette and explicit limits. The
graph is immutable. It receives no presentation mesh or `RefinedChannel`, so
visual detail cannot change source identity, strength, timing or source count.

Every `MappingPulse` has a stable serial, a physical origin, an integer onset,
a `HeidlerPulse`, MTLE-inspired speed/attenuation, a finite integration window
and an initial current share. All nodes in the supplied graph must exist before
each pulse starts. A caller modelling channel growth over time supplies an
appropriate completed snapshot; this API does not energize future branches.

The mapper reroots the tree at each pulse origin and divides incoming current
equally among the outward edges of each junction. It integrates squared base
current once per pulse. Each edge then contributes its analytically attenuated
heating proxy and attenuation-weighted centroid. The proxy has units A² s m;
it includes no inferred resistance, acoustic efficiency or calibrated pressure.
Equal branch allocation is an engineering rule, not a solved electrical circuit.
Pulses contribute independent squared-current integrals; cross terms between
overlapping pulse currents are not included.

Fixed local spatial cells group physical edge contributions. Cell coordinates
and the pulse serial define a region's identity; a stable hash chooses an
existing source from the caller's palette. The caller prewarms those clap/roll
keys before event preparation; the mapper itself does not inspect a bank. It
never generates a new sound seed outside the supplied palette.

Whole edges are assigned to the cell containing their weighted centroid. This
is a bounded spatial quadrature approximation: an edge is not split at cell
faces, and arbitrary changes to physical edge subdivision can change the result.
The maximum admitted edge length is no greater than the cell width. Each region
reports all contributing endpoint bounds and its longest edge, exposing the
size of the approximation. Grouping by spatial cell prevents distant opposite
branches from collapsing merely because they have equal graph distance.

Regions retain summed heating, a heating-weighted position and mean graph
distance. Their emission time is pulse onset plus representative current-front
travel, rounded upward to integer microseconds. A configurable graph-distance
threshold chooses clap versus roll; this classification is artistic.

Pressure gain is a configured scale times the square root of the heating-to-
reference-heating ratio. Neither source weights nor events are normalized.
Invalid/nonfinite gains or pressure-budget excess reject the entire mapping.
Consequently an admitted change in current amplitude preserves the expected
linear gain scaling; zero current produces no emissions. Summed region heating
preserves the admitted edge heating up to floating-point summation roundoff.

Positions remain metres relative to the graph's integer-centimetre anchor. The
host must subtract integer anchors before placing graph and listener coordinates
in the same local floating frame. The mapper does not convert huge absolute
world coordinates to floats or access voxel state.

## Scheduling and ownership

`lightning::thunder::playback::DeviceClockEpoch` binds one simulation timestamp
in microseconds to one device sample frame at a fixed supported sample rate.
Signed timestamp differences use exact integer arithmetic and round upward;
timestamps beyond binary64's exact integer range retain their low bits.
Unrepresentable frame intervals are errors. The caller supplies the clock
correspondence: the library does not query a device or estimate drift.

`ThunderPlayback` reserves its slot capacity at construction. Control-side
`schedule` validates event ID, rate, complete absolute interval, lateness, slot
availability and aggregate retained bytes before taking an event from the
caller's `Option`. Rejection leaves that owner with the caller. IDs are unique
among retained events; insertion order does not change mixing order because
slots are ordered by ID.

The callback-like `render_add` accepts only the exact next contiguous device
frame. Repeated, skipped or rewound intervals, oversized blocks and overflow are
rejected before changing output or state. An empty block at the cursor is a
no-op. Each intersecting event adds cached PCM in stable ID order; the cursor
and pending/active/completed metadata advance without allocation, deallocation,
source generation, locks or owner transfer.

Completed owners remain in their slots and consume their byte allowance. Only
control-side `take_completed` transfers an owner out for reuse or destruction.
This provides explicit backpressure when reclamation falls behind. The timeline
does not evict a sounding event, silently cut a late event, or destroy filtered
PCM at its final sample.

An event may have started before the clock epoch or insertion cursor while its
sound is still travelling. Admission succeeds only if its earliest nonzero-gain
arrival has not been missed. Device restart, pause, speed change or sample-rate
change requires an explicitly constructed new timeline. Asynchronous publication
and acknowledgement, cross-thread reclamation, bank lifetime and drift policy
still belong to the production host adapter. This single-owner reference is
not that cross-thread protocol.

## Bounds

| Resource | Default | Hard maximum or rule |
|---|---:|---|
| Mapping input nodes | 8,192 | 65,536 |
| Current pulses | 4 | 8 |
| Nonzero pulse/cell regions | 16 | 64 |
| Physical edge/pulse visits | 32,768 | `(65,536 - 1) * 8` |
| Mapping preparation capacity | 2 MiB | 16 MiB, cumulative vector payload plus owner |
| Spatial cell width | 500 m | 1 to 1,000,000 m |
| Maximum macro edge | 250 m | Positive and no greater than cell width |
| Retained playback events | 16 | 128, including completed owners |
| Timeline retained storage | 64 MiB | 512 MiB, slot capacity plus event heap payload |
| Output block | 2,048 frames | 65,536 frames |

The mapping bound excludes borrowed graph/palette storage, fixed stack frames
and allocator bookkeeping. Source preparation retains its separate R04 limits.
Mapping lookup work is bounded by nodes times pulses times the region limit,
plus separately bounded pulse quadrature; edge-visit counts are not CPU timings.
The timeline counts each inline event owner in its preallocated slot and each
event heap payload once. Banks, caller buffers, rejected/unpublished events and
other timelines require separate host budgets. Count and byte bounds do not
guarantee an elapsed-time deadline on a contended machine.

## Generated-strike capture

From the repository root:

```sh
cargo run --release -p lithium-atmosphere --example thunder_graph_reference -- /tmp/lithium-thunder-r05 7
```

The fixture grows a floating bidirectional channel in an authored two-lobe charge
field. Source positions come from that generated graph through the mapper; they
are not independently authored audio positions. The final-field report records
convergence, residual and which graph size was actually solved.

| Output | Purpose |
|---|---|
| `strike.wav` | Full-current event through mapping, cached sources, preparation and scheduling |
| `half_current.wav` | Same scene with half current and the same master export gain |
| `distant.wav` | Same physical source event heard by a farther fixed listener |
| `channel.csv` | Accepted physical graph and its stable node/parent identities |
| `sources.csv` and corresponding variant files | Mapped source metadata and propagation intervals |
| `sources.svg` | Diagnostic projection of the physical channel and source regions |
| `report.json` | Input configuration, exact epochs, graph/source counts, timings, memory, validation and export gain |

All WAVs share one master export gain, preserving current and distance-level
comparisons. Travel silence is rendered through the timeline and then trimmed
for listening, preserving source-relative arrival intervals and full tails.
The report records the physical/device epochs and removed frames. The generated
captures use the same attributed procedural B model; they contain no recordings.

Verification includes zero-current mapping, half-current pressure scaling,
visual-depth independence, callback-block partition equality, retained completed
owners and explicit off-render reclamation. A separate debug allocator guard
exercises borrowed and filtered events through the timeline. Executed counts,
capture results and release checks are recorded in the session handoff and
capture package; these numerical gates do not constitute a listening judgement.

### Executed seed-7 reference

The captured graph contains 192 nodes, 191 edges and 54 branch points. Its final
field solve reports all 192 nodes and a converged residual of 0.049814 V against
the fixture's 0.05 V tolerance. Eight regions cover the 191 physical edges: two
clap and six roll sources. This is a floating bidirectional discharge, not a
validated ground attachment.

Visual depths zero and five produce 191 and 6,112 presentation segments with
identical mapped sources. Zero current produces none. Halving the 30 kA pulse
gives one quarter of the heating proxy and half the raw pressure signal to
floating-point rounding; the maximum raw difference is half a minimum binary32
subnormal. Exported PCM24 differs from half the full-current export by at most
half a PCM24 step. The 257/1,024-frame callback partitions produce identical
raw samples. A 1,000,003 µs offset maps to 48,001 frames at 48 kHz even with
both absolute epochs beyond `2^53`.

The nearby full/half captures are 4.823021 seconds after trimming, and the
farther capture is 4.435708 seconds. All share the recorded export gain
4.5810246. Their approximate peaks are 0.82, 0.41 and 0.08613 respectively.
Each retains 0.45 seconds before its first geometric arrival and the complete
event/filter support followed by at least 0.25 seconds of quiet tail.

| Observed resource | Seed-7 result |
|---|---:|
| Cached three-source bank | 1,725,608 bytes |
| Retained mapping | 1,824 bytes |
| Cumulative mapping preparation bound | 13,856 bytes |
| Eight-source filtered event | 5,138,576 bytes |
| Empty timeline | 3,544 bytes |
| Timeline with completed event retained | 5,141,960 bytes |
| Timeline after control-side reclamation | 3,544 bytes |

One shared-host release run observed 5.80 seconds for field growth, 309 ms for
bank preparation, 0.228 ms for mapping, 22.3 ms for near-event/timeline preparation
and 0.965 ms to render the complete 7.285-second nearby timeline including travel
silence. These are single-run observations, not target-device or deadline
benchmarks. Field solving, source generation and filtering remain worker work.

## Next integration boundary

The active engine's `VoiceSound::process` receives a sample rate during its
callback and forwards frames to a `Voice`; its existing atomic scalar controls
do not publish this graph, source bank or event ownership. The next host slice
needs an owned source representation suitable for transfer, a bounded publication
and completion protocol, rate/reset acknowledgement and off-callback retirement.
Then the dedicated voice can use the existing mixer limiter and capture backend.

Moving listeners, voxel occlusion/material filtering, exact attachment/world
commands, live cloud lighting and GPU field/visual work remain separate gates.
The current source-placement approximation and authored propagation color are
not a shock-wave, atmospheric refraction or diffraction simulation.
