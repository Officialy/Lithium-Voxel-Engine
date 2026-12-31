# Registry-checked material verification · 13 December 2026

The implementation on `hard-fork/1cm-foundation` is
[3a9cfc2](https://github.com/Officialy/Lithium-Voxel-Engine/commit/3a9cfc2f5f221afa260f31f827cac87e29fda3d4)
(`3a9cfc2f5f221afa260f31f827cac87e29fda3d4`, tree `e67737f4fa97568aa84097b1100d8831fccb16f3`). The follow-up records evidence only.
See the [material contract](1cm-materials.md), [surface arithmetic checkpoint](1cm-int64-checkpoint.md)
and [session handoff](1cm-next-steps.md).

## What was verified

The new consumer owns the paired Q12 batch and surface reconstruction.
Its immutable table is bound to the upload's complete registry key.
A valid hit samples the table only after checking ID, rational parameter,
material, signed faces and the reconstructed position against the exact
cell. The unlit color preserves alpha. A separate status texture carries
entry signs and availability independently of the color.

Two CPU Vulkan suites check the entire active prefix, comparing geometry
to CPU tree traversal, positions to signed integer reconstruction and the
two textures to the host material reference. Captures are copied before
reuse and read back after grouped submissions.

- Across eight perspective captures, 5,208 hits cover rejection, recovery,
  recoloring, a different registry with the same revision, a geometry
  edit, growth from 17×9 to 65×33 and shrink. Material 17 produces
  `[251,2,3,127]`, then `[5,241,7,0]` in the first registry and
  `[11,13,251,255]` in the second. An edit changes the center ID to 255.
  The inactive tail survives shrinking. Equal-area reshaping and shifting
  the integer anchor both invalidate packet reuse.
- Fourteen additional records cover initial, tied edge and corner hits,
  miss, pending, exhausted budget, invalid ray and seven invalid snapshot
  results. Non-hits are transparent black with distinct status classes.
  A hit with zero alpha is still classified as a hit.
- The 640×240 preview applies two tables in separate submissions. Both
  the handles and the bytes of all 76,800 hits and points remain unchanged.
  The fixture independently checks 153,600 pairs of unlit colors and
  status words using its original RGBA entries and diagnostic face mapping.

## Windows execution

Cargo used `CARGO_TARGET_DIR=D:\Lithium-Build`. Rust and Cargo 1.100.1
ran with dev and test debug info off, incremental compilation disabled
and two test threads. The full gate ran from a Git archive with LF
endings. All 1,410 tracked entries including 22 symlinks matched the
implementation tree byte for byte.

| Command | Result |
|---|---|
| `cargo fmt --all`, `cargo test --locked -p lithium-render --lib cm_gpu::` and `cargo clippy --locked -p lithium-render --all-targets -- -D warnings` | Formatting and Clippy passed, 36 tests passed and 13 software suites were ignored for explicit execution |
| `cargo build --locked --release` and a release build of all six centimetre examples | Passed |
| Git Bash `scripts/check.sh` | Formatting and all-target Clippy with warnings denied passed. Across 84 workspace summaries 1,731 tests passed, 0 failed and 94 were ignored. The separate default-pack check passed |
| `rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs`, `rustc --edition=2024 --test scripts/cm_foundation.rs` with an output path on D and its executable | Formatting passed and all 61 standalone tests passed |
| `python scripts/metal_check.py` with naga-cli 30.0.1 | 59 translation and pattern checks passed, including the new material module and both surface variants |
| `cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::material -- --ignored --nocapture --test-threads=1` | Both material suites passed |
| `cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1` and the corresponding `--example cm_viewer` run | All 13 query suites and 3 viewer suites passed. |

The first Naga translation rejected the reserved WGSL identifier `class`.
Renaming it to `face_kind` fixed parsing. The full repeat passed.
The existing [Windows software driver setup](1cm-int64-checkpoint.md#windows-checks)
selected SwiftShader Device (Subzero), Vulkan CPU, with native Int64
disabled. The viewer timing test ran under load and provides no benchmark
evidence.

## Hosted execution

[Run 49154417383](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49154417383)
passed on the implementation SHA. Both completed job logs identify the
full commit. The follow-up documentation commit changes no tested code.

- [Standalone](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49154417383/job/151208496640)
  passed 61 tests and ran both synthetic benchmarks.
- [Integrated](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49154417383/job/151208496972)
  passed formatting, Clippy, all 84 workspace summaries (1,733 passed,
  0 failed and 94 ignored), the separate pack check and 59 Metal checks.
  The extra Linux cases were `reads_this_process` and
  `the_back_tier_runs_idle_below_the_front_unless_kept_level`.
- CPU Vulkan on llvmpipe (LLVM 22.1.2, Mesa 26.2.4) passed 13 baseline
  suites, then the two surface and two material suites with
  `LITHIUM_CM_TEST_INT64=1`, then three viewer suites. Each native
  repeat and the frame and material previews reported
  `Q12 surface SHADER_INT64 enabled: true`. The frame preview checked
  153,600 complete records. The material capture verified all 76,800
  original pairs and 153,600 color/status pairs.

Both jobs used Rust 1.100.1. GitHub reported a Node 20 deprecation
warning for the pinned checkout action. The jobs completed on Node 24.

## Captures

The Windows release executables in `D:\Lithium-Build\release\examples`
were run with the corresponding output path as their sole argument.
The existing three images retain the previous SHA-256 values.
The hosted run verified the material and orthographic hashes with
`sha256sum --check`. Its reported frame and perspective hashes matched
the Windows files.

| Example | Windows path | SHA-256 |
|---|---|---|
| `cm_material_preview` | `target/material-material.png` | `34bca874e68abb7f39dfb590ccae547d8090472c7a3a91173fb04f5c433be4da` |
| `cm_frame_preview` | `target/material-frame.png` | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| `cm_perspective_preview` | `target/material-perspective.png` | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| `cm_snapshot_preview` | `target/material-snapshot.png` | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

## Hardware boundary

The new `cm_hardware_check` release binary requires an exact, unique
discrete Vulkan adapter name and enabled `SHADER_INT64`. With only
SwiftShader visible, the command below rejected the request with
`no discrete Vulkan adapter named`, as intended.

```powershell
& 'D:\Lithium-Build\release\examples\cm_hardware_check.exe' 'NVIDIA GeForce RTX 3070 Ti'
```

The RTX 3070 Ti (Windows driver 621.47) was busy. During the workspace
and hosted jobs, `nvidia-smi` showed intermittent low utilization, but
Windows GPU engine counters still showed active 3D work from NVIDIA
Broadcast. Four consecutive two-second samples all showed that workload.
A guarded launch required a sustained idle interval with no competing
engine activity. It did not dispatch to hardware. No other application
was stopped. Native Int64 execution was verified on hosted CPU Vulkan
only for this revision.

The check covers Q12 surface correctness. Hardware throughput, Apple GPU
execution, mixed-DPI transitions and injected driver loss remain unverified.
The interactive window still uses diagnostics and the application still
uses 16 cells per metre. This work does not change the R0 baseline gate.
