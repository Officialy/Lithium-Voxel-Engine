# R08 asynchronous storm acoustics

The storm viewer sends material-path queries to the shared Background work pool.
Ordinary live control service no longer traverses the centimetre tree. The B
source bank, source identities, resampler, propagation calculations, continuous
source cursors and 50 ms moving-parameter ramps are unchanged.

## Owners and bounds

`AudioHost` owns an `AcousticWorker`. Its request inputs contain exact Q12 source
points, the accepted listener pose and a retained immutable query scene. The
public `CmAcousticQuery::retain` operation increments the snapshot owner and
copies the fixed acoustic material table; it performs no traversal or heap
allocation. `CmAcousticScene::query` borrows that same validated input later.

| Resource | Bound or policy |
|---|---|
| Admitted acoustic components | 1–64, in original source order |
| Query work | Up to 64 paths, 4,096 probes per path, 262,144 charged probes per request |
| Persistent geometric cache | 64 exact endpoint/identity entries; 11,808 bytes on the checked x86-64 target; unavailable paths are not cached |
| Request owners | One submitted request plus one replaceable, unsubmitted target |
| Pool lane | Background priority, one runner, one queued job |
| Ingress and result | One fixed slot each, created before the frame loop |
| Dispatcher | One sleeping helper, 512 KiB requested stack; it submits jobs and never traverses geometry |
| Acoustic payload accounting | 52,640 bytes on the checked x86-64 target, including the cache; a test caps it at 64 KiB. `AudioReport.acoustic_payload_bytes` excludes shared tree storage, thread stack and scheduler/runtime metadata |
| Voice admission | Existing one-event, eight-command, 16 MiB voice budget |

The helper is necessary because the shared pool's idle-to-ready Rayon scheduler
token may allocate. The frame thread only copies fixed-size payloads, retains
snapshot owners, notifies the helper and uses `try_lock` for ingress/results.
Pool wakeup allocations occur on the dispatcher. Geometry and the reusable
cache remain on the shared Background lane. No dedicated geometry thread or
unbounded task list is created.

A slow query does not accumulate intermediate camera positions. The single
unsubmitted request is replaced by the newest admitted target. Completed
requests return their snapshot/table owner to control, including stale results;
cache entries retain only identities and transfer values. Superseded pending
owners and completed voice owners are also reclaimed on control. The callback
never receives tree, table, query, mutex, or dispatcher ownership.

## Admission, generations and result publication

Each target contains an event ID, monotonic request generation, monotonic pose
generation, exact listener position/right vector and the complete
`CmAcousticIdentity`: scene ID, snapshot revision, material registry and acoustic
profile revision. The host compares the complete target with its latest admitted
target before building or publishing a motion command. An older result cannot
replace a newer pose, scene, geometry, profile or event.

Changed poses are admitted at most every 50 ms of the observed rendered-sample
clock. Between those admissions the last admitted pose remains authoritative
for acoustics. This bounds query traffic while the camera continues moving.
Between a pose request and its completion the previously accepted transfer
remains in use; `PathStatus.pending` exposes that latency.

Scene/snapshot/registry/profile changes invalidate previous material semantics
immediately, independently of the pose interval. Their unverified paths ramp to
silence while a replacement query is pending. Rapid changes still have only one
submitted and one coalesced request. A completed current query supplies a known
transfer or an explicit muted component. Missing regions, unmapped materials,
outside-world paths and exhausted budgets never become open-air defaults.

`PathStatus.pending` means a query or command for a newer admitted target is
outstanding. It is distinct from `CmAcousticUnavailable::Pending`, which means
the complete geometric path requires an unavailable region. The reported
generation names the latest admitted target. Known/muted counts describe the
current published targets while work is pending. Once the current query is
applied, pending clears and the counts describe its complete result.

Motion commands remain fixed-size `MotionUpdate` values. If the voice command
ring is full, control retains one pending command. A newer admitted target
discards that command before publication, so backpressure cannot later apply an
old pose or old material semantics. Sources preserve their elapsed cursors when
an initially unknown path becomes known; their attack is not replayed.

## Initial sound and the common clock

An initial path query publishes no playback owner. `AudioHost::start` returns
`StartOutcome::Preparing` while its paths are pending. Normal polling may collect
the result, but the caller retries the explicit start command to allocate and
publish the event. The live viewer keeps that one Space-key intent until it can
finish. This keeps playback-owner allocation outside ordinary polling.

Only after a current initial result is available does the host choose the
shared visual/audio origin, 500 ms beyond the newly observed voice cursor using
the existing `DeviceClockEpoch` rounding rules. Worker delay spends none of that
lead. Initial unknown components have zero gain in the prepared event itself,
so even an immediate source onset cannot leak a dry attack before the first
motion ramp. The initial filters, known gains and authored B source remain the
same as the synchronous preparation path.

A rate/revision change cancels preparation and invalidates pending work. A
completed old voice also invalidates its outstanding queries before replay can
reserve a new event ID. Returned owners are retired through the same control
service; neither case starts an automatic replay.

## Live and deterministic capture APIs

The live `StormHost::poll`/`AudioHost::poll` paths do not wait for worker work and
do not traverse geometry or allocate request/result storage. An explicit start
may allocate its new playback owner. Control-side reclamation may release
completed owners. The audio callback retains its existing allocation-free,
lock-free rendering and ownership-retirement protocol.

Manual capture has explicit blocking APIs:

- `StormHost::trigger_offline` / `AudioHost::start_offline` finish initial query
  preparation before choosing the shared origin.
- `StormHost::drain_acoustics_offline` / `AudioHost::poll_offline` complete
  admitted queries after each accepted camera/scene update and before the next
  manual PCM block.

Both audio APIs reject hardware playback backends. They may wait for a worker
or help execute the queued job themselves; they do not advance the audio
cursor. Caller assistance starts only after the previous lane handler has
returned its cache, preserving one persistent query state and deterministic
cache accounting. The live service never calls these methods.

Shutdown cancels the coalesced request, finishes/reclaims the outstanding
request and joins the dispatcher on control. This explicit shutdown wait is
separate from live polling and never runs on the audio callback.

## Observability and verification

`AudioReport` exposes requested, submitted, completed, coalesced and stale query
counts, nonblocking mailbox contention, payload bytes, cache work and charged
tree probes. Work spent on rejected stale results remains counted. Together
with `PathStatus.pending` and `generation`, these distinguish a held previous
target, worker delay, unavailable geometry and budget exhaustion.

Focused checks are device-free:

```sh
cargo test -p lithium-render --example cm_storm_viewer audio -- --test-threads=1
cargo test -p lithium-audio --lib cm_acoustics
```

The checks exercise allocation-guarded submission/result service with contested
mailboxes, bounded replacement under backpressure, immutable retained sources,
stale pose/scene/snapshot/profile results, exhausted-budget silence, explicit
initial publication, rate-change cancellation, shutdown, event retirement and
unknown-to-known current-cursor recovery. The existing R07 partial-block clock,
replay, initial-silence and exact B sample comparisons remain in the suite and
use the explicit deterministic drain when a complete query is required.

The checked x86-64 build passed all 18 audio/worker tests as part of the full
viewer CPU suite (44 passed, one exclusive Vulkan test ignored), plus all 11
`lithium-audio` centimetre acoustic tests. The production viewer Clippy target
passed with warnings denied. These are CPU/control checks; hardware playback,
window behavior and physical-GPU acceptance require the separate
[target acceptance run](target-acceptance-r08.md).

This remains a bounded direct-path acoustic approximation. Reflection,
diffraction, moving wavefront interception and hardware ray queries for audio
are separate work; the asynchronous lane changes where material queries run.
