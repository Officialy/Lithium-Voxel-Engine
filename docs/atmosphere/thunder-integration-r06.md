# R06: engine thunder, moving propagation and centimetre lightning

This checkpoint connects the existing field-grown physical graph and preferred
B thunder source to the actual Kira mixer and a bounded Vulkan compute consumer.
It also incorporates centimetre foundation commit
`bc6484e91e42affb014bd30774aae85882ab657d`. The active application's world remains
16 cells per metre; the exact centimetre world is an independent snapshot.

The source is original project integration around the previously attributed
Apache-2.0 thunder model. No implementation was imported from the unlicensed
cloud or triggered-discharge repositories. Source provenance remains in
`crates/lithium-atmosphere/src/lightning/thunder/source/ORIGIN.md`.

## 1. Transferable ownership and actual engine output

`OwnedThunderEvent` retains an immutable `Arc<PreparedThunderBank>`. Dry
components store source keys; distance-filtered components own their prepared
PCM. Conversion moves filtered vectors and copies descriptors, preserving the
borrowed renderer's sample arithmetic. The complete temporary descriptor overlap
is admitted before conversion. No self-reference, leaked bank or lifetime cast
is used.

`lithium_audio::thunder::ThunderVoice::new` returns one control endpoint and one
`Voice`. `ThunderControl::prepare` or `prepare_moving` reserves an event slot and
its bytes before publication. `publish` moves the owner through a fixed SPSC
ring. The callback admits commands at block boundaries, mixes by event ID and
returns terminal owners through a second fixed ring. Full publication leaves
the owner staged. Finished, cancelled, late and rate-invalid owners remain
charged until `poll_completion` retires them on the control thread. A disconnected
control leaves bounded owners in the callback/queues until stopped-backend
teardown; callback processing does not destroy them.

The pipeline budget includes fixed control/voice structs, ring payloads,
reservation and active slots, stereo scratch, one shared bank and every admitted
event from unpublished preparation through completion acknowledgement. Default
limits are 16 events, 32 commands, 64 MiB and 2,048 scratch frames; hard limits are
128 events, 512 commands, 512 MiB and 65,536 scratch frames. Large callback buffers
are processed in bounded scratch chunks. Allocator bookkeeping, the backend's
own allocations, caller output, geometry preparation and source-bank synthesis
workspace are separate. Replacing a bank admits simultaneous old/new retained
bank storage. Bank generation itself retains its existing worker work/byte caps.

The dedicated `PreparedStereo` mixer placement does not apply another spatial
panner, per-emitter low-pass or reverb send. It still uses the Events group and
master limiter. `AudioEngine::install_thunder_voice` keeps this voice outside the
ordinary event/ambience pools, so their idle logic cannot pause its sample clock.
`CaptureBackend` exercises this actual Kira path without opening an audio device.

### Clock and restart contract

The host provides `DeviceClockEpoch`, binding simulation microseconds to a frame
address at the voice's first render. Frame counting then follows actual rendered
samples, not wall time or floating simulation seconds. `status` exposes the next
device frame and a packed rate/revision request. Preparation and callback
admission both check lateness; queue delay cannot silently truncate a newly
published strike.

A rate change mutes the voice and returns old-rate owners. An explicit reset has
the same retirement boundary. For an explicit reset, also wait for
`reset_acknowledged`; an already-muted rate change is not acknowledgement of a
later reset command. Drain completions, prepare the appropriate bank off
callback, supply a new explicit epoch through `install_epoch`, and wait for
the callback's revision acknowledgement before admitting new events. Unsupported
rates remain muted; supported rates are 22,050, 44,100, 48,000 and 96,000 Hz.
Hardware clock drift estimation and synchronizing a renderer to a device's
physical DAC presentation time remain host integration work.

## 2. Moving listeners without source replay

`MotionDescription` copies fixed source identity/rate/configuration metadata,
without PCM or reference-count ownership. It remains available after publication.
On the control/worker side, `MotionUpdate::prepare_description` calculates a
listener snapshot's arrival, distance gain, equal-power stereo gain and filter
pole, including an explicit `PathTransfer` per source.

The callback's `MovingThunderState` contains at most 64 component states. Gain
and one-pole coefficients ramp continuously over one frame to one sample-rate
second. A started component retains its source cursor and original arrival;
moving the listener cannot restart its clap or roll. Pending arrivals may change.
If an updated pending arrival is already past, its elapsed prefix is skipped
with a bounded fade. This tier deliberately does not resample for Doppler or
solve moving-wavefront interception. It adds no periodic pan modulation.

The finite low-pass tail is 50 ms, with an 80 Hz minimum cutoff. Geometry,
distance, material queries and logarithms are computed outside the callback.
The callback holds no voxel snapshot and performs no traversal.

## 3. Exact centimetre material paths

`TreeSnapshot::material_path` extends the existing CPU exact segment traversal
without changing first-hit raycast behavior. The half-open segment accumulates
physical path length per material in a fixed 256-entry array. It skips uniform
cubes of air **and** solid material, using the same exact symbolic cell/face
ownership. The lengths are binary64 measurements of exact traversal intervals.
Every interval must be known, including the path beyond an opaque barrier.

`lithium_audio::cm_acoustics` adds an immutable snapshot/registry-bound adapter.
Local metres are explicitly quantized once to 1/4,096 cm, then combined with an
integer-centimetre anchor. Large world coordinates are never first combined into
a global float. The supported world remains ±13,400,000,000 cm; local conversions
are limited to ±30 km per axis. Query identity includes caller scene identity,
snapshot revision, full material registry key and acoustic profile revision.

A table maps material IDs to authored low/mid/high pressure transmission through
one metre. Material zero is known air; unbound non-air semantics are unavailable.
Complete paths integrate thickness before deriving a low-band pressure gain and
a one-pole fit to relative high-band transmission at 4 kHz. These are authored
acoustic approximations, not measured wall properties or a wave solver.

The shared worker allowance admits at most 64 paths, 1,048,576 total tree probes
and 65,536 probes per path. Missing regions, address-domain exit, unmapped
materials and exhausted budgets are explicit unavailable outcomes. A host may
retain a last valid result, mute or retry according to its own policy; it must
not label any of these outcomes as an open path. Snapshot/profile changes must
invalidate cached transfers. `CmAcousticCache` optionally retains at most 64
complete results in a fixed inline owner, admitted by a 16 KiB default budget.
Its exact key includes both Q12 endpoints and the complete result identity.
Orientation-only updates reuse paths; each hit charges one query slot and zero
new tree probes. Missing/budget failures are never cached. Full caches replace
entries in deterministic round-robin order, with explicit invalidation APIs.

## 4. GPU channel visibility and pulse exposure

`lithium_render::cm_lightning::PreparedLightning` consumes the physical graph and
the same `MappingPulse` descriptors used by sound mapping. It caches rerooted
branch shares and physical arclength separately from stable refined presentation
segments. `write_exposure` integrates squared-current pulse contributions over
an explicit integer-microsecond frame interval. Brightness uses an authored
exposure scale; it is not radiometrically calibrated. Independent pulses omit
overlapping-current cross terms, as the acoustic heating approximation does.

`CmLightningPass` owns a private exact Q12 material image and immutable segment
bindings. Its compute shader resolves analytic segment cores/glow against the
existing voxel hit distance. Unavailable/invalid/budget pixels retain the base
RGBA and unchanged status/face texture; the pass does not generate diagnostic
checker colors. A zero exposure performs a byte-identical image copy, and
repeating the same exposure without changed visibility records no new work.
Camera updates explicitly retrace; geometry/window/material replacement requires
a new owner. Submit a recorded encoder before another upload/reuse of that same
pass; abandoning an encoder requires a fresh trace before trusting its cached
recording state. Old GPU resources follow the host's submission retirement policy.

This tier's surface flash is an **unshadowed direct-light approximation**. The
channel itself is depth clipped. The laboratory graph is not yet grown against
the centimetre solid/conductor field: visibility and acoustic queries inspect
it after growth. There is no multiple scattering in clouds, shadow-ray
acceleration or electrical field solve on the GPU. The compute
consumer uses baseline Vulkan features and has a CPU pixel oracle. It does not
claim RTX ray-query execution merely because Vulkan is used.

Preparation defaults to 256 physical edges, 2,048 visual segments, eight pulses
and 4 MiB; hard limits are 512 edges, 4,096 segments, 16 pulses and 16 MiB.
The composite separately admits pixel/segment work and GPU buffer/texture
storage against device limits. Its exact ABI is 48 bytes per visual segment and
16 bytes per physical-edge exposure, plus a 32-byte uniform and four output
bytes per pixel. The underlying trace/material image is separately accounted.
The initial shader is a bounded linear segment scan, not a production
kilometre-scale acceleration structure.

## 5. Shared discharge and application demonstrations

`lightning::laboratory::DipoleDischarge` centralizes the existing 19³, 192-node
field-grown fixture. Its default configuration preserves R05's full-size graph.
`DipoleConfig::centimetre` reduces spacing from 40 m to 0.3125 m and compensates
charge density to preserve the voltage problem. This is a finite inspection
scene. Audio uses its actual metre distances; it does not pretend a small bolt
has kilometre travel delay. Accepted topology remains the shared authority.

Run the application with the selected B source:

```sh
cargo run --release -p lithium-app -- --thunder-demo 7
cargo run --release -p lithium-app -- --offscreen --thunder-demo 7 --audio-render /tmp/thunder-app.wav --audio-seconds 10
```

The opt-in application demonstration prepares the graph and source bank on the
shared Background work pool before its frame loop, installs one full-size
strike and follows camera movement at up to 20 control updates per audio
second. Unchanged poses sleep. The ordinary content path adds no thunder event.
The demo uses an explicitly open direct path because the active world has not
migrated to centimetres. Its event retires after completion; a device reset
cancels it without replaying an already heard strike.

Separate combined laboratories exercise the centimetre geometry:

```sh
cargo run --release -p lithium-audio --example thunder_storm_capture -- /tmp/thunder-r06 7
cargo run --release -p lithium-render --example cm_lightning_preview -- /tmp/lightning-r06
```

The audio capture writes the normal-size engine thunder and three small-scene
comparisons: the visible fixture, an additional 40 cm wall, and movement along
that wall. All four use one export gain and PCM24 delivery, preserving relative
levels. The centimetre video/visual example and small-scene audio use the same
discharge and 30/18 kA pulse pair separated by 40 ms. Native source information
remains 22,050 Hz PCM16-equivalent; resampling/export does not invent source
bandwidth or resolution. No recording is mixed into these captures.

## 6. Electrical solver work reduction

The weighted-Jacobi residual pass now keeps each free node's next stencil target
in the existing scratch vector. The next relaxation consumes that target,
instead of evaluating the same six-neighbour stencil again. Every solve
refreshes targets before use, so charge/boundary changes invalidate implicitly
at the solve boundary. Sweep order, arithmetic, convergence tolerance and
floating-conductor constraints remain unchanged. No extra field buffer is added.

An interleaved, serial release comparison of seeds 7, 11 and 42 observed baseline
growth times of 8,754/8,833/7,815 ms and candidate times of 4,924/4,602/4,347 ms on
this shared host: 1.778×, 1.919× and 1.798× respectively. All physical/source CSVs,
nine WAVs and every non-timing report field matched byte for byte. Mean observed
growth time fell from 8,468 to 4,625 ms. These are three host observations, not
a frame-time guarantee or GPU acceleration result. Reproduction:

```sh
python3 scripts/atmosphere/compare_field_captures.py OLD_RELEASE_EXAMPLE NEW_RELEASE_EXAMPLE /tmp/field-comparison
```

## Verification and remaining work

Executed checks, exact implementation identity, capture hashes and remaining
gates are recorded in [the atmosphere handoff](../atmosphere-next-steps.md).
The integration requires the repository gate and release build, allocator
guards through actual Kira completion/reset paths, exact material-path tests,
GPU/CPU image parity and the complete shader-to-Metal checks. Software Vulkan
results establish correctness on that driver, not RTX performance.

Next work is a windowed synchronized storm viewer; tiled or hierarchical segment
culling with an unchanged oracle; cloud-volume emission and occluded surface
lighting; bounded GPU field/growth against the CPU reference; authoritative
weather event persistence/replication; measured target-device sound and graphics
latency, and listening feedback on the new captures. Reflections, diffraction,
weather-dependent sound refraction and Doppler remain separate acoustic tiers.
