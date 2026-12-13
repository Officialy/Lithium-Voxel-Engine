# Centimetre viewer lighting and recovery verification · 13 December 2026

[Implementation 779d958](https://github.com/Officialy/Lithium-Voxel-Engine/commit/779d95891b7eeff3e87e64a532318080b0cdef77)
on `hard-fork/1cm-foundation` is `779d95891b7eeff3e87e64a532318080b0cdef77`,
tree `9d699f458365a19ee0e4f1c65e41e8bb015b3b05`. The subsequent documentation commit
records these results and clarifies how a rejected range increase rolls
back. The [earlier unlit checkpoint](1cm-unlit-viewer-checkpoint.md)
covers `211d415`. See the [viewer guide](1cm-viewer.md) for controls,
limits and the lighting policy.

## What the checks exercise

- A material view can use the unlit or directional presentation pipeline
  first. An L toggle returns `Work::Present` and reuses both textures.
  The regression checks raw hits, points, color and status, both
  palettes, a foreign table with a simultaneous edit and resize, growth
  while hidden, equal-area reshaping, shrink and surface format changes.
- The directional reference uses each original hit normal and f64 sRGB
  arithmetic, independent of the six pipeline constants. A 17×35 texture
  exercises the 27 signed face combinations, five non-hit classes, an
  unknown status and two malformed hit encodings. Nearest scaling to
  31×61 pixels on four RGBA and BGRA UNORM and sRGB formats covers
  7,564 output pixels. Only shaded single-face RGB allows a one-code-value
  difference. All other color bytes and alpha must agree exactly.
- Initial and tied hits keep their original material color. The viewer
  applies no light to diagnostic, pending, exhausted or invalid pixels.
  The 17×11 unlit pattern still checks 2,356 scaled pixels.
- The resize test puts a horizontal camera at local (512, 800, 512) cm
  in a 33×3 view. On a 3×33 proposal, 410, 360, 310 and 260 cm fail the
  vertical endpoint check. Intervening exposes preserve the previous
  image selection. At 210 cm all 99 rays fit. The companion check
  restores the accepted dimensions and clears retry state.
- The native checker traces 81×61 samples, compares every hit and point
  with the CPU, requires a nonzero number of products exceeding u32 and
  checks 9,882 material color/status pairs. A second table must retain
  the same hit and point buffers and bytes. The CPU-only example test
  invokes this fixture separately from the named discrete adapter CLI.

## Windows

Build output used `D:\Lithium-Build`. Rust and Cargo used the existing
toolchain. Dev/test debug info and incremental compilation were disabled.
The full gate used Git Bash and an LF archive of the implementation tree.
All 1,414 tracked entries matched the source tree byte for byte,
including 22 symlinks.

| Check | Result |
|---|---|
| `cargo fmt --all` and `cargo clippy --locked -p lithium-render --all-targets -- -D warnings` | Passed |
| `cargo test --locked -p lithium-render --example cm_viewer` | 18 passed, six ignored for separate execution |
| `cargo test --locked -p lithium-render --lib cm_gpu::` | 36 passed, 14 ignored for separate execution |
| `rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs` and `rustc --edition=2024 --test scripts/cm_foundation.rs` with output on D | Formatting passed and 61 standalone tests passed |
| `python scripts/metal_check.py` | 59 translation and pattern checks passed, including `cm_present.wgsl` |
| `cargo build --locked --release` and the six release examples | Passed. |
| `scripts/check.sh` | Passed formatting, all-target Clippy, 1,735 Windows workspace tests with 0 failed and 98 ignored, and the separate default-pack check. |

The [isolated Windows CPU driver](1cm-int64-checkpoint.md#windows-checks)
selected SwiftShader Device (Subzero), Vulkan CPU. It reported native
Int64 disabled. Both commands below passed, six viewer suites and 14
query suites respectively.

```sh
cargo test --locked -p lithium-render --example cm_viewer -- --ignored --nocapture --test-threads=1
cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1
```

The Windows binaries under `D:\Lithium-Build\release\examples` took
the paths below as their output arguments. All hashes match the earlier
unlit revision. The material preview checked 76,800 unchanged hit/point
pairs and 153,600 color/status pairs. The frame preview checked 153,600
final hits, points, colors and status words. These fixed previews do
not contain the viewer's optional directional shading.

| Example | Windows path | SHA-256 |
|---|---|---|
| `cm_material_preview` | `target/lit-material.png` | `34bca874e68abb7f39dfb590ccae547d8090472c7a3a91173fb04f5c433be4da` |
| `cm_frame_preview` | `target/lit-frame.png` | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| `cm_perspective_preview` | `target/lit-perspective.png` | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| `cm_snapshot_preview` | `target/lit-snapshot.png` | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

## Hosted checks

[Run 49178396978](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49178396978) on `779d95891b7eeff3e87e64a532318080b0cdef77`

- [Standalone](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49178396978/job/151285177239) passed all 61 tests and both
  synthetic benchmark programs.
- [Integrated](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49178396978/job/151285176802) passed `scripts/check.sh` with 1,737 passed, 0 failed and 98 ignored
  across 84 Linux workspace summaries, then the separate pack check.
  All 59 Metal translation and pattern checks passed.
- The integrated job used CPU Vulkan llvmpipe (LLVM 22.1.2, Mesa 26.2.4).
  The baseline passed 14 query and six viewer suites. With native Int64
  required it passed two surface tests, three material tests, the
  integrated viewer comparison and the separate native fixture. That
  fixture matched the local WSL hit, point, wide-product and material
  counts. All four preview hashes passed `sha256sum --check`.
- Both job logs show the complete implementation SHA and Rust 1.100.1.
  GitHub reported a Node 20 deprecation warning for the pinned checkout
  action and executed it on Node 24.

## Local native Int64 fixture

A separate WSL `cargo test --locked --release -p lithium-render
--example cm_hardware_check native_fixture_on_software_vulkan --
--ignored --nocapture --test-threads=1` passed on llvmpipe (LLVM 20.1.2,
Mesa 25.2.8). The CPU adapter reported `SHADER_INT64` enabled, 134,217,728
bytes per storage binding, 268,435,456 bytes per buffer and 65,535
workgroups per dimension. All 4,941 queries and points matched. The
fixture counted 1,752 hits and 5,256 component products wider than u32.
All 9,882 color/status pairs matched across the two material tables.
The test bypasses physical adapter selection and requires a CPU device.

## Window exercise

A WSL build of `cargo build --locked --release -p lithium-render
--example cm_viewer` used Rust 1.100.1 and the separate Linux target in
`D:\Lithium-Build\cm-unlit`. All 308 renderer Rust, WGSL and manifest
inputs matched the committed content after line-ending normalization.
The private 1600×1200 Xvfb display ran Fluxbox, X11 scale factor 1.5
and an isolated lavapipe ICD. The window reported Bgra8Unorm on CPU
Vulkan llvmpipe, LLVM 20.1.2, Mesa 25.2.8 and
`Q12 surface SHADER_INT64 enabled: true`.

The first cold-start capture was black before the window was ready.
The external harness now waits for two identical non-black frames.
The full repeat exited successfully with 42 captures. Tests exercised
startup, V/L/P, bar removal and restoration, missing and exhausted
states, movement, arrow and mouse look, FOV, Escape, reset and rejection
of a 610 cm range. The missing-data image was identical in diagnostic,
unlit and shaded views. Diagnostic and unlit budget patterns matched.

The internal sizes were 320×240, 429×313, 201×151, 151×201, 201×151
and 320×240. The harness checked restoration after equal-area reshaping
and F5 surface recreation, then observed the window transition from
mapped to iconic and unmapped and back to viewable. Focus loss while
captured with W held released the cursor and stopped movement. The
last diagnostic image matched startup and Alt+F4 closed the window.

| 960×720 client capture | SHA-256 |
|---|---|
| Diagnostic | `41df297f49691228ffb83fc5f8361e5ff0d66d9a10d6e16024ab8ea2698732c5` |
| Unlit | `f7aabe41c4cfc825227a7aedc96d3aea73ecd2665dc820cc34fb67d9c4f3d700` |
| Directional | `66168f4a042c6a87f67ca3d7502669f9878a32621d64d5ce011babe75c9c2b8f` |

Across both palettes the foreground covered 101,016 of 691,200 client
pixels. Shading changed exactly that many RGB values in each palette.
Diagnostic, unlit and shaded silhouettes matched. The background
remained `#101820`.

The logs and captures stay outside Git. This checks the Linux window
backend at fixed scale. Native Windows input and physical display
transitions still need a separate run.

The WSL release viewer test binary also passed all six explicit
offscreen suites with `LITHIUM_CM_TEST_INT64=1`. The integrated viewer
comparison logged the feature enabled. The other tests request the
baseline device.

## Separate timing sample

After the workspace checks and window exercise, the release-only
`measure_serial_camera_updates` test ran once on WSL CPU Vulkan llvmpipe,
Mesa 25.2.8, on a Ryzen 9 3900X host with 24 logical processors.
The diagnostic path alternated the camera by 1 cm, generated 320×240
rays and drew to 960×720 UNORM. A completion wait followed each
submission. Ten warmups preceded 100 samples. The wall mean was
35.459168 ms and nearest-rank p99 was 41.148225 ms.

Windows reported 35% CPU load before and 69% after the run. Background
work was present. This single loaded-host sample excludes desktop
presentation. It cannot establish idle throughput, the cost of the
directional mode or RTX performance.

## Physical device and remaining boundaries

The hardware checker was rebuilt from this revision. Its Windows
executable had SHA-256 `1b47864f2c8dd2b149e1dbbac0741c55abfe0c5e415d155838d47c7a0b44ed21`.
With the loader pinned to SwiftShader, the named hardware request
failed as required with `no discrete Vulkan adapter named`.

The NVIDIA GeForce RTX 3070 Ti reported driver 621.47. From 23:24:02
to 23:42:40 UTC on 13 December, 205 NVIDIA samples ranged from 2% to
89% GPU utilization. The guarded launch required three successive
samples at or below 3% with no active Windows GPU engines. There was
no such interval. Checks showed concurrent 3D, video encoding and
NVIDIA Broadcast activity. A final four-sample check at 23:44:43–59
UTC reported 56%, 38%, 48% and 61% utilization with competing 3D
and video work. The CLI made no hardware dispatch. Other processes
were left running.

The full application still uses 16 cells per metre. Apple GPU execution, forced
driver loss and mixed-monitor DPI transitions remain unverified. See
the [handoff](1cm-next-steps.md) for outstanding work.
