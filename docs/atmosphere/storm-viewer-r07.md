# R07: one storm viewer, snapshot and sample clock

The opt-in `cm_storm_viewer` example presents the centimetre lightning composite
and drives the real Kira thunder voice from one accepted runtime owner. A
sequential capture mode uses that same owner, rather than constructing separate
audio and image demonstrations. The preferred B source waveform, seeds and
resampler are unchanged.

This is a finite integration laboratory. The normal application still uses its
legacy voxel density. Cloud-volume scattering, voxel-grounded electrical
attachment, GPU field solving and hardware ray queries remain separate work.

## Run

From the repository root, with the normal platform audio/window dependencies:

```sh
cargo run --release -p lithium-render --example cm_storm_viewer
cargo run --release -p lithium-render --example cm_storm_viewer -- --silent
cargo run --release -p lithium-render --example cm_storm_viewer -- --capture output/storm-r07
python3 scripts/atmosphere/check_storm_viewer.py output/storm-r07
```

The ordinary window opens the actual audio device. An unavailable device is an
error with an explicit suggestion to use `--silent`. Silent mode uses the same
Kira mixer without hardware output and advances 800 sample frames on each
visible 60 Hz timer tick. Its virtual clock pauses while hidden. It is an
inspection mode, not a measurement of wall-clock playback or DAC latency.

Capture always uses device-free Kira at 48 kHz and 800 sample frames per video
frame. Add `--software` to require a Vulkan CPU adapter; without it, capture uses
the available headless adapter. `--seed N` selects deterministic field growth.
Preparation runs before the event loop; replays reuse the prepared graph and
bank. The independent checker is for the declared seed-7 acceptance fixture.

| Control | Result |
|---|---|
| Space | Schedule a strike 500 ms beyond the observed voice cursor; busy events refuse replay |
| WASD / E / Q | Move the exact Q12 camera horizontally / up / down |
| Left click / Escape | Capture / release mouse looking |
| Arrow keys | Look without mouse capture |
| Minus / equals | Change horizontal field of view |
| `[` / `]` | Shorten / extend finite ray range |
| R | Reset camera, range and traversal allowance |
| T | Toggle the authored 40 cm wall |
| M | Toggle an unavailable snapshot; unknown geometry supplies no acoustic air paths |
| B | Toggle full / one-probe visual traversal allowance |
| F5 | Recreate the surface while retaining accepted scene and image ownership |

A camera proposal that leaves the export window is rejected. The previous
camera, snapshot, listener and image remain accepted. Shorten the finite range
before moving closer to the boundary. The B control changes the visual query
allowance; acoustic path queries have their own explicit budget.
Rejected resize proposals retain their requested range so repeated bracket-key
adjustments accumulate. Identical rejected proposals are not retried every
redraw. The accepted image continues receiving exposure updates and is stretched
to the current surface until a new image size is accepted; it cannot remain
stuck on a bright flash while resize recovery is pending.

## Shared authority

`StormEvent` creates one `DipoleDischarge`, then supplies its graph and two
`MappingPulse`s to both `MappedThunder` and `PreparedLightning`. The fixture
uses 30 kA and 18 kA pulses, with a 40 ms restrike offset. Render refinement
remains separate from electrical topology and acoustic source identity.

`StormHost` owns one `VisualFrame`, `AudioHost`, exposure cursor and accepted
scene key. The visual owner stages a proposal, validates all camera packets and
resource admission, records due work, submits it immediately, and only then
publishes the accepted camera/snapshot. Acoustic listener updates use those
accepted Q12 ticks and that same immutable CPU snapshot. A rejected proposal
cannot move only the sound listener or switch only the acoustic geometry.

The exact listener origin splits signed local ticks with Euclidean division
and remainder before adding the integer world anchor. No large global floating
position is converted back into a voxel coordinate. Camera orientation supplies
the same listener right vector.

The event scheduler first rounds a future simulation timestamp upward, then
asks the actual `DeviceClockEpoch` for its device frame. Both media retain that
returned address. The visual cursor subtracts it from the voice's observed
rendered sample counter before converting elapsed frames to integer
microseconds. No independent visual `Instant` decides pulse timing.

This synchronizes **rendered samples**. Hardware buffering, DAC presentation
latency, display scanout and clock drift are not measured or compensated.

## Exposure preparation and wake rules

Pulse quadrature runs on the shared Background pool before the frame loop.
`ExposureBank` stores cumulative physical-edge energy on a 100 microsecond
grid, beginning at the first pulse onset and ending at the final finite pulse
support. The bank admits at most 8 MiB, including simultaneous preparation
scratch. Runtime exposure performs bounded table lookup and interpolation,
with no quadrature or heap allocation.

Full bins retain their numerical integrated energy. Linear interpolation can
redistribute energy **within one 100 microsecond bin**. It is an explicit
presentation approximation, not exact sub-bin current sampling. Beginning the
table at the first onset prevents light appearing before that onset. Tests
compare full bins, actual 60 Hz intervals, and sub-bin error against direct
numerical quadrature.

Exposure is transactional: stage from a sample-clock observation, submit the
image, then commit its cursor. Rejected proposals do not consume time.
Nonadvancing clocks reconstruct the last accepted interval without querying
current pulses. Reset/rate mismatch and unscheduled intervals produce zero.

Hidden windows perform no image work. On resume, or after a gap above 250 ms,
the host discards old exposure time and retains at most the most recent 1/60 s.
It reports skipped device frames instead of replaying a stale flash. Whether
the accepted image still contains light is tracked separately from proposal
scratch, so a failed or hidden proposal cannot suppress the final zero clear.

The window polls active sound ownership at 20 Hz after the visual pulse support
ends. It requests image redraws for due light, input or surface recovery, and
sleeps once the event has retired and inputs are unchanged. The service timer
uses a retained deadline so frequent input cannot keep postponing it.

## Visual ownership and budgets

| Resource or work | Admission / invalidation |
|---|---|
| Internal image | 1–320 × 1–240; at most 76,800 pixels |
| Linear segment work | At most 64 Mi pixel/segment visits per composite |
| Accepted/staging camera packets | Two fixed maximum-capacity vectors, 7,372,800 logical bytes total |
| Camera, FOV, range or work change | Refill retained staging; reuse the lightning pass and retrace |
| Internal dimensions or snapshot change | Stage a replacement pass; replace only after successful submission |
| Surface format | Recreate direct-color presentation only |
| Exposure change | Reuse existing exact visibility and paired surface points |
| Unchanged headless frame | Return cached work classification without an encoder/submission |
| Explicit capture | Read the same owner's composite, material, status, hits, points and accepted rays |

The direct presenter uses the existing color-only entries in `cm_present.wgsl`.
It preserves lightning over known air. The material/status presenter would
replace those pixels, so it is not used for this already-composited image.
Unknown and budget-limited pixels retain their original image and status
contract. The underlying lightning shader is unchanged in this checkpoint.

All uploads are submitted before another upload reuses that owner. Admission
failures retain the last usable frame. A recording failure is fatal for the
owner because cached metadata could refer to an unsubmitted encoder.

The 191-edge fixture refines to 764 segments. The current shader still scans
58,675,200 pixel/segment pairs for a nonzero 320×240 exposure. Caching avoids
repeating that scan for unchanged energy, but does not make it a tiled or RTX
implementation.

## Audio ownership and material updates

One prepared-stereo voice admits one event, eight commands, a 16 MiB total
voice budget and 256-frame callback scratch. A three-source B bank is prepared
at the actual supported output rate before the frame loop. Manual capture uses
the same Kira mixer and voice as hardware mode.

Space is admitted only after the previous event's owner has returned and been
reclaimed by control polling. Each successful replay has a new monotonically
increasing ID and future origin. A completed schedule remains available long
enough to clear its final visual interval. Runtime rate/revision changes pause
this example and require explicit restart; they never replay the prior strike.

Changed accepted listener or complete query identity triggers material updates
at no more than 20 Hz. Each update permits 64 paths, 262,144 total charged probes
and 4,096 probes per path. A fixed 64-entry cache keys both exact endpoints and
scene/snapshot/registry/profile identity. Unchanged inputs perform no new
queries. Wall/open/unavailable snapshots have distinct owner identities even
where revision numbers coincide.

Unknown geometry, unbound materials and exhausted budgets yield explicit
zero-pressure targets for affected components, with the first typed reason
retained in status. Initially unavailable components start at zero gain, so no
dry sound leaks during the first 50 ms ramp. They keep their source identity
and cursor; when geometry becomes known, sound resumes at the current cursor
without replaying its attack. Later updates ramp over 50 ms. Started sources
are not restarted or resampled by camera motion.

Queries currently run as bounded main/control-thread work. Neither snapshots
nor queries enter the audio callback, and ordinary polls allocate nothing. An
asynchronous worker lane is still needed to isolate worst-case traversal time
from the live frame thread. `tree_probes` includes conservative allowance
charges for incomplete paths, not only successful tree visits.

## Sequential acceptance capture

The 14-second seed-7 script advances one actual 800-frame Kira block, samples
its resulting cursor, submits one image through `StormHost`, then reads that
owner's presented texture. Each image integrates the same sample interval as
its corresponding PCM block. Acoustic changes from the newly accepted camera
or scene affect subsequent blocks and retain the explicit 50 ms parameter ramp.
The CSV's target-path counts describe targets observed at the block end, not
the PCM block already rendered. The 20 Hz control cadence can add up to about
50 ms before publication, followed by the parameter ramp. The shared event
origin and exposure interval remain exactly sample-clock addressed.

The script moves the camera at 1–2.5 s, shows a wall at 2.5–5 s, makes geometry
unavailable at 3–3.5 s, restores the original camera/scene at 5 s, and requests a
second event at 7 s. The second event receives its own 500 ms scheduling lead.
The first half-second of event-relative replay occurs under the same camera
and scene as the first strike and is checked for identical PCM.

Outputs are raw sequential RGBA, a PCM24 stereo WAV, frame/timing CSV, graph
CSV, selected PNGs and a JSON report. The WAV uses one constant gain for the
entire sequence. Neither wall nor unavailable intervals are normalized
independently. Native B source information remains 22.05 kHz/PCM16-equivalent;
48 kHz/PCM24 delivery does not claim new source precision.

The independent Python checker decodes PCM, checks sample/video addresses,
causal onset, finite pulse support, exact baseline and replay images, replay
PCM, unavailable-path silence, complete tails and owner retirement. Selected
images also compare every GPU hit and surface point with CPU authority. Offline
capture deliberately allocates output/readback buffers and blocks for evidence;
those operations do not occur in ordinary window frames.

## Validation and remaining acceptance

Run the complete repository gate and release build. The example's ordinary
tests cover clock arithmetic, cache/ownership/replay, rate changes, exact Q12
origins, exposure transactions/allocation, image admission and invalidation.
Its ignored software-Vulkan test exercises direct presentation, air emission,
camera changes, resize, snapshot replacement, rejected proposals and unknown
pixels through the same retained owner.

```sh
scripts/check.sh
cargo build --release --locked
cargo test --locked -p lithium-render --example cm_storm_viewer
cargo test --locked -p lithium-render --example cm_storm_viewer -- --ignored --nocapture --test-threads=1
```

The current execution results and exact source checkpoint belong to the
[session handoff](../atmosphere-next-steps.md). Software Vulkan does not establish
RTX performance; a headless capture does not exercise a physical window,
mouse, Windows audio device or DAC. No new listening verdict is claimed.

Next implementation work is channel direction/voxel attachment, bounded visual
segment culling, asynchronous acoustic queries, cloud emission/occlusion and
target-device acceptance. The CPU field/current oracle and B source remain the
reference while those tiers are added.
