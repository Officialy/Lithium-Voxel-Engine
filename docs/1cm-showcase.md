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
| I | Cycle internal width limits of 640, 960, 1280, 320 and 480 pixels. The same scale applies to both axes with a 16:9 bounding box. |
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
```

The [capture path](../crates/lithium-render/examples/cm_showcase/verify.rs)
checks resolved hits, every surface point, material colour and status,
plus sampled exact CPU traversal at the reported probe budget and one
probe below. It exercises all scene switches, the orbit presets,
camera rejection and recovery, internal growth and shrink, the reticle,
all presentation modes, freehand removal and placement, the B06 script
and exact image restoration. Blocking reads are exclusive to verification.
