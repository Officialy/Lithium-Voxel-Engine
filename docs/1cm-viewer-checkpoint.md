# Interactive centimetre viewer checkpoint — 13 December 2026

The [viewer](1cm-viewer.md) runs the checked frame and bars in a winit
window. One complete finite Q12 image is admitted at a time. A rejected
proposal keeps the last image, snapshot and GPU packets. Rebinding
geometry uses a fresh immutable upload with shared pipelines. The
presentation shader reads only the diagnostic color view. The trace
shaders, hit layout and main application are unchanged.

The source on `hard-fork/1cm-foundation` is [db461d7](https://github.com/Officialy/Lithium-Voxel-Engine/commit/db461d7b8379b8086a662b67d8eb2cb1ab442e44)
(`db461d7b8379b8086a662b67d8eb2cb1ab442e44`, tree `cd067ea8a0f9f2873f8f285f1a6969b80801d62d`), built on `c38ec36`.
Later changes to the execution checkpoint and handoff contain no executable
changes. The [previous checkpoint](1cm-frame-checkpoint.md) describes the
separate offscreen milestone.

## Local gates

Windows and WSL used Rust/Cargo 1.100.1. The Linux gate ran on Ubuntu
24.04 in WSL2 against an LF Git archive. All 1,391 files and executable
bits matched the implementation tree. Builds used isolated directories,
with debug info disabled for dev and test and incremental compilation off.

| Executed check | Result |
|---|---|
| Windows `cargo build --locked --release` and `cargo build --locked --release -p lithium-render --example cm_viewer` | Passed |
| Windows `cargo test --locked -p lithium-render --example cm_viewer`, release Clippy for that example with warnings denied and `cargo fmt --all -- --check` | 14 passed, 3 CPU Vulkan tests ignored here. Formatting and Clippy passed |
| WSL `scripts/check.sh` | Passed formatting, workspace/all-target Clippy with warnings denied, 1,718 passed / 0 failed / 90 ignored across 84 workspace summaries, then the separate default-pack repeat |
| `rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs` and `rustc --edition=2024 --test scripts/cm_foundation.rs` followed by the test executable | Formatting passed and 61 tests passed |
| `python3 scripts/metal_check.py` with naga-cli 30.0.1 | 56 translation and pattern checks passed, including `cm_present.wgsl` |
| `cargo test --locked -p lithium-render cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1` | 9 passed |
| `cargo test --locked -p lithium-render --example cm_viewer -- --ignored --nocapture --test-threads=1` | 3 passed |

In WSL we isolated the lavapipe ICD, Vulkan **DeviceType::Cpu**,
llvmpipe (LLVM 20.1.2, 256 bits), Mesa 25.2.8-0ubuntu0.24.04.2. Both
`VK_DRIVER_FILES` and `VK_ICD_FILENAMES` pointed at `/usr/share/vulkan/icd.d/lvp_icd.json`.
The headless suites require a CPU adapter before device creation.
Storage binding, buffer and dispatch limits were 134,217,728 bytes,
268,435,456 bytes and 65,535 workgroups per dimension.

### Viewer acceptance

- Host coverage includes a centre ray one tick outside with all four
  corners inside, a distant negative anchor, input clearing, cancelled
  keys, size rejection, invalidation, checked edits and Naga validation.
- The 65×49 software test checks exact upload identity, retained resources
  after rejection, bar removal, exact restoration, palette-only conversion,
  pending and exhausted output. The second queues two different 53×31
  camera submissions before reading either, grows to 129×97 and shrinks
  back to 53×31. Each verification compares every active hit against
  the exact CPU ray, the status and color against the host mapping and
  the presented pixels against GPU diagnostic bytes.
- The format test checks 140 output pixels from an asymmetric 3×3 source
  scaled to 7×5 across RGBA/BGRA UNORM and sRGB targets. Row orientation,
  RGB and alpha all matched.
- The release binary ran in a virtual X11 window under Xvfb and Fluxbox
  with `WINIT_X11_SCALE_FACTOR=1.5`, CPU Vulkan and a BGRA8 UNORM surface.
  X11 input exercised movement, arrow and captured mouse look, FOV, range,
  rejection and reset, capture and Escape, focus loss, bar, palette,
  missing and budget switches. Internal size went 320×240 → 429×313 →
  201×151 → 320×240. F5 recreated the surface. The window manager reported
  Iconic / unmapped and then viewable on restore. The viewer closed cleanly.
  The first harness lacked the window manager's shortcuts and timed out at
  close. Loading its standard bindings enabled the full successful repeat.
- The 960×720 client capture changed on bar removal and returned to the
  initial SHA-256 on restoration, camera reset and final recovery.
  Initial `41df297f49691228ffb83fc5f8361e5ff0d66d9a10d6e16024ab8ea2698732c5`,
  removed `d5f71d161620845a3dab1fa36d9f79f60346217e6cef23ac40aed55d9110995a`.
  Generated images and logs stay outside tracked files.
- Native Windows used the installed SwiftShader Device (Subzero), Vulkan
  CPU adapter and BGRA8 UNORM surface. The process-local driver variables
  selected the SwiftShader ICD supplied with Chrome 158.0.8127.109.
  `vulkaninfo --summary` reported a single CPU device. The same 9 + 3
  ignored suites passed with the same adapter assertion. A release window
  displayed the bar edit and restoration, the yellow pending checker and orange
  budget stripes. Click and Escape changed capture state, maximizing grew
  the image from 320×240 to 480×257, restoring returned to 320×240,
  and minimizing, restoring, F5 recreation and close succeeded.

The documentation close-out repeated `scripts/check.sh` with the same
84 workspace summaries and a successful pack repeat. The final hosted
results were added to this record after that run.

### Existing image regressions

WSL used `cargo run --locked -p lithium-render --example <name> -- <path.png>`.
Windows used the same command with `--release` and the isolated SwiftShader ICD.
The frame preview verified all 153,600 final hits and color/status pixels.
All three hashes matched between Windows and WSL and matched the previous checkpoint.

| Example | SHA-256 |
|---|---|
| `cm_frame_preview` | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| `cm_perspective_preview` | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| `cm_snapshot_preview` | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

## Release measurement

Executed on the Ryzen 9 3900X host, separately from window testing,
one software Vulkan job at a time. Reproduce with the corresponding
CPU-only ICD and the following command.

```sh
cargo test --locked --release -p lithium-render --example cm_viewer measure_serial_camera_updates -- --ignored --nocapture --test-threads=1
```

The repeated fixture alternates a 1 cm X step, 410 cm range, 102°
horizontal FOV and the full 8,192-probe allowance. Each wall measurement
includes CPU packet generation, queue upload, trace, conversion, drawing
to a 960×720 offscreen UNORM target and a blocking device poll. The
internal image is 320×240. The harness discards ten warmups and times
100 samples, reporting nearest-rank p99.

| Release environment | Mean | p99 |
|---|---:|---:|
| WSL2 Ubuntu, llvmpipe | 32.254 ms | 33.832 ms |
| Native Windows, SwiftShader | 181.329 ms | 259.938 ms |

These are serialized completion times under the stated software drivers.
The interactive loop omits the poll. No display acquisition, compositor
latency, hardware GPU time or sustained game frame rate was measured.

## Hosted verification

[Run 49133347859](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49133347859) passed on the implementation
commit. Both completed checkout logs identify `db461d7b8379b8086a662b67d8eb2cb1ab442e44`.

- [Standalone job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49133347859/job/151141376862)
  passed 61 foundation tests and both synthetic microbenchmarks.
- [Integrated job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49133347859/job/151141376527)
  passed formatting, all-target Clippy, 1,718 workspace tests / 0 failed /
  90 ignored in 84 summaries, the default-pack repeat, 9 existing and
  3 viewer CPU Vulkan suites, all three captures and 56 Metal checks.
  The workspace totals include the 14 viewer host tests.

The hosted runner used Rust/Cargo 1.100.1 and llvmpipe CPU Vulkan with
LLVM 22.1.2 and Mesa 26.2.4-1ubuntu1~26.04.1. The frame and perspective
SHA-256 lines match both local devices. The pinned orthographic checksum
passed. The checkout action emitted a Node.js 20 deprecation warning.
All steps succeeded.

## Open evidence

The RTX 3070 Ti was in use by other applications, so all local runs
selected CPU devices. A live cross-monitor DPI transition, spontaneous
driver loss, RTX performance and Apple GPU execution remain untested.
F5 exercises explicit surface replacement on the existing device.
The legacy benchmark and full-scale migration gates remain open.
See [next steps](1cm-next-steps.md).
