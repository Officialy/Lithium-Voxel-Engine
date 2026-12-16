# Paired viewer palette benchmark

The [viewer harness](../crates/lithium-render/examples/cm_viewer/indexed_bench.rs)
compares two unlit material paths on a Vulkan CPU adapter. The default
`raw` path resolves color before presentation. The `indexed` path stores
the material ID alongside the status and looks up the palette when drawing.
Both use the [same camera and scene](1cm-viewer.md).

## Run

Use a clean checkout, an otherwise idle host and a fresh output directory.
In a dedicated PowerShell session, select a CPU-only Vulkan driver manifest.
The harness rejects a hardware adapter and requests `SHADER_INT64` when
supported. It requires a release build and opens no window.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
$icd = Read-Host 'Path to the CPU Vulkan ICD JSON'
$env:VK_DRIVER_FILES = (Resolve-Path -LiteralPath $icd -ErrorAction Stop).Path
$env:VK_ICD_FILENAMES = $env:VK_DRIVER_FILES
$out = 'D:\Lithium-Build\palette-run'
New-Item -ItemType Directory -Path $out -ErrorAction Stop
git rev-parse HEAD > "$out\commit.txt"
cargo build --locked --release -p lithium-render --example cm_viewer
if ($LASTEXITCODE) { throw 'Viewer build failed' }
& "$env:CARGO_TARGET_DIR\release\examples\cm_viewer.exe" --bench-palette > "$out\pairs.csv" 2> "$out\run.log"
if ($LASTEXITCODE) { throw "Benchmark failed. Check $out\run.log" }
Get-Content "$out\run.log"
```

For WSL, select [lavapipe](1cm-gpu-snapshot.md) and run from the
repository root with a separate Linux Cargo target on the same drive.

```sh
export CARGO_TARGET_DIR=/mnt/d/Lithium-Build/cm-unlit/target
out=/mnt/d/Lithium-Build/palette-run-wsl
mkdir "$out" || exit 1
git rev-parse HEAD > "$out/commit.txt"
cargo run --locked --release -p lithium-render --example cm_viewer -- --bench-palette > "$out/pairs.csv" 2> "$out/run.log"
```

## What is measured

The internal image stays at 320×240. Each owner draws to an independent
RGBA8 UNORM target, first at 320×240 and then at 960×720. The larger
target draws nine times as many pixels for the same number of rays.

| Case | Change between submissions | Expected work |
|---|---|---|
| `static` | None | Present the retained image |
| `moving` | Alternate between the initial pose and a 1 cm shift along +X | Generate and upload rays, trace, reconstruct points, resolve and present |
| `palette` | Alternate the two fixture tables | Reuse hits and points. Raw resolves color again. Indexed updates the 1,024-byte table and reuses the index image. Both present |

Before timing each target size, the harness compares every RGBA byte
for both poses and both palettes, then returns to the starting view.
It rejects unequal outputs, stale images across transitions and unexpected
work. Five comparisons cover 384,000 pixels at native size and 3,456,000
at 3× scale. These checks are separate from the timed samples.

Each case and size has 20 warmup pairs and 300 measured pairs. The first
path follows a repeating raw, indexed, indexed, raw order. Each path
leads equally often at each pose or palette. The clock starts before
`Frame::submit` and stops after a blocking device poll for that frame.
This includes applicable CPU work, queue submission, drawing and the
completion wait. Setup, initial pipeline creation, readbacks, reporting,
surface acquisition and desktop presentation are outside the interval.

## Read the results

Check for a successful exit and retain both files. Standard error logs
the adapter, driver, enabled features, verified pixel counts and wall
mean and nearest-rank p99 in milliseconds. Standard output contains
1,800 CSV rows covering 3,600 measured frames. Group by `width`, `height`
and `case`. Each group has pair indices 0–299 and `first` identifies the
leading path. Divide each of `raw_wall_ns` and `indexed_wall_ns` by
1,000,000 for milliseconds. The p99 is the 297th sorted value per path
and group.

Compare paired differences and repeat on the same host before interpreting
small changes. A palette swap can save a color resolve while upscaling
increases the number of palette lookups. These serialized software
timings cannot establish hardware GPU time, interactive frame rate or
directional lighting cost.
