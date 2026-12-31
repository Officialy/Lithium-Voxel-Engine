# Indexed palette checkpoint · 14 December 2026

The implementation on `hard-fork/1cm-foundation` is
[9f7f23671f6c6a5c0fe720d0605ad8d10ad642f6](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9f7f23671f6c6a5c0fe720d0605ad8d10ad642f6),
tree `1bd59fe81613df0195febc5f9692b54dc094ae7f`. This record and the
[handoff](1cm-next-steps.md) follow in a documentation-only commit.
The [viewer](1cm-viewer.md#indexed-materials) uses the raw output
unless launched with `--indexed`.

## Result

Keep indexed lookup opt-in. It saved four bytes per internal pixel
and consistently shortened palette changes under CPU Vulkan. The
moving-frame means were within 0.2% of the raw path. The measurements
do not establish a hardware frame-time improvement.

The packed image drops the material RGBA8 target and retains a
1,024-byte palette. For a capacity equal to the active pixel count,
logical GPU bytes for the batch, points, both palettes and all image
targets are as follows. These counts exclude the snapshot, surface,
driver allocations and resources retained by in-flight submissions.

| Internal pixels | Raw | Indexed | Saved |
|---|---:|---:|---:|
| 320 × 240 | 11,061,248 | 10,754,048 | 307,200 |
| 480 × 360 | 24,885,248 | 24,194,048 | 691,200 |

## Local validation

Windows used `CARGO_TARGET_DIR=D:\Lithium-Build`. CPU-only Vulkan
checks selected the SwiftShader ICD in both driver variables. Build
products, PNGs, CSVs and logs stayed outside Git.

```powershell
cargo fmt --all -- --check
cargo clippy --locked -p lithium-render --all-targets -- -D warnings
cargo test --locked -p lithium-render --lib
cargo test --locked -p lithium-render --example cm_viewer
cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::material -- --ignored --nocapture --test-threads=1
cargo test --locked -p lithium-render --example cm_viewer -- --ignored --nocapture --test-threads=1
python -B scripts/metal_check.py
```

- The headless renderer and viewer passed 201 and 19 tests respectively.
  Clippy initially flagged three constant-size chunk iterators in a
  new test. The replacement uses four-byte arrays. All-target Clippy
  then passed. Metal translation and pattern checks passed 62 cases.
- SwiftShader ran the baseline arithmetic path. All four material
  suites and seven explicit viewer tests passed. The material tests
  include 17 synthetic hit/point pairs and switching raw → indexed →
  raw on a consumed trace. They check registry rejection before and
  after the switch. The viewer compares hits, points, packed words
  and presented bytes, including two palette writes submitted before
  reading either target. Synthetic presentation tests cover RGBA and
  BGRA, UNORM and sRGB, signed normals, malformed IDs and alpha.
- Windows also built the release viewer and named hardware checker
  with `cargo build --locked --release -p lithium-render --example cm_viewer --example cm_hardware_check`.
  With the CPU-only ICD selected, the latter rejected the exact
  RTX 3070 Ti name. No fallback dispatch occurred.
- The standalone Windows foundation test binary passed 64 tests.
  Git Bash ran `scripts/check.sh` on the LF archive of the staged
  implementation. All 1,443 entries including 22 links matched
  the Git tree. The full gate passed formatting, workspace Clippy,
  1,753 tests, zero failures, 100 ignored and the default pack check.
  Windows used four test and four Rayon threads.

WSL selected `/usr/share/vulkan/icd.d/lvp_icd.json` for both driver
variables and used `/mnt/d/Lithium-Build/cm-unlit/target`. The release
example tests passed all eight cases including the native Int64 indexed
and unlit viewer checks. The additional release-only camera timer
ran during other validation and is excluded from the measurements.

```sh
LITHIUM_CM_TEST_INT64=1 cargo test --locked --release -p lithium-render --example cm_viewer -- --ignored --nocapture --test-threads=1
cargo build --locked --release -p lithium-render --example cm_viewer
LITHIUM_CM_TEST_INT64=1 cargo test --locked --release -p lithium-render --lib cm_gpu::gpu_tests::material -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p lithium-render --example cm_hardware_check native_fixture_on_software_vulkan -- --ignored --nocapture --test-threads=1
```

All four native material suites passed, including the 17 synthetic
pairs. The native fixture passed on the software adapter with 4,941
results and points, 1,752 hits, 5,256 products exceeding u32 and 9,882
color/status pairs across both tables.

## Window exercise

A clean checkout of the implementation produced the Linux release
binary with SHA-256
`e4c18de2bfa2928bbfc4ca8fb9351311411d48b2b01f91136207bca695851c7c`.
The same binary ran with no arguments and with `--indexed` in separate
private Xvfb displays under Fluxbox, 1600×1200, forced winit scale 1.5.
Both used Vulkan llvmpipe with native Int64 and a BGRA8 UNORM surface.
The X11 harness verified that its display belonged to Xvfb before input.

The first default-path attempt timed out waiting for the title to
return from 151×201 to 201×151 internal pixels after a portrait resize.
It had no independent record of the client size. A second run logged
and required the actual X11 client size as well as the title. Both
modes passed on the unchanged binary. The cause of the first timeout
remains uncertain.

Each mode exercised movement and reset, keyboard and captured mouse
look, Escape, focus release, FOV and range, rejection at 610 cm,
bar edits and restoration, missing data, insufficient budget, both
palettes, lighting and diagnostic switches. Both grew to 1287×939,
shrank to 603×453, transposed to 453×603 and back, recreated the
surface with F5, minimized and restored, returned to 960×720 and
closed normally.

The harness saved 42 client captures per mode. All 36 deterministic
PNGs compared byte for byte. Six captures involving timed movement
or focus were checked for their expected changes or stability within
each run and excluded from the cross-run equality check. Files are
under `D:\Lithium-Build\cm-unlit\palette-9f7f236\check2`.

| Frame | SHA-256 in both modes |
|---|---|
| Diagnostic | `41df297f49691228ffb83fc5f8361e5ff0d66d9a10d6e16024ab8ea2698732c5` |
| Unlit | `f7aabe41c4cfc825227a7aedc96d3aea73ecd2665dc820cc34fb67d9c4f3d700` |
| Shaded | `66168f4a042c6a87f67ca3d7502669f9878a32621d64d5ce011babe75c9c2b8f` |

## Paired release measurements

The [benchmark protocol](1cm-palette-bench.md) ran after the live
windows closed and all other local Lithium builds and tests finished.
A pilot used during development is excluded. The script checked
`git status --porcelain` for an empty result, checked the source and
binary hashes above and launched five fresh processes. Output files
remain in `D:\Lithium-Build\cm-unlit\palette-9f7f236\bench`.

```sh
out=/mnt/d/Lithium-Build/cm-unlit/palette-9f7f236
for n in 1 2 3 4 5; do
  "$CARGO_TARGET_DIR/release/examples/cm_viewer" --bench-palette > "$out/bench/$n.csv" 2> "$out/bench/$n.log"
done
```

The host was a Ryzen 9 3900X under WSL2, running Rust 1.100.1
and Mesa 25.2.8-0ubuntu0.24.04.2 llvmpipe, LLVM 20.1.2, 256 bits.
All five processes used Vulkan on the CPU, enabled `SHADER_INT64`
and drew unlit material colors to independent RGBA8 UNORM targets.
The host was shared. Clocks, thermal throttling and unrelated CPU
activity were uncontrolled. The RTX was separately in use.

Each process verified 384,000 native-size and 3,456,000 upscaled
pixels before timing their respective cases. Each case had 20 warmup
pairs followed by 300 timed pairs, alternating which path led at each
pose or palette. The table pools 1,500 observations per path in each
row. Values are completed wall milliseconds including the CPU and
queue wait. The internal size was always 320×240. These are serial
offscreen measurements without a swapchain or hardware timestamps.

| Output | Change | Raw mean | Raw p99 | Indexed mean | Indexed p99 | Mean change | Runs with lower indexed mean |
|---|---|---:|---:|---:|---:|---:|---:|
| 320×240 | Static | 2.304 | 2.864 | 2.297 | 2.899 | −0.31% | 3/5 |
| 320×240 | Move 1 cm | 37.076 | 68.837 | 37.107 | 68.926 | +0.08% | 1/5 |
| 320×240 | Palette | 3.475 | 4.487 | 2.360 | 3.069 | −32.09% | 5/5 |
| 960×720 | Static | 2.937 | 4.839 | 2.908 | 4.220 | −0.97% | 5/5 |
| 960×720 | Move 1 cm | 40.066 | 89.935 | 40.131 | 92.714 | +0.16% | 3/5 |
| 960×720 | Palette | 4.109 | 6.246 | 2.838 | 4.150 | −30.93% | 5/5 |

The raw palette path replaces its immutable table and binding and
resolves color. The indexed path writes a retained buffer and looks
up the ID during presentation. These figures include both differences.
They do not isolate the cost of a palette read. The high moving p99
on the shared host limits conclusions about motion.

An independent Python check verified all 9,000 pairs and 18,000
frame times, including target, case, order and positive duration.
It matched each reported mean and nearest-rank p99 to within 0.000001 ms
and recomputed the pooled values above. The SHA-256 of the five CSVs
concatenated in numeric order is
`fe1f4f39c6bb4aed2ed147f34b22affed1de75debbf9d268d3895c017c32da49`.

## Hosted checks

[Workflow 49266533706](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49266533706) passed both jobs.
Both logs identify `9f7f23671f6c6a5c0fe720d0605ad8d10ad642f6`.
The [standalone job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49266533706/job/151573611208)
passed 64 tests. The [integrated job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49266533706/job/151573611471)
passed the 12 Python tests and `scripts/check.sh` with 1,755 Linux
workspace tests, zero failures, 100 ignored and a separate default
content pack check.

The Linux CPU driver passed 15 explicit query and seven viewer
tests. The native runs passed three Q12, two surface and four
material tests, both viewer variants and the registry fixture.
The logs show both disabled and enabled `SHADER_INT64` for the indexed
viewer. The 17 synthetic record checks ran with each arithmetic path.
B05 retained parity for 15,360 full and 15,360 reduced-budget records.
All four preview PNG hashes and 62 Metal checks passed.

## Limits

The RTX 3070 Ti, driver 621.47, showed 2–82% total activity and
11–20% encoder use in 48 samples about five seconds apart. All
samples showed active encoding. No exclusive interval was observed
and no hardware work ran. No competing workload was stopped.

The Linux window exercised a fixed scale. Native Windows/RTX behavior,
mixed-monitor DPI transitions, forced device loss and Apple runtime
remain unverified. Default game rendering, streaming, persistence and
runtime density are unchanged. R0 and R4 remain open.
