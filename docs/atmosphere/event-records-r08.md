# Deterministic schedules and accepted-event records (R08)

The atmosphere crate provides a bounded event clock and a checked accepted-graph
record. Both are independent of engine, GPU, filesystem and audio-device code.
They supply primitives for host orchestration; they do not simulate weather
ecology, stream world data, apply gameplay damage or schedule work from an audio
callback. The B thunder source and its envelope are unchanged.

## A deterministic event clock

`lightning::schedule::StormSchedule` receives integer simulation microseconds from
the caller. Its controls are explicit:

```rust
ScheduleConfig {
    lineage: 41,
    seed: 7,
    first_time_us: 5_000_000,
    interval_us: 8_000_000,
    jitter_us: 1_000_000,
    max_due_per_poll: 4,
}
```

Each `ScheduledEvent` contains `EventKey { lineage, serial }`, its original
`time_us` and a `source_seed`. The host assigns a persistent lineage. Serials start
at zero and never wrap. Interval jitter and preparation seeds use separate
counter-derived integer streams, so changing the polling cadence does not change
the strike sequence. Jitter lies in the inclusive integer range ±jitter_us around
the nominal interval; the minimum interval must remain positive. No floating
clock or platform RNG participates.

`poll(now_us)` returns a borrowed `SchedulePoll` with at most the configured batch
size. Its `backlog` flag explicitly reports whether more events are already due;
`next_time_us` remains the original time of the next event. The policy is bounded
FIFO catch-up: overdue events are retained in the implicit serial stream and
their times are not rewritten. Calling again at the same simulation time can
drain another batch. The implementation has no growing pending-event queue.

The maximum batch is 1,024 events. Its vector reserves storage in construction
and is reused. The host must decide how many batches to process and how to admit
their graph/audio preparation costs. A due event is not a promise that all
downstream work fits a frame.

| Condition | Result |
|---|---|
| Clock advances or repeats | Emit a bounded earliest-due batch. |
| Clock precedes the last successful poll | `BackwardsTime`; continuation unchanged. |
| More due events than fit a batch | Return `backlog = true`; retain the rest. |
| Next serial or scheduled time would overflow | `Overflow`; publish no partial batch and leave continuation unchanged. |
| Invalid interval, jitter or batch size | Refuse construction or restore. |

The overflow policy also withholds a final event if its continuation cannot be
represented. It never wraps into an earlier time or duplicates an event ID.

`snapshot()` preserves the controls, next serial, next scheduled time and last
successful poll time. `ScheduleSnapshot::to_bytes()` returns exactly 80 bytes;
`from_bytes()` validates magic, version, reserved flags, exact length, bounded
controls and continuation consistency. `StormSchedule::restore()` reserves the
same bounded batch and resumes directly, including a partially drained backlog.
Snapshot bytes are host data; this format is not an authenticated save protocol.

## Persist accepted geometry instead of regrowing it

The accepted-event API is:

```rust
let accepted = AcceptedEvent::capture(
    key, source_seed, provenance, &graph, &pulses, limits,
)?;
let bytes = accepted.encode(limits)?;
let replay = AcceptedEvent::decode(&bytes, limits)?;
// Build visual and acoustic preparation from replay.graph() and replay.pulses().
```

`AcceptedEvent` owns the accepted graph and a nonempty canonical pulse sequence.
Its `source_seed()` preserves visual/acoustic preparation choices. Its opaque
`provenance(): [u64; 4]` is caller-bound metadata for a snapshot/profile/model
identity. The codec does not interpret these words or assert that a current world
still matches. Exact voxel receipts or gameplay payloads remain separately
host-owned; the record stores physical channel geometry and pulse roots.

Decoding constructs `ChannelGraph` nodes directly in their accepted order. It
does not call a field solver, advance a growth RNG, or select new branches. Node
positions retain their exact finite IEEE-754 bits, including signed zero, while
the integer anchor remains separate. Parent serials, birth times and polarity
are retained. The restored graph reserves its accepted node count; unused growth
capacity is not replay authority and is not serialized.

Pulse IDs are sorted on capture and must be unique. Encoded records require them
in strictly increasing order. Each pulse retains its physical origin, event-local
onset, Heidler parameters, MTLE parameters, integration duration and initial
current share. Decoding reuses `HeidlerPulse::new` and
`MappingPulse::validate_for_graph`: roots must exist, the entire supplied channel
must already be born, and the existing finite timing/propagation/share limits
still apply. An attachment-root pulse stays rooted at that accepted surface node.

The codec stores pulse descriptions, not private numerical caches or prepared
PCM. Current-shape normalization is reconstructed by the validated pulse model.
Existing cross-platform floating-point limitations still apply to preparation;
the accepted branch choices and their position bits are preserved.

## Version-one binary layout

All integers and floating-point bit patterns use little-endian encoding. Unknown
versions, nonzero reserved fields, truncation and trailing bytes are refused.

| Section | Encoded size | Contents |
|---|---:|---|
| Header | 100 bytes | `LSTORM\0\0`, u16 version, zero u16 flags, lineage/serial, source seed, four provenance words, three i64 anchor coordinates, u32 node count and u32 pulse count |
| Node | 44 bytes each | u32 canonical serial, u32 parent (`u32::MAX` for root), three f64 position bits, u64 birth microseconds, u8 polarity and three zero reserved bytes |
| Pulse | 88 bytes each | u64 pulse ID, u32 origin, zero u32 reserved, u64 onset microseconds, eight f64 parameter bit patterns |

The root alone has no parent or polarity. Every other node references an earlier
canonical serial, has positive finite edge length and cannot predate its parent.
Loading rejects duplicate/out-of-order node serials, future parents, invalid
polarity, nonfinite coordinates, zero-length edges and invalid pulse data.

`RecordLimits` checks node and pulse counts before allocation. The hard bounds are
65,536 nodes, eight pulses and 16 MiB. The default admits 8,192 nodes, eight pulses
and 2 MiB. `max_bytes` covers encoded bytes **plus** retained graph and pulse vector
payload; borrowed inputs, fixed owners and allocator bookkeeping are excluded.
The encoder and decoder also check actual reserved capacities. A byte limit that
only covers the on-disk file can therefore be insufficient for its loaded owner.

Neither format is encrypted, signed or a substitute for host save integrity.
Unknown provenance or stale geometry cannot authorize world changes merely
because the data decodes successfully.

## Evidence

Tests compare frequently polled schedules with a delayed bounded catch-up,
including exact event IDs, original times and preparation seeds. A versioned
snapshot taken during backlog produces identical continuation after restore.
Backwards time and overflow tests verify unchanged continuation and absence of a
partially published batch.

Record tests cover a branching graph with a large signed anchor and signed-zero
coordinates, attachment-root pulses, deterministic byte-for-byte round trips,
canonical pulse order, empty/duplicate input, count and combined byte budgets,
wrong versions and flags, truncation/trailing data, invalid topology, nonfinite
geometry, unknown roots, premature pulses and invalid Heidler parameters.

```sh
cargo test -p lithium-atmosphere --lib lightning::schedule
cargo test -p lithium-atmosphere --lib lightning::record
```
