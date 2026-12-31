# Interactive 1 cm showcase

Run from the repository root with a Vulkan adapter supporting
`SHADER_INT64` and exclusive access to the GPU.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build\b06-windows-target'
cargo run --locked --release -p lithium-render --example cm_showcase
```

The window opens on B06. Press **X** to split the building into two
coloured wings and **X** again to rejoin them. **G** drills a 1 cm²
bore. **J** moves the camera 12 cm in front of it. Press **G** again
to close it and **R** to return to the original viewpoint.

Add `--direct` to use the compact camera buffer directly in traversal
and point reconstruction. The default still expands the rays on the
GPU. At 1440p the direct path saves 168.75 MiB plus 16 bytes of device
storage. Both modes use the same camera and editing controls.

## Native resolution

To open at the monitor's physical resolution on a 16:9 display, pick
the matching preset. These commands also accept `--scene 5` or any
other scene key.

```powershell
cargo run --locked --release -p lithium-render --example cm_showcase -- --fullscreen --resolution 1080p
cargo run --locked --release -p lithium-render --example cm_showcase -- --fullscreen --resolution 1440p
```

**F11** switches between windowed and borderless fullscreen on the
current display. The monitor mode stays unchanged. **I** selects a
limit. From the default 360p preset, press it three times for 1080p or
four times for 1440p. The HUD shows the preset and actual ray grid
separately. For example, `I 1440p   2560 x 1440` means one ray for
every physical pixel on a 2560 × 1440 display.

The renderer preserves aspect ratio and never exceeds the client
area. A maximized window may lose pixels to its title bar or taskbar.
On a larger display, omit `--fullscreen` to request an exact window
size. `--resolution` accepts preset names or dimensions such as
`1920x1080` and `2560x1440`. The initial window without a preset stays
1280 × 800. Frame cost can rise sharply as the pixel count increases.

The [preset limits](../crates/lithium-render/examples/cm_showcase/resolution.rs)
require 99,532,800 bytes for the hit buffer at 1080p and 176,947,200
at 1440p. A device limited to 128 MiB per binding cycles through 1080p
and skips 1440p. Requesting 1440p explicitly on that device returns
an error. The packed scene budget stays at 128 MiB on both paths.

## Scenes

Click the top-left panel or press **Tab** to open the scene picker.
Click a row, press its shortcut or start directly with a key such as
`cargo run --locked --release -p lithium-render --example cm_showcase -- --scene 5`.

| Key | Scene | What to try |
|---|---|---|
| 1 | [B01](1cm-b01.md) layered plane | **O** cycles 50 m, 10 m and 2 m orbit positions. Look over the edge to see all three layers. |
| 2 | [B03](1cm-b03.md) tree | Approach the perforated centimetre leaf sheets. |
| 3 | B03 forest | Fly between 256 repeated trees across a 64 m footprint. |
| 4 | [B04](1cm-b04.md) building | Inspect window frames, masonry and coloured bands. |
| 5 | B04 city | Fly between the eight blocks. |
| 6 | [B05](1cm-b05.md) checkerboard | Compare the lit view with probe counts. |
| 7 | B05 sparse band | Inspect isolated cells in a 64 cm band. |
| 8 | B05 random slab | Inspect the first verified 128 cm layer of the seeded region. The full random buffer exceeds the default 128 MiB binding limit. |
| 9 | [B06](1cm-b06.md) destruction | Split, rejoin, drill and repair a 20 × 10 × 8 m building. |
| 0 | B09 world-edge plane | Compare the same local camera and orbit positions with scene 1. |
| F | [Frame and bars](1cm-viewer.md) | Compare 1, 2 and 4 cm bars. |

## Controls

| Input | Action |
|---|---|
| Click in the view, mouse, Esc | Capture, look and release. The first click captures without editing. Focus loss also releases. |
| WASD, Q / E, Shift | Fly horizontally, descend / rise, boost speed by 3×. Arrow keys look without capture. |
| Minus / equals, R | Widen / narrow the horizontal FOV. Reset the camera with R. |
| Left / right / middle click while captured | Remove a cube, place against the hit face, or sample a material. |
| Wheel or [ and ] | Choose a 1, 3, 9, 17, 33 or 65 cm cube. |
| Z, Backspace | Undo the last edit or reset the active scene. |
| G, J, X, C in B06 | Toggle the drill, inspect the bore, toggle the partition and toggle colour highlighting of the split in shaded mode. |
| V or top-right panel | Cycle shaded, albedo, entry normals and probe heat map. Cool to hot indicates increasing work, including rays through air. |
| L, H | Switch between shaded and unlit. Hide or restore the controls and crosshair. |
| I | Cycle through 360p, 540p, 720p, 1080p, 1440p when supported, 180p and 270p. |
| F2 | Show or hide sampled CPU timings and the ray upload size. Fly to see fresh packets, edit to retrace or switch display modes to reuse the image. |
| F11 | Toggle borderless fullscreen and release mouse capture. |
| F5, close window | Recreate the surface, or exit. |

The [camera](../crates/lithium-render/examples/cm_showcase/camera.rs)
flies freely through solids and stops at the scene window boundary.
Every pixel gets an explicit distance to that boundary before
[Q12 quantization](systems/traversal-math.md). The interactive orbit
presets use the first B01 azimuth and an angle camera. The B01
benchmark retains its rational lens and fixed finite ray range.

## Editing and drawing

The [generators](../crates/lithium-render/examples/cm_showcase/scenes.rs)
build the benchmark geometry at its original coordinates. Some scenes
add known-air roots around it to allow exterior views. Every load
checks occupied volume and the initial eye cell. One worker prepares
a replacement world and compact export while the previous image
remains usable. Wait for the scene title to change before editing.

Each scene remembers up to 256 commands until exit. Switching back or
undoing rebuilds from the generator and the retained commands. The
CPU pick decodes the centre GPU ray and queries the current snapshot.
A placement sits flush against the first entering face in XYZ order.
A brush crossing the window boundary is rejected. New commands go
through revision-checked box fills. B06 rechecks six-face connectivity
after every scripted edit. Freehand work can create new boundaries,
so undo or reset those edits to re-enable the structural tools.
There is no gravity, collision, detached-body simulation or save file.

The [frame](../crates/lithium-render/examples/cm_showcase/frame.rs)
uploads one compact wide snapshot per accepted change. This is a
whole-window upload, separate from B06's per-region lookup benchmark.
Unchanged camera packets are reused on edits. Changing the view mode
or highlighting only redraws the presentation. Shaded mode adds face
lighting, screen-space contact shading, depth haze, a metre grid on
the plane and a masonry finish on B06. Albedo uses the registry-checked
material output. Presentation effects never enter geometry queries.

The HUD shows the packed scene buffer size and the recent interval
between redraws. Total device memory includes the [wide image
buffers](systems/traversal.md), the surface and UI resources.
Frame intervals include CPU work and presentation. GPU pass time
requires separate timestamp measurements.

**F2** adds a sample to the cached HUD. During sustained motion the
sample refreshes about twice per second. Changing the amount of ray
data or switching between a trace and a cached image refreshes it
immediately. The values cover packet generation, staging new packets
with trace recording, and finishing and submitting the command buffer.
Upload bytes include a 32-byte direct header or a 48-byte expansion
template and 16 bytes per
pixel. That is 14.06 MiB at 720p, 31.64 MiB at 1080p and 56.25 MiB
at 1440p. Only the expansion path stores a full packet per pixel.
The [wide buffers](1cm-wide-render.md#resources-and-ordering) still
need their original binding limits. A geometry edit can upload a new
scene while showing zero ray bytes. The interactive path requests no
timestamp features and waits for no readbacks.

## Camera motion benchmark

With the window closed and the GPU available, run the release binary
from PowerShell. Standard output contains CSV samples and standard
error contains the adapter, worker count and summary in milliseconds.

```powershell
& 'D:\Lithium-Build\cm_showcase.exe' --bench --scene all --hardware 'NVIDIA GeForce RTX 3070 Ti' > 'D:\Lithium-Build\camera.csv'
```

The [replay](../crates/lithium-render/examples/cm_showcase/bench.rs)
requires a named discrete Vulkan device with native Int64, encoder
timestamps and the 1440p binding limit. Select forest (`3`), city
(`5`), random slab (`8`), B06 (`9`, the default) or `all`.
Each of 720p, 1080p and
1440p uses eight warmup pairs followed by 100 pairs. Relative to
each home pose, pair `i` shifts X by `(i - 50) × 1.25` cm and
yaw by `(i - 50) × 0.001` radians. Each eye cell must be known air.
Expanded and direct images have independent storage, use the same
prepared CPU encoder and alternate first place. Each draw
emits a full image, submits it and waits for completion. Outside the
timed region, the replay checks every expanded GPU packet against
the direct GPU header and corresponding displacement after each pair.
Measured pairs 0, 50 and 99 also require identical hits, points,
material colours, status words and presented RGBA bytes. The benchmark
alone retains both images and staging buffers for both input formats.

| CSV metric | Interval |
|---|---|
| `rays` | CPU generation of compact displacements |
| `stage_trace` | CPU queue writes and recording expansion when needed and the trace dispatch |
| `submit` | CPU encoder finish and queue submission |
| `gpu_expand` | GPU packet expansion, zero for direct input |
| `gpu_trace` | GPU traversal |
| `gpu_resolve` | GPU surface reconstruction and registry-checked material lookup |
| `gpu_present` | GPU shaded draw into an offscreen texture |
| `wall` | Host start through completion, including transfers, encoding and waiting |

GPU timestamps bracket commands after queued uploads. The transfer
itself is included in wall time and has no separate GPU clock here.
Packet comparisons, image readback and timestamp resolution are outside
the intervals. The serial replay excludes window acquisition, HUD and
display sync. It cannot predict interactive FPS.

## Automated verification

Use one selector at a time. Software verification requires a Vulkan
CPU driver with native Int64. Hardware verification requires the named
discrete device. Each invocation writes PNGs into its output directory.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build\b06-windows-target'
cargo test --locked -p lithium-render --example cm_showcase
$exe = Join-Path $env:CARGO_TARGET_DIR 'release\examples\cm_showcase.exe'
& $exe --verify 'D:\Lithium-Build\showcase-rtx' --hardware 'NVIDIA GeForce RTX 3070 Ti'
& $exe --verify 'D:\Lithium-Build\showcase-software' --software
& $exe --verify-hd 'D:\Lithium-Build\hd-release-rtx' --hardware 'NVIDIA GeForce RTX 3070 Ti'
```

`--verify-hd` exercises B06 at 321 × 181, 1920 × 1080 and 2560 × 1440,
then shrinks back to the initial grid and compares exact hits and
image bytes. Hardware verification requires both HD sizes. Software
verification reports and skips 1440p only when the binding limit is
too small. Centre picks use the integer half of each image dimension.

The [capture path](../crates/lithium-render/examples/cm_showcase/verify.rs)
uses direct input in both verification modes. It checks resolved
hits, every surface point, material colour and status,
plus sampled exact CPU traversal at the reported probe budget and one
probe below. It exercises all scene switches, the orbit presets,
camera rejection and recovery, internal growth and shrink, the reticle,
all presentation modes, freehand removal and placement, the B06 script
and exact image restoration. It also checks trace reuse and the
expected upload size on each draw. Every recorded packet, including
retained packets after edits, must match the CPU exact adapter.

## Direct camera execution checkpoint

[Implementation bfd243b](https://github.com/Officialy/Lithium-Voxel-Engine/commit/bfd243bedfe47ef28c4eb41d44c88f5c0fae23e4)
on `hard-fork/1cm-foundation` has tree `b0660320d70d223d8c3f6e3c4039725a9ffe0566`.
The Windows release at `D:\Lithium-Build\cm_showcase.exe` matches Cargo,
SHA-256 `612742c6df287f3a076bdd05d91f80a343d4b2fea0bd72629dfe973b106a036e`.
The previous release is `cm_showcase-532f04b.exe`.

```powershell
& 'D:\Lithium-Build\cm_showcase.exe' --direct --scene 3 --fullscreen --resolution 1440p
```

The direct input occupies 58,982,432 bytes at 1440p, including the
header. The expanded camera uses 235,929,648 bytes across its delta,
template and packet buffers. The difference is reserved storage.
Both paths already send 16 bytes per pixel over the bus.

### Direct camera checks

- Windows and WSL release builds passed. The Windows showcase suite
  passed 39 tests and the `--lib direct` filter passed three. The
  initial Clippy run identified two constant chunk sizes. The corrected
  slice iteration passed strict Clippy. All 69 Metal translations passed.
- WSL llvmpipe (Mesa 25.2.8, LLVM 20.1.2) ran all three ignored
  `cm_gpu::gpu_tests::wide` tests with `LITHIUM_CM_TEST_INT64=1`.
  Coverage includes negative and padded displacements, wrong input
  formats, stale images, invalid counts, growth and exact hit bytes.
- `--verify` covered 11 scenes, 33 views, 1,775,657 pixels and 7,031
  CPU rays. `--verify-hd` covered 3 views, 2,189,802 pixels and 8,532
  CPU rays on software Vulkan. Its 128 MiB limit excluded 1440p.
  All 36 PNGs matched the previous WSL galleries byte for byte.
  A private 1080p Xvfb window with `--direct` exercised F2, motion,
  fullscreen restore, resolution cycling and B06 split and repair.
- Windows `scripts/check.sh` passed on a verified LF archive of the
  implementation tree. All 1,512 entries matched, including 22 links.
  Workspace tests passed 1,868 with 103 ignored, plus the built-in pack
  check. [Hosted CI](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/53002702703)
  passed 72 standalone and 1,870 workspace tests with 103 ignored,
  the pack check, software Vulkan suite and 69 Metal translations.
  All 38 showcase result lines matched WSL. No native Windows
  interaction, mixed-DPI window move or Apple GPU runtime was tested.

- The RTX 3070 Ti ran the same 33 views plus the four HD views
  (5,876,202 HD pixels and 22,879 HD CPU rays). The 37 PNGs in
  `direct-rtx` and `direct-hd-rtx` matched `compact-rtx` and
  `compact-hd-rtx` by SHA-256, including native 1440p.

### Direct camera timing

Two runs of the [motion benchmark](#camera-motion-benchmark) with
`--scene all` used Windows Vulkan, GeForce RTX 3070 Ti, NVIDIA 621.47,
native Int64 and 24 Rayon workers. Preflight deferred GPU work during
another compute job. Desktop applications stayed open. Graphics clocks
varied from 660 to 1,950 MHz in samples above 25% utilization. The raw
data are `direct-first.csv` and `direct-repeat.csv` in `D:\Lithium-Build`.

Both runs passed all comparisons. Including warmups, 2,592 pairs
checked 5,772,902,400 ray inputs. The 72 representative image pairs
matched across hits, points, material colours, status and final RGBA.
The tables pool 200 measured draws per variant per row. Times are
mean / nearest-rank p99 in milliseconds. A win means the direct draw
finished sooner than its paired reference. These are serial offscreen
completion times. The desktop was active and clocks were unlocked.

| Scene and grid | Expanded wall | Direct wall | Direct wins / 200 | GPU expansion | Expanded trace | Direct trace |
|---|---:|---:|---:|---:|---:|---:|
| Forest 720p | 31.16 / 45.65 | 31.02 / 63.82 | 108 | 0.22 / 0.23 | 20.92 / 35.59 | 21.04 / 54.97 |
| Forest 1080p | 59.76 / 70.51 | 61.75 / 91.25 | 69 | 0.49 / 0.70 | 40.54 / 51.34 | 43.34 / 73.40 |
| Forest 1440p | 101.10 / 131.68 | 102.74 / 131.46 | 67 | 0.86 / 1.07 | 67.56 / 95.57 | 70.08 / 96.60 |
| City 720p | 16.30 / 18.75 | 16.42 / 19.69 | 95 | 0.22 / 0.22 | 6.91 / 8.26 | 7.23 / 9.02 |
| City 1080p | 34.57 / 39.23 | 34.54 / 38.85 | 110 | 0.49 / 0.92 | 14.36 / 16.02 | 15.08 / 17.13 |
| City 1440p | 58.73 / 69.13 | 58.48 / 63.99 | 103 | 0.87 / 1.30 | 24.48 / 30.19 | 25.37 / 28.34 |
| Random slab 720p | 12.02 / 13.21 | 11.68 / 13.35 | 166 | 0.35 / 0.69 | 0.87 / 1.09 | 0.94 / 2.18 |
| Random slab 1080p | 25.02 / 28.62 | 23.51 / 27.45 | 187 | 1.18 / 2.33 | 2.95 / 4.84 | 2.97 / 4.73 |
| Random slab 1440p | 40.91 / 53.30 | 38.19 / 42.37 | 195 | 2.18 / 3.45 | 5.41 / 7.05 | 5.59 / 7.14 |
| B06 720p | 13.32 / 16.30 | 13.10 / 17.62 | 145 | 0.30 / 0.42 | 3.66 / 6.27 | 3.79 / 6.92 |
| B06 1080p | 27.24 / 33.32 | 26.52 / 31.06 | 144 | 0.58 / 1.09 | 6.80 / 8.62 | 7.04 / 8.73 |
| B06 1440p | 42.28 / 51.54 | 41.44 / 46.48 | 145 | 0.91 / 1.52 | 10.36 / 11.99 | 10.77 / 12.83 |

Staging includes queue writes and command recording. Resolve includes
GPU point reconstruction and material lookup. Neither path changes the
CPU choice of displacement.

| Scene and grid | Expanded staging | Direct staging | Expanded resolve | Direct resolve |
|---|---:|---:|---:|---:|
| Forest 720p | 4.62 / 6.98 | 4.68 / 6.87 | 0.34 / 0.35 | 0.28 / 0.29 |
| Forest 1080p | 10.80 / 13.01 | 10.76 / 12.25 | 0.77 / 1.19 | 0.65 / 0.88 |
| Forest 1440p | 20.31 / 24.52 | 20.33 / 26.62 | 1.38 / 1.93 | 1.14 / 1.73 |
| City 720p | 4.93 / 5.77 | 4.95 / 5.93 | 0.35 / 0.51 | 0.30 / 0.51 |
| City 1080p | 11.89 / 14.62 | 11.76 / 14.36 | 0.76 / 1.01 | 0.65 / 1.06 |
| City 1440p | 20.57 / 25.13 | 20.13 / 25.34 | 1.35 / 1.93 | 1.15 / 1.74 |
| Random slab 720p | 3.99 / 6.82 | 4.08 / 7.00 | 0.53 / 0.62 | 0.46 / 0.76 |
| Random slab 1080p | 11.88 / 15.24 | 11.93 / 14.75 | 1.43 / 2.63 | 1.16 / 2.00 |
| Random slab 1440p | 18.82 / 22.11 | 18.72 / 21.22 | 2.41 / 3.63 | 2.03 / 3.22 |
| B06 720p | 4.98 / 5.92 | 4.93 / 6.29 | 0.40 / 0.80 | 0.34 / 0.57 |
| B06 1080p | 12.03 / 14.71 | 12.01 / 14.62 | 0.78 / 1.29 | 0.67 / 1.75 |
| B06 1440p | 18.18 / 21.29 | 18.21 / 21.13 | 1.23 / 1.84 | 1.03 / 1.67 |

Direct input won 1,534 of 2,400 measured pairs. Only the random slab
and B06 at 1080p and 1440p improved both mean and p99 in **each** run.
At 1440p on the slab, removing 2.18 ms of expansion cost 0.18 ms
of extra mean traversal. In the 1080p forest, removing 0.49 ms of
expansion came with 2.80 ms more traversal. The city mean changed
direction between runs at every size. Keep direct input opt-in.
Profile traversal before changing the default.

While the RTX was occupied, a disposable WSL build restricted the
replay to llvmpipe and omitted unsupported 1440p. The forest passed
at 720p and 1080p and the city at 720p. Their expanded / direct mean
wall times were 3,137 / 2,996, 6,978 / 6,767 and 1,080 / 1,141 ms
respectively. That extra replay was stopped during the 1080p city
case to isolate the RTX runs. No software timings enter the tables.

## Compact upload execution checkpoint

[Implementation 532f04b](https://github.com/Officialy/Lithium-Voxel-Engine/commit/532f04b585c6e78c655c3d8107aded20064eeb4a)
on `hard-fork/1cm-foundation` has tree `8552c0687d0d8752558b63a0d0ed63932773b2f9`.
The Windows release copy at `D:\Lithium-Build\cm_showcase.exe` matches
the Cargo binary, SHA-256
`7a7535a74cd1f873072887dbf6836bdfe7ea0ec9c4aa7073d6e1a6d2a7202da6`.
The previous build is `cm_showcase-dacf177.exe`.

The [Mote frame renderer](https://github.com/3merillon/mote/blob/main/src/gpu/frame.ts#L345-L400)
packs a shared eye and view basis into frame uniforms. The transferable
idea here is to send shared inputs once. Lithium still owns exact
centimetre geometry and rounds signed displacements on the host.
No Mote code, assets or dependencies were imported.

### Measured upload cost

Two runs of `--bench --hardware 'NVIDIA GeForce RTX 3070 Ti'` used
Windows Vulkan, NVIDIA 621.47, native Int64, 24 Rayon workers and
the same B06 release binary. Other 3D activity deferred several
attempts. Preflight found no competing compute test when the runs
started. Desktop applications including NVIDIA Broadcast remained
active. Clocks were variable. Raw samples are in `compact.csv` and
`compact-repeat.csv` under `D:\Lithium-Build`. Each has 600 timed
frames across three resolutions. The [system budget](systems/traversal.md)
records mean and p99 per stage.

| Grid | Full bytes | Compact bytes | Mean wall reduction, runs 1 and 2 |
|---|---:|---:|---:|
| 1280 × 720 | 44,236,800 | 14,745,648 | 39.8%, 35.9% |
| 1920 × 1080 | 99,532,800 | 33,177,648 | 39.7%, 38.7% |
| 2560 × 1440 | 176,947,200 | 58,982,448 | 46.5%, 46.9% |

Every measured pair favoured compact upload. All expanded packet
comparisons and the six final RGBA pairs matched. At 1440p, expansion
averaged 0.67 and 1.56 ms, with GPU traversal around 19–21 ms.
The host stores fewer bytes, but the extra displacement buffer costs
56.25 MiB of GPU storage at that size. This keeps the original wide
bindings and therefore the original 1440p device limit.

### Compact regression checks

Both release builds ran `--verify` on 11 scenes and 33 views, checking
1,775,657 pixels and 7,031 CPU reference rays per platform. The RTX
`--verify-hd` run covered 5,876,202 pixels and 22,879 samples in four
views. WSL llvmpipe Mesa 25.2.8 covered 2,189,802 pixels and 8,532
samples in three views. Its 128 MiB binding limit excluded 1440p.
GPU packet readbacks matched the CPU exact adapter on every view,
including after edits and resize. All 37 RTX and 36 software PNGs
matched the corresponding full-upload captures by SHA-256.

In the private Xvfb window, **F2** showed 31.64 MiB on movement at
1920 × 1080. F11 restored 1280 × 800 and returned to fullscreen.
The initial, fullscreen-restored, resolution-cycled and repaired B06
captures with the HUD hidden all matched SHA-256
`6b65ddafd4d52f1f99200616a1ca7d590cddde056e5e8f3243e57f7b61e97725`.
The split view differed. The general interval label can show idle
for redraw gaps over 250 ms even when F2 reports new rays.

### Compact repository checks

Windows `scripts/check.sh` passed uninterrupted on an LF archive of
the implementation tree. All 1,510 entries including 22 links matched
their Git blobs. With two build jobs, two Rayon workers and one test
thread, formatting, Clippy, 1,865 tests and the separate default
content pack check passed. No tests failed and 103 were ignored.
The earlier allocation failures concerned the preceding revision.
The focused shader layout test and 38 showcase tests also passed.

Both jobs in [run 52546075104](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/52546075104)
passed on `532f04b`. The logs contain the exact commit SHA.
Linux passed 1,867 workspace tests with 103 ignored, the default
pack check, 72 standalone tests and 67 Metal checks. Hosted llvmpipe
Mesa 26.2.4 matched all 38 local software result lines. The separate
software Vulkan wide material test exercised stale binding and length
rejection, invalidation, signed fractional displacements, ignored
padding lanes, packet byte equality and hit parity after shrink.

## Motion execution checkpoint

[Implementation dacf177](https://github.com/Officialy/Lithium-Voxel-Engine/commit/dacf177afb1d15609515aa7704d9c95f61010797)
on `hard-fork/1cm-foundation` has tree
`4afb5b1862c60fbb2a39c21a897d080399ade18a`. The Windows release
had SHA-256 `5987c5499b77c4df66927dcaefbc08520e5f1718f2bfdfbbd145f20255ef8c93`.
The previous executable was preserved as `cm_showcase-48be341.exe`.

The B06 release replay on a Windows RTX 3070 Ti, NVIDIA 621.47, Vulkan,
native Int64 and 24 Rayon workers compared the per-ray exact adapter
with the prepared encoder. The preflight found no competing GPU test.
Desktop applications were active. Clocks varied. These are serial
offscreen measurements. Each size used eight warmup and 100 measured
pairs with alternating order. Every packet matched, as did the final
RGBA pair at each size. The prepared encoder generated packets faster
in all 300 pairs. Wall time improved in 295. The [system budget](systems/traversal.md)
records mean and p99. At 1440p, staging and trace recording averaged
67.20 ms versus 20.18 ms for GPU traversal. The raw CSV and summary
are `motion.csv` and `motion-bench.log` under `D:\Lithium-Build`.

Both `--verify` runs covered 11 scenes, 33 views, 1,775,657 pixels and
7,031 CPU rays each. Windows `--verify-hd` covered four views,
5,876,202 pixels and 22,879 samples. WSL llvmpipe Mesa 25.2.8 covered
three views, 2,189,802 pixels and 8,532 samples. Its 128 MiB binding
limit excluded 1440p. All 37 RTX and 36 software PNGs matched prior
captures on the same platform by SHA-256. A private Xvfb window
showed **F2** with 94.92 MiB during 1080p motion and zero on reuse.
An initial capture differed after cycling. Repeating with longer waits
passed fullscreen restore, cycling and B06 repair. The HUD-free
images matched the prior 1080p capture. Native Windows interaction,
physical mixed-DPI transitions, driver loss and Apple GPUs were untested.

The standalone Rust, Python parser and Metal checks passed 72, 12 and
66 checks. After rustfmt fixed an import order, Windows passed format
and Clippy. Two single-threaded `scripts/check.sh` runs on the verified
LF archive hit memory limits in different simulation tests. All five
heat tests passed in isolation. The first run completed the water
library suite. Running the remaining harnesses from heat onward and
`cargo test --workspace --doc` completed all 78 distinct workspace
binaries and 11 doc suites across runs, 1,863 passed and 103 ignored.
The default pack test passed separately. Neither local run completed
uninterrupted. [Hosted CI](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/52134773209)
passed both jobs at this SHA, including the full script with 1,865
Linux passes and 103 ignored. All 38 hosted software result lines
matched WSL.

## HD execution checkpoint

[48be341](https://github.com/Officialy/Lithium-Voxel-Engine/commit/48be341f83f46c023a9d8be4194a4d565a4bb4a8)
on `hard-fork/1cm-foundation` produced the HD release. The verified
source tree is `2d9f9c3bf080b55ed38d24243b2e6b12af1c0390`. The checkpoint and
[handoff](1cm-next-steps.md) follow in a documentation-only commit.

### Native frame checks

Built `cargo build --locked --release -p lithium-render --example cm_showcase`
on Windows and WSL Ubuntu. The Windows release at
`D:\Lithium-Build\cm_showcase.exe` has SHA-256
`9881a8a1cfec6d4a7303d7ac7a949ded47712d5c1b561693c3d8ab3fe848fa5c`.
The previous executable was preserved as `cm_showcase-6e6021e.exe`.

| Vulkan adapter | B06 render size | Occupied pixels | Exact CPU reference rays |
|---|---|---|---|
| RTX 3070 Ti, NVIDIA 621.47 | 1920 × 1080 | 560,424 | 8,072 |
| RTX 3070 Ti, NVIDIA 621.47 | 2560 × 1440 | 996,319 | 14,347 |
| llvmpipe, Mesa 25.2.8, LLVM 20.1.2 | 1920 × 1080 | 560,424 | 8,072 |

The Windows `--verify-hd` run in `hd-checked-rtx` used native
`SHADER_INT64` and a 176,947,200-byte binding limit. Including the
small baseline before and after resizing, four views checked
5,876,202 pixels and 22,879 CPU rays. An availability check deferred
one run while another application was active. A later check cleared.
This was a correctness run on a desktop with background activity.
No interactive throughput measurement was made.

The initial software attempt correctly refused a 1440p binding above
the driver's 134,217,728-byte limit. The final software check records
the skip, verifies 1080p and shrinks back to 321 × 181. It checked
2,189,802 pixels and 8,532 CPU rays in `cm-unlit/hd-verified`.
The two 1080p images differed by at most one 8-bit level per channel.
Both runs retained CPU and GPU slot capacity on shrink, and restored
the starting hits and image bytes exactly.

### Window behaviour

A private 1920 × 1080 Xvfb window on llvmpipe started with
`--scene 9 --resolution 1080p --fullscreen`. The HUD reported
1920 × 1080. F11 released capture, restored the 1280 × 800 window
and returned to fullscreen on a second press. With the HUD hidden,
the initial, returned, fully cycled and repaired B06 images matched
byte for byte. Removing the partition changed the capture. The
Windows tests exercised the RTX offscreen. Interactive Windows
presentation, mixed-monitor DPI and a physical 1440p fullscreen
session remain open.

### Full verification

All 33 software-rendered regression PNGs matched the previous
showcase release byte for byte. The unchanged `--verify` check
covered 11 scenes, 1,775,657 pixels and 7,031 reference rays.
On Windows, `scripts/check.sh` ran on the LF archive verified against
all 1,506 tree entries, including 22 links. The workspace passed
1,856 tests with zero failures and 103 ignored, followed by a
successful default pack load. The standalone foundation had 72
passes, the B05 parser had 12 and Metal translation had 66.

Both jobs in [run 49912315151](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49912315151)
passed on the implementation commit. Hosted Linux passed 1,858
workspace tests with zero failures and 103 ignored, the default
pack check, 72 standalone tests and 66 Metal checks. Hosted llvmpipe
Mesa 26.2.4 matched all 34 `--verify` lines and all four `--verify-hd`
result lines, including the summaries. The hosted driver also
limited software verification to 1080p.

## Execution checkpoint

The tested source on `hard-fork/1cm-foundation` is
[6e6021e](https://github.com/Officialy/Lithium-Voxel-Engine/commit/6e6021e17fd872d48ab47dbd86d2b731679b6e88),
tree `5321eb45cad7c2262086f258101bc7353d86bd89`. This checkpoint and the
[handoff](1cm-next-steps.md) follow as a documentation-only change.

### Release and device checks

Built with `cargo build --locked --release -p lithium-render --example cm_showcase`
on Windows and WSL Ubuntu. Build products and logs are under
`D:\Lithium-Build`. The Windows copy saved as `cm_showcase-6e6021e.exe`
and the Cargo release had the same SHA-256 digest
`7b3c4e46d5da19b80331c3a990543539cb12e8cb6df7479db4139c240ebb24bd`.
The copy is specific to this checkpoint. Use the Cargo command above
after changing source.

| Run | Adapter and driver | Result |
|---|---|---|
| `cm_showcase --verify D:\Lithium-Build\showcase-verified-rtx --hardware "NVIDIA GeForce RTX 3070 Ti"` | Windows Vulkan, RTX 3070 Ti, NVIDIA 621.47 | 11 scenes, 33 views, 1,775,657 pixels, 7,031 CPU rays |
| `cm_showcase --verify /mnt/d/Lithium-Build/cm-unlit/showcase-verified --software` | WSL Vulkan, llvmpipe Mesa 25.2.8, LLVM 20.1.2 | Same 34 output lines including the summary |

Both devices required native shader Int64. Each device produced
byte-identical captures for the B01 and B09 starting views, B06
before and after both repairs, and the close wall before and after
the bore. Hardware runs waited for an independent GPU job to end and
a valid activity sample. These were correctness checks. They give no
frame-rate or clock-stability result.

### Camera comparison

Across the original Windows and Linux captures, 15 of the 1,775,657
pixels differed by more than one level in any 8-bit channel. A separate
CPU replay using the same release libraries isolated a one-unit change
in the last place of the forest pitch and random slab yaw from
`Pose::look_at`. This happens before packet generation. Of 58,101 rays
per view, six forest rays and seven slab rays changed first cell or
entry face. Two nearby forest pixels also changed through contact shading.

Replaying both sets of angles on llvmpipe reproduced all 232,404
displacements and CPU first hits. Every ray passed the exact entry
and probe-budget checks. The Linux angles reproduced the Linux images
exactly. The Windows angles reduced every channel difference against
the RTX captures to at most one level. For reproduction at 321 × 181,
the Windows forest pitch bits were `3198704698` and random yaw bits
were `3222372951` (`f32::to_bits`). Linux gave `3198704699` and
`3222372952`. The comparison used temporary CPU and software Vulkan
probes in `showcase-lens-check` outside the checkout. Cross-platform
comparison of exact traversal requires identical encoded rays.

### Window checks

Private Xvfb sessions with the CPU Vulkan driver exercised keyboard
and clickable scene selection, mouse capture and release, movement,
resolution changes, the B06 tools, brush removal, undo and all four
display modes. Switching from the split building to the tree and back
preserved the changes. Resetting the camera, undoing the brush stroke
and recreating the surface with F5 each restored the original house
image. A 773 × 535 resize survived minimize and restore. At 150% X11
scale, a direct `--scene 4` launch, selection of the last menu row,
loss of focus while moving and reselection of the house passed.
The X11 test reported a transient active-window lookup warning
on restore. The captured images and input checks passed.

A single window then loaded all 11 scenes in succession. With the HUD
hidden, B01 and B09 matched both at the starting position and from
50 m. At 1280 × 720, the B06 image changed after the partition edit.
The intact, rejoined and revisited captures all had SHA-256
`8c2b30e418cd77bba2a0d0d4413bce0cf2a8a2bc9411ebaca090b1253b5a2574`.

Native Windows window interaction and mixed-DPI moves for this example,
forced driver loss and Apple GPU execution remain unverified. The
interactive scenes use finite exports. The random scene presents one
128 cm slab. The main application remains at 16 cells per metre.

### Repository and hosted checks

On Windows, `scripts/check.sh` used an LF archive of the source tree.
All 1,505 entries, including 22 links, matched the Git tree. With
two Cargo build jobs, two Rayon workers and one test thread, format,
Clippy and 1,851 workspace tests passed. There were zero failures and
103 ignored tests. The separate built-in content pack check passed.
The standalone Rust test binary passed all 72 tests,
`python -B scripts/test_cm_b05_bench.py` passed 12 tests and
`python -B scripts/metal_check.py` passed 66 checks. Both
`cm_present.wgsl` and `cm_showcase.wgsl` were translated.

Both jobs of [run 49896046327](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49896046327)
passed on the implementation commit. The hosted Linux workspace had
1,853 passes, zero failures and 103 ignored. The pack check, all 72
standalone tests, software Vulkan checks and 66 Metal checks passed.
Hosted llvmpipe Mesa 26.2.4 (LLVM 22.1.2) matched all 33 per-view
result lines and the summary from local llvmpipe. CI also compared
the near and far plane PNGs and intact and repaired building PNGs
within the hosted run.
