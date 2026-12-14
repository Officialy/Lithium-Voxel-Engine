# Q12 surface-position checkpoint · 13 December 2026

The [surface contract](1cm-surface.md) is implemented on
`hard-fork/1cm-foundation` in [3a9be09](https://github.com/Officialy/Lithium-Voxel-Engine/commit/3a9be09bca574d58275b3201785ac7ab16e318e6)
(`3a9be09bca574d58275b3201785ac7ab16e318e6`, tree `3094cd7c064218f857c8eac359e91b781aa84ff2`), based on
[the viewer milestone](1cm-viewer-checkpoint.md) at `72f1fd1`.
Only the execution record and handoff change in the documentation follow-up.

## Scope and oracle

The opt-in pass binds both actual batch buffers and the exact active count.
It appends a trace followed by point reconstruction in the same encoder.
A private conversion step prevents supplying an old receipt as authority
for current mutable hits. Positions are relative to the retained integer
window. The original hit record still supplies the exact rational parameter,
cell and signed faces. Material IDs travel with the recording's registry.

The Rust reference uses signed 64-bit multiplication. The shader processes
three base-512 digits in 32-bit vectors. A separate check bounds the signed
rational residual on each axis to half a tick and checks a zero residual
at every crossed plane. Tests also preserve initial hits, tied entry
signs, finite misses and unresolved status values.

## Local execution

Windows, Rust and Cargo 1.100.1. The workspace gate used Git Bash on an
LF Git archive with a separate target directory on D: to limit use of
the system drive. All 1,397 tracked entries, including 22 symlink
targets, matched the Git tree by blob SHA-1. The test build disabled
incremental compilation and dev/test debug info.

| Executed command | Outcome |
|---|---|
| `cargo build --locked --release` | Passed |
| `cargo test --locked -p lithium-render --lib cm_gpu::` | 31 host tests passed, 11 CPU Vulkan suites reserved for explicit execution |
| `rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs` and `rustc --edition=2024 --test scripts/cm_foundation.rs -o target/cm-surface-foundation.exe`, then the executable | Formatting passed, 61 tests passed |
| `python scripts/metal_check.py` with naga-cli 30.0.1 | 57 checks passed, including `cm_surface.wgsl` |
| `RUST_TEST_THREADS=2 bash scripts/check.sh` | Passed formatting, workspace Clippy with warnings denied, 1,726 passed / 0 failed / 92 ignored over 84 workspace summaries and the separate default-pack repeat |
| `cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1` | 11 passed on the verified tree |
| `cargo test --locked -p lithium-render --example cm_viewer -- --ignored --nocapture --test-threads=1` | Three viewer suites passed |

The initial workspace run with default test concurrency aborted in
`lithium-core` when Windows could not allocate 1,440,000,000 bytes.
The complete script passed with test concurrency limited to two.
Windows excludes two Linux-specific tests, `hud::mem::tests::reads_this_process`
and `work::tests::the_back_tier_runs_idle_below_the_front_unless_kept_level`.
The 11 query and 3 viewer suites are explicitly selected outside the
headless workspace run.
No assertion or test filter in the repository gate was changed.

The Windows Vulkan checks set `WGPU_BACKEND=vulkan` and both
`VK_DRIVER_FILES` and `VK_ICD_FILENAMES` to the process-local
`vk_swiftshader_icd.json` supplied with Chrome 158.0.8127.109.
`vulkaninfo --summary` listed one CPU device, SwiftShader Device
(Subzero). The tests independently require Vulkan and a CPU adapter.
The storage binding, buffer and dispatch limits were 134,217,728 bytes,
268,435,456 bytes and 65,535 workgroups per dimension.

### What the new tests cover

- The first focused execution covered 1,668 records. The final test
  additionally switches registries while retaining the same numeric
  material, revision, window and point bytes. The five queued submissions
  total 1,941 perspective records at 21×13, 33×17, after a same-window
  edit, back at 21×13, and after the registry switch. The centre intersection
  moved exactly from 512 to 511 cm on Z. The test checks stale binding
  rejection, identity changes and the entire inactive tail after shrinking.
- The second test covers 22 records. Seven hits include negative
  crossings, a zero-time start, signed half ties, simultaneous planes,
  maximum displacement and a partial quotient above 511. A finite miss,
  pending region, exhausted allowance, malformed ray and eleven corrupt
  snapshot results yield no point. The corrupt snapshot also tests
  precedence over an invalid ray with an `i32::MIN` component.
- The two-view example checks three submissions with unchanged allocations.
  At final capture it checks **153,600** paired hits and surface outputs
  plus the diagnostic color/status and composed image. Both views contain
  each expected material and misses. Readback is confined to validation.

### Capture regression

Local commands used
`cargo run --locked --release -p lithium-render --example <example> -- <output.png>`.
All three matched the previous checkpoint byte for byte.

| Example | SHA-256 |
|---|---|
| `cm_frame_preview` | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| `cm_perspective_preview` | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| `cm_snapshot_preview` | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

## Hosted execution

[Run 49138219854](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49138219854)
completed successfully on 13 December 2026 at 17:24 UTC. Both job logs
were checked for the exact implementation SHA.

- [Standalone](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49138219854/job/151156825396)
  passed 61 foundation tests and both synthetic benchmarks.
- [Integrated](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49138219854/job/151156824905)
  passed formatting, Clippy, 1,728 workspace tests with 0 failed and 92
  ignored across 84 summaries, and the separate default-pack repeat.
  CPU Vulkan used llvmpipe with LLVM 22.1.2 and Mesa 26.2.4. All 11 query
  and 3 viewer suites passed, including the 1,941 and 22 record checks.
  The frame preview verified 153,600 final records. Both reported hashes
  matched and the pinned orthographic checksum passed. All 57 Metal
  checks passed, including the new shader.

The checkout action emitted a Node.js 20 deprecation warning. Both jobs
completed with Rust 1.100.1. The docs-only follow-up adds the execution
evidence and handoff without changing the tested executable source.

## Local build storage

The system drive ran out of space after testing. The temporary D: test
copy and build cache, local debug cache and release intermediates were
removed. The Windows executables and evidence under `target/` were
retained. Rebuilding with Cargo needs fresh space for dependencies.
On this checkout, run `.\target\release\examples\cm_viewer.exe`
directly with exclusive graphics access.

## Remaining evidence

The RTX 3070 Ti was busy. Hardware execution and performance measurements
require exclusive access. No Apple runtime, live mixed-DPI transition or
driver-loss injection was exercised. Metal translation covers generated
source only. The interactive and legacy paths do not request the new
output. No claim about hardware throughput, lighting or runtime migration
follows from this checkpoint. See [next steps](1cm-next-steps.md).
