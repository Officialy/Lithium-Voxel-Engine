# Whole-region B05 and native Q12 verification · 14 December 2026

The source under test on `hard-fork/1cm-foundation` is
[b7f0eeb6403893b63676595fc677d307a1022ed9](https://github.com/Officialy/Lithium-Voxel-Engine/commit/b7f0eeb6403893b63676595fc677d307a1022ed9),
tree `a2f1372ce324a73aeeb7e62f67e5ec021e5b8676`. This checkpoint and the session
handoff are a documentation-only follow-up. The
[previous checkpoint](1cm-b05-checkpoint.md) records the original
bounded fixture on `bc6484e`.

## Acceptance results

The [B05 fixture](1cm-b05.md) first requires a rejected 138,495,320-byte
binding on a default 134,217,728-byte device, stable checkerboard results
after rejection, and four 34,623,896-byte layer uploads checked against
one complete CPU snapshot. The full run reuses the rejected words on
a fresh device after checking its adapter limits. No other device
limit increases.

| Capture | Records | Result |
|---|---:|---|
| Checkerboard, one upload | 5,120 | `ed74fd3a1f2e0140`, maximum 260 probes |
| Seeded random, four layers | 5,120 | `bca1ae4e6f0754f6`, maximum 9 probes |
| Same random scene in one binding on SwiftShader | 5,120 | Byte-identical to the four-layer capture |
| Crossings of Z = 128, 256 and 384 cm on SwiftShader | 1,152 | Every first hit across the seam matched its independent expected cell, material, signed entry faces, half-segment time and eight probes |

The [exact Q12 comparison](1cm-perspective.md#exact-arithmetic-and-bounds)
uses native u64 products for devices with `SHADER_INT64` enabled. It uses
the two-word helper otherwise. Both compose with one traversal body.
Every verified full-scene packet checks the minimum successful work
allowance on the CPU. All results here concern correctness. Neither
clock timings nor estimates of peak physical memory form part of this run.

## Windows

All Cargo output used `D:\Lithium-Build`. Chrome SwiftShader was the
only ICD visible to the CPU Vulkan checks through process-local
`VK_DRIVER_FILES` and `VK_ICD_FILENAMES`. The device reported no
`SHADER_INT64`, exercising the compatibility comparator.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo build --locked --release
cargo build --locked --release -p lithium-render --example cm_viewer --example cm_perspective_preview --example cm_frame_preview --example cm_material_preview --example cm_snapshot_preview
cargo build --locked --release -p lithium-render --example cm_hardware_check
cargo test --locked -p lithium-render --lib cm_gpu::
cargo test --locked -p lithium-render --example cm_b05
cargo clippy --locked -p lithium-render --all-targets -- -D warnings
cargo run --locked --release -p lithium-render --example cm_b05 -- --full
cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1
cargo test --locked -p lithium-render --example cm_viewer -- --ignored --nocapture --test-threads=1
python scripts/metal_check.py
```

- The release workspace and seven centimetre examples built. The GPU
  host filter passed 37 tests and B05 passed seven tests. A focused
  Clippy run initially flagged fixed-size `chunks_exact`. The reference
  reader now uses `as_chunks` and checks the remainder. All-target
  Clippy passed.
- Running `cm_b05.exe` with no flag passed the bounded fixture. Both
  `--full` and `--full-if-supported` passed the full verification above.
  An extra argument after `--full` failed with a usage error. The
  adapter offered 1,073,741,824 bytes for both limits. The second device
  requested and obtained exactly 138,495,320 bytes per storage binding,
  keeping the default 268,435,456-byte buffer cap.
- All 14 query and six viewer suites passed. An initial combined
  command timed out in automatic approval review. The tests were run
  separately from the release previews. The four preview executables
  wrote PNGs to ignored paths and reproduced all four [reference SHA-256
  values](1cm-b05-checkpoint.md#windows).
- The standalone foundation built with `rustc --edition=2024 --test
  scripts/cm_foundation.rs` and passed 64 tests. The standalone Rust
  formatting checks passed. The Metal script passed 60 translation and
  pattern checks, including the Q12 helper variants for MSL 2.0 and 2.3.
- Git Bash `scripts/check.sh` passed formatting, all-target Clippy,
  1,746 workspace tests with zero failures and 98 ignored, and the
  separate default pack check. The LF copy under
  `D:\Lithium-Build\cm-tmp\check-resident\source` matched all
  1,427 tracked entries of the tested Git tree, including 22 symlinks.

## WSL CPU Vulkan

The release commands ran with the isolated Mesa lavapipe ICD under
WSL. The CPU adapter identified itself as llvmpipe, LLVM 20.1.2,
256 bits, Mesa 25.2.8. Cargo used the dedicated Linux target subtree
of `D:\Lithium-Build`.

```sh
cargo run --locked --release -p lithium-render --example cm_b05 -- --full-if-supported
cargo run --locked --release -p lithium-render --example cm_b05 -- --full
LITHIUM_CM_TEST_INT64=1 cargo test --locked --release -p lithium-render --lib cm_gpu::gpu_tests::q12 -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p lithium-render --example cm_hardware_check native_fixture_on_software_vulkan -- --ignored --nocapture --test-threads=1
cargo build --release --locked -p lithium-render --example cm_viewer
```

The first two commands passed all bounded checks with native Int64
enabled. The adapter reported a 134,217,728-byte storage binding
and 2,147,483,647-byte buffer limit. The conditional command reported
a skip for the full upload and the strict command exited with the
expected unsupported-limit error. The full random binding did not
execute on this adapter.

All three native Q12 suites passed. A separate compatibility device
returned identical hit records on 66 adversarial rays with exact ties
and products differing by one near 2^32 and 2^44. The first suite
checked 3,266 rays including translated worlds and legacy overlap.
The codec suite checked 896 rays. The status suite checked 30 rays,
15 malformed packets and 15 corrupt snapshots. The native material
fixture verified 4,941 results and points, 1,752 hits, 5,256 component
products wider than u32 and 9,882 color/status pairs on two tables.

The release viewer ran in a private 1600 × 1200 Xvfb display with
Fluxbox, X11 scale factor 1.5, a `Bgra8Unorm` surface and native Int64.
The first launcher preflight stopped at a Windows line-ending diff.
A line-ending-aware comparison against the same commit passed.
The window run then passed 42 capture checks including keyboard and
mouse motion, focus and cursor release, palette and lighting switches,
edit and restoration, missing and budget overlays, resize, rejected
view recovery, minimize/restore and F5. Ten fixed views matched the
previous window captures byte for byte. The check sent input only
to the private display.

## Hosted Linux

[Workflow 49239634556](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49239634556)
completed successfully on `b7f0eeb6403893b63676595fc677d307a1022ed9`
with Rust and Cargo 1.100.1. The [standalone job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49239634556/job/151482749405)
passed 64 tests. The [integrated job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49239634556/job/151482749675)
passed formatting, Clippy, 1,748 workspace tests with zero failures
and 98 ignored, and the separate pack check. All 60 Metal translations
and pattern checks passed. These validate shader translation only.

Mesa software Vulkan passed the 14 query and six viewer suites, all
four preview hashes and ten cases requiring native Int64. Those covered
three Q12 suites including the 66-record comparison, two surface suites,
three material suites, the unlit viewer and the CPU fixture from
`cm_hardware_check`. The latter verified 4,941 results and points,
1,752 hits, 5,256 wide component products and 9,882 color/status pairs.

The B05 log confirms native Int64, both checksums above and an explicit
skip of the second device under `--full-if-supported`. Its 134,217,728-byte
binding limit was below the requested 138,495,320 bytes. The successful
full upload and seam checks were local to Windows SwiftShader.

## Remaining hardware limits

Two extended availability checks read `nvidia-smi` and the Windows GPU engine
counters on the RTX 3070 Ti, driver 621.47. The initial check recorded
180 samples between 07:47 and 08:02 UTC with the previous checker
available. The second recorded 90 samples between 08:05 and 08:13 UTC
using the rebuilt checker for this source. Neither observed three
consecutive samples at or below 3% utilization with no active engine.
NVIDIA Broadcast, video encoding and other 3D workloads were present.
A further spot check at 08:28 UTC showed 72% GPU utilization
and active encoding and decoding. No other application was stopped. No physical GPU dispatch ran.
The named CLI rejected the CPU-only Vulkan loader.

The full upload and native Int64 checks succeeded on different CPU
adapters. A full upload with native Int64, physical Windows interaction,
mixed-monitor DPI, forced driver loss, Apple runtime execution and
performance measurements remain unverified. The [next steps](1cm-next-steps.md)
keep those limits distinct from the results above. R0 and R4 remain
open and the active engine still uses 16 cells per metre.
