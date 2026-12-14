# Interactive centimetre viewer

Run from the repository root with a desktop and exclusive graphics access.

```sh
cargo run --release --locked -p lithium-render --example cm_viewer
```

The window opens on a 160 cm frame, 1, 2 and 4 cm bars and a
200×200×8 cm base. Try **T** twice and watch the green bar disappear
and return. Press **V** to see unlit materials, **L** to switch on
directional light and **P** to try a second palette. Press **M** twice
to show and clear the yellow unknown-data checker. Press **B** for orange
probe-exhaustion stripes. The title shows the mode, palette, internal resolution, range,
capture state, geometry and probe allowance. The console reports the
adapter, driver, surface format and whether `SHADER_INT64` is enabled.

To try [indexed materials](#indexed-materials) on Windows, run the
following from PowerShell. The window still starts in diagnostics.
Press **V** to enter material mode and **P** to change the palette.
Omit `-- --indexed` to use the default material output.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --release --locked -p lithium-render --example cm_viewer -- --indexed
```

| Input | Action |
|---|---|
| W / S, A / D | Forward / back and strafe along the horizontal plane |
| E / Q | Rise / descend |
| Arrow keys | Look without mouse capture |
| Left click, then mouse movement | Capture and look. Escape releases the cursor. Losing focus clears keys, mouse deltas and capture |
| `=` / `-` | Narrow / widen horizontal FOV between 25° and 120° |
| `[` / `]` | Shorten / lengthen finite range by 50 cm within 60–1,010 cm, subject to containment |
| R | Reset camera, FOV and range. Geometry, palette, lighting and diagnostic switches stay as selected |
| T | Remove / restore the 4 cm bar. While missing data is selected, the choice applies when returning to known data |
| M | Switch between the edited world and its pre-materialization snapshot, with all eight roots unknown |
| B | Switch between 8,192 and one root/child probe per ray |
| V | Switch between diagnostic colors (startup) and registry-checked materials. The first material view is unlit |
| L | In material mode, toggle directional lighting. V preserves this choice while showing diagnostics |
| P | Select palette 1 or 2. Both modes remember the same selection |
| F5 | Drop and recreate the surface while retaining the GPU image |
| Close window | Exit |

## Camera and rejection

The camera starts at local (435.125, 605.25, 345.5) cm, looking toward
(560, 525, 560) cm with 102° horizontal FOV and 410 cm range. The window
covers [0, 1024) cm on each axis. Movement is normalized at 100 cm/s,
with at most 50 ms of keyboard input per update. Each step rounds its
displacement to integer 1/4096 cm ticks. Only those ticks accumulate.
Euclidean division and remainder provide the integer cell offset and
fraction for `RayOrigin`. The lens supplies orientation and FOV.

The [perspective producer](1cm-perspective.md) checks **every emitted
segment** before any upload. The origin must be inside the window and
the excluded endpoint may touch the boundary. A proposal can fail even
when the corner rays fit. A rejected proposal releases held input,
reports the error in the title and console, and presents the previous
image, stretched to the current surface if necessary. If a resize makes
the rays too long, press **[** repeatedly. Each press shortens the smaller
of the selected range and the failed resize range by 50 cm, down to 60 cm.
A rejected range increase rolls back even when submitted with a resize.
The title shows the rejected range. Exposing the window
keeps the retained image without retrying the resize. Restore the old
dimensions or press **R** to cancel the retry. The viewer never clips
an individual ray.

## Update and ownership

| Change | Work in the next submitted frame |
|---|---|
| Pose, FOV, internal dimensions, range, allowance or export window | Regenerate into retained CPU scratch, upload once, trace, convert and present. A window change also replaces the upload |
| Known geometry or missing-data switch, same window | Rebind an immutable upload and retrace the existing GPU packets, convert and present |
| V alone | Reuse hits. On first material use allocate material resources. Reconstruct points only for a trace without current points. Refresh the selected image only if stale |
| L alone | Select the other material presentation pipeline and draw the retained material output. Each pipeline is created on first use |
| P alone | Update the selected output and present. Reuse existing hits and any current points |
| Expose or surface replacement alone | Present the retained image |
| Idle | Wait for input or a window event |

The checked fixture uses revision-checked `TreeWorld::fill_box` edits over
[578,582) × [492,628) × [480,484) cm. The owner retains its accepted
snapshot while staging a proposed absolute state. `SnapshotGpu::with_snapshot`
shares the creating device's layouts and compiled pipelines and allocates a
distinct immutable storage buffer for every replacement. The exact
buffer identifies the upload even if metadata matches.

A single owner records and submits a batch before another proposal can
write it. `Queue::write_buffer` is ordered before the next submission.
The latest receipt identifies recorded input only. It neither signals
completion nor saves overwritten results. No ordinary frame maps a
buffer or waits for device completion. See [GPU frame ownership and
diagnostic status codes](1cm-gpu-frame.md).

Both modes share a single `CmImageBatch`. A trace invalidates both
images. Only the selected one is refreshed. The two unlit tables come
from the [material preview](1cm-materials.md) and retain the fixture's
full registry key. A mismatch rejects the proposal before edits or
resizing. Switching mode never requires a second trace.

The fullscreen triangle samples the nearest texel with row zero at the
top. Diagnostics read `CmDiagnostic::color_view()` alone. The default
material path reads separate status and color textures at the same coordinates.
Unlit hits keep their RGBA, including zero alpha. Misses use the dark backdrop.
Pending, budget, invalid ray, invalid snapshot and malformed records keep
their diagnostic patterns. These overlays leave the raw material textures
unchanged. RGB bytes are display-encoded. The
preferred UNORM surface takes them directly. For sRGB or linear float
targets the shader decodes RGB with the inverse sRGB curve. An sRGB
attachment re-encodes it on store. Alpha passes through unchanged.
The status bits and 48-byte hits retain all hit, miss,
pending, budget, invalid-ray and invalid-snapshot distinctions.

## Indexed materials

`--indexed` selects deferred palette lookup for the lifetime of the
viewer. On first use of materials, it allocates one R32Uint texture
and a 256-entry GPU palette. The same hit and surface checks apply
as for [raw materials](1cm-materials.md). Bits 0–16 hold the status
and face flags. Bits 17–24 hold the material ID for a valid hit and
zero otherwise. The remaining bits are zero.

For each displayed pixel the presenter selects the nearest internal
texel, separates the flags for lighting and looks up RGBA only for a
valid hit. Invalid IDs display the malformed pattern. Both paths use
the same overlays, lighting and color transfer. The viewer keeps only
the selected material representation alongside diagnostics.

Pressing **P** alone in indexed material mode updates the 1,024-byte
palette and redraws. The trace, points and index texture stay current.
Each palette write precedes its draw in queue order. If you edit the
scene in diagnostics, the next material view reconstructs points and
refreshes the indices from the latest trace.

## Directional lighting

Press V, then L. The top of the base and the front and side faces of
the bars have different brightness. Press L again to see the original
material colors. The title shows the current mode and the next L action.

The viewer reads the signed entry face from the material status word.
The light points toward (−2, 3, −1) in world space. A single-face hit
gets 25% ambient plus up to 75% diffuse light. The viewer computes one
gain per outward axis at pipeline creation and applies it in linear RGB.
See the [formula and color transfer](systems/traversal-math.md).

An initial hit inside an occupied cell has no entry face. Edge and
corner ties have several. Both keep the unlit color. Alpha, including
zero, passes through unchanged. Misses, missing data, probe exhaustion
and errors keep the same source-coordinate patterns. The material
textures remain unlit, so a light toggle adds no trace, point
reconstruction, color resolve or texture upload.

The shaded draw operates at the physical surface resolution. It adds
one cached pipeline and binding when both material styles have been
used. Each is rebound after a resize and recreated if the surface format
changes. There is no extra per-pixel allocation. The light is fixed.
The viewer does not trace shadows or accumulate illumination over time.

## Limits and recovery

- The initial window is 960×720 physical pixels. Divide both physical
  dimensions by the larger of 3, width/480 and height/360, round and
  keep at least one sample per axis. At most 172,800 rays are active.
  Device texture, buffer, storage-binding and dispatch limits also apply.
- Zero size and explicit occlusion pause rendering. Physical surfaces
  above the device dimension limit or 16,777,216 pixels pause until resized.
  Resizes and DPI changes query the actual inner size. Acquisition timeouts
  and transient occlusion retry after 100 ms. Outdated surfaces reconfigure,
  suboptimal images present before reconfiguration, and lost surfaces
  recreate on the same adapter. The example does not recover device loss,
  allocation failure or an incompatible replacement adapter.
- CPU scratch grows only as required. For capacity C and active pixels N,
  allow 48C host packet bytes plus two fixture tables and the active
  material table when allocated. Logical GPU storage starts at
  `96C + 8N + 1,024` bytes. First use of V adds `32C + 8N + 1,024`
  bytes by default or `32C + 4N + 1,024` with `--indexed`. The difference
  is four bytes per internal pixel, or 300 KiB at the initial 320×240
  and 675 KiB at the 480×360 cap. Material resources stay allocated on
  return to diagnostics. Growth rebinds the hit and point inputs. Shrink keeps
  capacity. Any shape change replaces both active and hidden targets
  and presentation bindings and requires a fresh packet upload.
- Snapshot export allows eight roots, 256 branches, 4,096 child references,
  1,024 leaves and 128 KiB of leaf payload. Packed words have an independent
  256 KiB limit. Driver overhead, swapchain, upload staging, CPU tree and
  old resources held by queued submissions are additional.
- This is an isolated fixture viewer. The main application remains at
  16 cells per metre. Legacy lighting reconstructs different directions.
  The [surface pass](1cm-surface.md) uses native Int64 when enabled and
  the compatibility shader otherwise. Material textures from content
  packs, streaming and persistence are outside this example.

## Verification

```sh
cargo test --locked -p lithium-render --example cm_viewer
# In the isolated CPU Vulkan environment from docs/1cm-gpu-snapshot.md
cargo test --locked -p lithium-render --example cm_viewer -- --ignored --nocapture --test-threads=1
# Require native Int64 on a capable isolated CPU Vulkan device
LITHIUM_CM_TEST_INT64=1 cargo test --locked -p lithium-render --example cm_viewer unlit_viewer -- --ignored --nocapture --test-threads=1
LITHIUM_CM_TEST_INT64=1 cargo test --locked -p lithium-render --example cm_viewer indexed_viewer -- --ignored --nocapture --test-threads=1
# Separately, on an otherwise idle test system
cargo test --locked --release -p lithium-render --example cm_viewer measure_serial_camera_updates -- --ignored --nocapture --test-threads=1
```

The presentation tests cover all 27 combinations of entry signs, two
malformed cases, non-hit statuses and the two material styles. The
directional reference compares single-face RGB against independent
double-precision sRGB math within one byte step. All alpha, unlit
color, diagnostic overlays and raw material textures require exact
agreement. The native repeat exercises both styles on the same trace.
The indexed viewer test compares the presented bytes with the default
path on UNORM and sRGB targets at native size and when upscaled. It
also checks the packed words and queued palette changes.

For a separate offscreen comparison of both paths, see the
[palette benchmark](1cm-palette-bench.md). Use `--bench-palette` alone
in a release build with an isolated CPU Vulkan driver.

For the window check, switch V, L and P, toggle the bar, then compare
M and B in both lighting states. Resize while diagnostics are active.
Switch back to materials, recreate the surface with F5, then check
that L restores the previous unlit view with the same palette and pose.

The release measurement alternates a 1 cm horizontal displacement, generates
320×240 packets, traces, converts and presents to a 960×720 offscreen UNORM
target. It measures wall time through a deliberate completion wait on each
submission, excluding surface acquisition and desktop presentation. It
reports the mean and nearest-rank p99 of 100 samples after ten warmups.

This example exercises G-04, G-07 and R-01 and the CPU authority boundary
in proposed ADR 004. The R4 benchmark and runtime migration gates remain
open. The [session handoff](1cm-next-steps.md) links executed evidence.
