# Unlit centimetre viewer verification · 13 December 2026

The implementation on `hard-fork/1cm-foundation` is
[211d415e319ab2d0ca912a209ab8855b26598c78](https://github.com/Officialy/Lithium-Voxel-Engine/commit/211d415e319ab2d0ca912a209ab8855b26598c78),
tree `afffb6acdd7f6a8f408719042b0d18b2e369a8b8`. Both hosted job logs identify this
commit. The Windows archive matched all 1,414 entries, including 22
symlinks, before the full gate began. Later working-tree changes have
their own verification requirements in the [handoff](1cm-next-steps.md).

## Interactive path exercised offscreen

The viewer starts with a single Q12 packet and hit batch. V attaches
the [registry-checked material output](1cm-materials.md) to that trace.
P changes the selected table. Diagnostic and material presentation share
a camera and the same fixture geometry.

- `unlit_viewer_switches_reuses_and_recovers_across_formats` compared
  the presented pixels against the CPU for RGBA8 UNORM and BGRA8 sRGB.
  It checked each hit against exact traversal, each active material
  point against integer reconstruction and both underlying textures
  against the host mapping. A foreign table proposed together with a
  bar edit and resize preserved the last accepted image.
- Camera sizes included 65×49, growth to 93×67 while the material view
  was hidden, a 67×93 reshape and shrink. The test checked hit and
  point reuse across palette and mode switches, edits using retained
  packets, missing data and the one-probe budget.
- The presentation test scaled 17×11 inputs to 31×19 on RGBA and BGRA
  UNORM and sRGB targets. It checked 2,356 presented pixels against a
  source-coordinate reference, including zero alpha, tied faces,
  invalid records, miss, pending and exhausted probes.
- The lazy material test rejected an unrelated registry before allocation,
  invalidated results for a distinct upload with matching metadata and
  retained buffers across mode changes.

These comparisons exercised the frame owner, compute passes and actual
fullscreen shaders in offscreen textures. Window events, the desktop
compositor and the physical GPU were outside those tests.

## Windows checks before the pause

Build output used `D:\Lithium-Build`. Dev and test debug info and
incremental builds were disabled. The Vulkan loader for the software
tests selected SwiftShader Device (Subzero), CPU, with Int64 disabled.

| Command or check | Result |
|---|---|
| `cargo fmt --all -- --check` and `cargo clippy --locked -p lithium-render --all-targets -- -D warnings` | Passed |
| `cargo test --locked -p lithium-render --lib cm_gpu::` | 36 passed, 14 ignored for explicit execution |
| `cargo test --locked -p lithium-render --example cm_viewer` | 15 passed, 5 ignored |
| `cargo test --locked -p lithium-render --example cm_viewer -- --include-ignored --nocapture --test-threads=1` | All 20 passed, including five CPU Vulkan suites |
| `cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1` | All 14 passed |
| `rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs` and `rustc --edition=2024 --test scripts/cm_foundation.rs` with an explicit output on D | Formatting passed and the executable passed 61 tests |
| `python scripts/metal_check.py` | 59 translation and pattern checks passed |
| `cargo build --locked --release -p lithium-render` naming all six centimetre examples | Built the viewer, hardware checker and material, frame, perspective and snapshot previews |
| `cargo build --locked --release` | Interrupted during workspace compilation |
| Git Bash `scripts/check.sh` on the LF archive | Formatting and Clippy finished. Interrupted during test compilation. No complete local workspace or pack result |
| WSL `cargo build --locked --release -p lithium-render --example cm_viewer` | Interrupted before the virtual window check |

## Hosted checks

[Run 49162797135](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49162797135) passed on Rust 1.100.1.

- [Standalone](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49162797135/job/151235389047) passed 61 tests
  and completed the leaf codec and store benchmark programs.
- [Integrated](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49162797135/job/151235389404) passed
  `scripts/check.sh`. Its 84 workspace summaries before the separate
  default-pack check totalled 1,734 passed, 0 failed and 97 ignored.
  The pack check and all 59 Metal translation and pattern checks passed.
- CPU Vulkan used llvmpipe with LLVM 22.1.2 and Mesa 26.2.4. The baseline
  runs passed 14 query suites and five viewer suites. With
  `LITHIUM_CM_TEST_INT64=1`, both surface tests, all three material tests
  and the unlit viewer test passed again. The viewer logged
  `Unlit viewer SHADER_INT64 enabled: false` and then
  `Unlit viewer SHADER_INT64 enabled: true`. Frame and material previews
  also reported native shader Int64 enabled.
- GitHub reported a Node 20 deprecation warning for the pinned checkout
  action and ran it on Node 24.

## Capture evidence

Each Windows release example took the output path below as its argument.
The material preview verified 76,800 unchanged hit and point pairs and
153,600 color/status pairs. The frame preview checked 153,600 final
hits, surface records, colors and status words. The four hashes match
the [previous checkpoint](1cm-material-checkpoint.md). The hosted
workflow checked the material and orthographic hashes directly. Its
printed frame and perspective hashes matched the Windows captures.

| Example | Windows path | SHA-256 |
|---|---|---|
| `cm_material_preview` | `target/unlit-material.png` | `34bca874e68abb7f39dfb590ccae547d8090472c7a3a91173fb04f5c433be4da` |
| `cm_frame_preview` | `target/unlit-frame.png` | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| `cm_perspective_preview` | `target/unlit-perspective.png` | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| `cm_snapshot_preview` | `target/unlit-snapshot.png` | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

## Outstanding execution

The CPU-only ICD correctly rejected the named discrete adapter request.
An exclusive RTX 3070 Ti interval was unavailable. The activity check
stopped without dispatching hardware work. The named checker in
`211d415` covers surface reconstruction and wide products. The window
exercise was interrupted before it could run on this revision.

The [lighting and recovery checkpoint](1cm-lighting-checkpoint.md)
records the later two-table checker, directional presentation and
interactive window results on `779d958`. The four preview hashes
above describe the original captures only.
