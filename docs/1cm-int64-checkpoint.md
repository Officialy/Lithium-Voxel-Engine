# Native Q12 surface arithmetic · 13 December 2026

The implementation on `hard-fork/1cm-foundation` is
[740026e](https://github.com/Officialy/Lithium-Voxel-Engine/commit/740026e63c1a28c7753e90278ad1e4be1f2a0560)
(`740026e63c1a28c7753e90278ad1e4be1f2a0560`, tree `10da79af41296b3a694c74635e25b229b648d0e4`).
The [earlier surface checkpoint](1cm-surface-checkpoint.md) records the
previous arithmetic implementation. The [current contract](1cm-surface.md)
covers both variants.

## What changes

`CmSurfacePass` uses the features enabled on its device at pipeline
creation. The frame preview requests `wgpu::Features::SHADER_INT64` on
supporting adapters. With that feature, Naga compiles the product,
rounding bias and quotient as `vec3<u64>`. Only the magnitude is unsigned.
The original displacement supplies the sign after rounding. The existing
numeric bounds ensure the largest biased product is below 2^44.

On devices without this feature the pass compiles a separate baseline
module. The two modules share a compute entry point and the same validation,
status handling and layouts. The 48-byte packet, 48-byte hit, 32-byte
surface point, CPU reference, exact query shaders and viewer behavior remain
unchanged. Neither variant uses 64-bit atomics. A native compilation
error propagates to the caller. The viewer continues to consume diagnostic
color directly.

## Windows checks

Local Cargo builds for this change used `CARGO_TARGET_DIR=D:\Lithium-Build`. The
Windows workspace ran on an LF archive verified against all 1,400 Git
entries in the implementation tree, including 22 symlinks. The gate used
Rust and Cargo 1.100.1 with dev and test debug info disabled, incremental
compilation off and two test threads.

| Executed check | Result |
|---|---|
| `cargo test --locked -p lithium-render --lib cm_gpu::` | 32 passed and 11 ignored for explicit Vulkan execution. Native WGSL requires the Naga Int64 capability and the fallback validates with empty capabilities. Both layouts agree |
| `cargo build --release --locked` and `cargo build --locked --release -p lithium-render --example cm_viewer --example cm_frame_preview --example cm_perspective_preview --example cm_snapshot_preview` | Passed |
| `bash scripts/check.sh` with Git Bash | Formatting and all-target Clippy with warnings denied passed. Across 84 workspace summaries 1,727 passed, 0 failed and 92 were ignored. The separate default-pack test passed |
| `rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs` and `rustc --edition=2024 --test scripts/cm_foundation.rs` with the resulting executable | Formatting passed and 61 tests passed |
| `python scripts/metal_check.py` with naga-cli 30.0.1 | 58 translations and pattern checks passed. Native surface used MSL 2.3 and fallback used MSL 2.0 |
| `cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::surface -- --ignored --nocapture --test-threads=1` | Both fallback suites passed. They check 1,941 perspective records and 22 seam and status records |
| `cargo run --locked -p lithium-render --example cm_frame_preview -- target/int64-frame.png` | Feature disabled, 153,600 final hits, points, colors and status words verified |

An early compile started before the two shader include files were written.
Repeating it on the complete sources passed. The Windows Vulkan ICD supplied
with Chrome 158.0.8127.109 reported `shaderInt64 = false` through
`vulkaninfo`. Both driver variables selected only SwiftShader Device
(Subzero) and `WGPU_BACKEND=vulkan`. The CPU-device assertion remained
active. This is compatibility coverage. The full
`cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1`
and the equivalent `--example cm_viewer` test command passed all 11 query
and 3 viewer suites. The viewer timing test ran under load and is excluded
from performance comparisons. The [earlier interactive checks](1cm-viewer-checkpoint.md#viewer-acceptance)
cover the viewer window on its original implementation revision.

To reproduce the Windows fallback capture in a fresh PowerShell session
on the same machine, run from the repository root. The path to the
installed driver depends on the Chrome version. Keep these overrides
out of hardware testing sessions.

```powershell
$env:VK_DRIVER_FILES = 'C:\Program Files\Google\Chrome\Application\158.0.8127.109\vk_swiftshader_icd.json'
$env:VK_ICD_FILENAMES = $env:VK_DRIVER_FILES
$env:WGPU_BACKEND = 'vulkan'
& 'D:\Lithium-Build\release\examples\cm_frame_preview.exe' target/int64-release-frame.png
```

## Independent native arithmetic check

The Naga CLI compiled the native helper followed by the common surface
module to SPIR-V. Inspection found the Int64 capability and a vector
multiply, addition and unsigned division with three 64-bit components.
A temporary C harness in WSL enabled Vulkan `shaderInt64` on the isolated
lavapipe CPU ICD, llvmpipe LLVM 20.1.2, Vulkan 1.4.318. It dispatched 33
workgroups of the actual `cm_surface_main` entry against synthetic records
and compared all 32 output bytes with a signed quotient/remainder oracle.

All **2,063** records matched. Cases covered 2,053 hits including both
directions at every interior centimetre plane, six non-hit or unknown
statuses and four malformed inputs. There were 6,140 component products
above `u32::MAX` and six exact half ties. This direct shader check
uses synthetic pairs. The hosted Rust tests below cover actual traversal,
feature requests and submission ordering.

## Hosted validation

[Run 49150920421](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49150920421)
passed on the implementation revision above. The completed logs of both
jobs show its full SHA.

- [Standalone](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49150920421/job/151197358860)
  passed 61 tests and ran both synthetic benchmarks.
- [Integrated](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49150920421/job/151197358989)
  passed `scripts/check.sh` with 1,729 passed, 0 failed and 92 ignored
  across 84 workspace summaries, then the default-pack repeat. The extra
  two Linux tests were `reads_this_process` and
  `the_back_tier_runs_idle_below_the_front_unless_kept_level`. Both
  jobs used Rust 1.100.1. The integrated job passed all 58 Metal checks.
- CPU Vulkan on llvmpipe (LLVM 22.1.2, Mesa 26.2.4) passed all 11
  baseline query suites, then both surface suites with the feature
  required, then all three viewer suites. The two surface tests printed
  `SHADER_INT64 enabled: false` on the first run and `true` on the
  second. Each run verified the same 1,941 perspective and 22 boundary
  and status records. The frame preview independently reported `true`
  and verified all 153,600 final records.

The native repeat requires a CPU Vulkan ICD supporting the feature.

```sh
LITHIUM_CM_TEST_INT64=1 cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::surface -- --ignored --nocapture --test-threads=1
```

GitHub reported a Node 20 deprecation warning for the pinned checkout
action. GitHub ran that action under Node 24 in both jobs.

## Image regressions

The three Windows release captures matched the earlier hashes. The Linux
run reported the same frame and perspective hashes and verified the
orthographic hash with `sha256sum --check`. The frame preview used native
arithmetic on Linux and the fallback on Windows. Both compared the point
buffer separately because the diagnostic PNG alone cannot verify positions.

| Example | SHA-256 |
|---|---|
| `cm_frame_preview` | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| `cm_perspective_preview` | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| `cm_snapshot_preview` | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

## Limits

The RTX 3070 Ti was in use. All Vulkan execution used CPU adapters.
MSL translation does not establish Apple runtime support. Hardware timing,
cross-monitor DPI transitions and injected surface loss remain untested.
The [handoff](1cm-next-steps.md) records the next material work.
