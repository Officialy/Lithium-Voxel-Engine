# B05 correctness and memory verification · 14 December 2026

[Implementation bc6484e](https://github.com/Officialy/Lithium-Voxel-Engine/commit/bc6484e91e42affb014bd30774aae85882ab657d)
on `hard-fork/1cm-foundation` is `bc6484e91e42affb014bd30774aae85882ab657d`,
tree `7ebb1be80fea523fe5b7aabda1beaf71ab9483d6`. It follows the
[lighting checkpoint](1cm-lighting-checkpoint.md). This record and
the handoff are a separate documentation follow-up.

## What ran

The [B05 example](1cm-b05.md) used seed `0xb05c2026`, a 512³ region
and a known-air neighbor to the west. Each of the two reference scenes
contains 134,217,728 cells. Every packet was compared with exact CPU
traversal, including the smallest successful probe allowance. A smaller
allowance had to report budget exhaustion. The checksum includes all
12 words of every resulting `CmHit`.

| Scene | Interior hits | Exterior hits | Misses | Highest probe count | V1 checksum |
|---|---:|---:|---:|---:|---|
| Checkerboard | 3,584 | 768 | 768 | 260 | `ed74fd3a1f2e0140` |
| Random | 4,096 | 768 | 256 | 9 | `bca1ae4e6f0754f6` |

Both full scenes used 4,161 branches, 266,304 child references and
262,144 leaf occurrences. The checkerboard had 67,108,864 non-air
cells and shared one Binary leaf. The random reference had 133,694,185
non-air cells and 262,144 unique Raw8 leaves. The byte and word
admission checks refused each undersized request and allowed the
exact sizes.

The checkerboard used a 22,103,384-byte upload. The 138,495,320-byte
random pack exceeded the 134,217,728-byte storage limit and was
rejected before GPU buffer construction. All 1,280 repeated queries
on the original checkerboard agreed byte for byte. Four sequential
34,623,896-byte uploads covered the random scene with exactly contained
rays. The CPU reference stayed complete throughout. Each device used
a 268,435,456-byte buffer limit and 65,535 workgroups per dimension.
See [logical memory accounting](1cm-b05.md#bounded-admission-and-memory)
for concurrent payloads, metadata exclusions and allocation limits.

## Windows

All local Cargo output stayed under `D:\Lithium-Build`. The software
checks used the Chrome SwiftShader Vulkan ICD selected through
`VK_DRIVER_FILES` and `VK_ICD_FILENAMES` in the invoking process.

- `cargo test --locked -p lithium-render --example cm_b05` passed all
  five host tests. `cargo clippy --locked -p lithium-render --example cm_b05 -- -D warnings`
  passed. The initial dev build resolved an old core artifact without
  the generation API. `cargo clean --profile dev -p lithium-core`
  refreshed that package's generated dev files. A rebuild and rerun
  passed.
- `rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs`
  passed. Compiling `scripts/cm_foundation.rs` with
  `rustc --edition=2024 --test` and running it passed 64 tests.
  `python scripts/metal_check.py` passed 59 checks. This covers
  translation and shader patterns only.
- Git Bash `scripts/check.sh` ran on an LF archive of tree
  `7ebb1be80fea523fe5b7aabda1beaf71ab9483d6` under `D:\Lithium-Build`.
  The preflight matched all 1,422 tracked entries, including 22
  symbolic links, with zero mismatches. Formatting, all-target Clippy
  with warnings denied, 1,743 workspace tests (0 failed, 98 ignored)
  and the separate default-pack load passed.
- `cargo build --locked --release` passed. Both
  `cargo run --locked -p lithium-render --example cm_b05` and the same
  command with `--release` produced the table above.
- The extra SwiftShader runs on the same LF tree used
  `cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests`
  and `cargo test --locked -p lithium-render --example cm_viewer`,
  each followed by `-- --ignored --nocapture --test-threads=1`.
  All 14 query and six viewer suites passed with the compatibility
  surface arithmetic. SwiftShader reported `SHADER_INT64` disabled.
- Each preview ran with
  `cargo run --locked -p lithium-render --example <name> -- <output.png>`.
  All four PNGs matched the existing SHA-256 checks.

| Example | Windows SHA-256 |
|---|---|
| `cm_frame_preview` | `6fdeccd3ed4f52e6a83f464de6c2de394eb4fec51e0d27d024e38ae4b8c552fb` |
| `cm_material_preview` | `34bca874e68abb7f39dfb590ccae547d8090472c7a3a91173fb04f5c433be4da` |
| `cm_perspective_preview` | `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8` |
| `cm_snapshot_preview` | `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7` |

## WSL release

A private WSL shell sourced
`/mnt/d/Lithium-Build/cm-unlit/software-viewer-env.sh`, selecting
only Mesa lavapipe. Cargo used the separate Linux target subtree under
`D:\Lithium-Build`. The Vulkan CPU adapter identified itself as
llvmpipe, LLVM 20.1.2, 256 bits, Mesa 25.2.8.

```sh
cargo run --locked --release -p lithium-render --example cm_b05
cargo test --locked --release -p lithium-render --example cm_hardware_check native_fixture_on_software_vulkan -- --ignored --nocapture --test-threads=1
```

Both B05 checksums matched Windows. The separate hardware-check fixture
test required and enabled `SHADER_INT64` on the CPU device. It verified
4,941 exact Q12 results and surface records, 1,752 hits, 5,256 component
products exceeding u32 and 9,882 color/status pairs across two tables.
B05 itself uses the existing Q12 traversal shader. Native 64-bit surface
arithmetic is exercised by the separate material check.

## Hosted Linux

[Run 49186462241](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49186462241)
completed successfully. Both job logs identify the implementation SHA
above. The [standalone job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49186462241/job/151311192126)
passed 64 tests and both leaf microbenchmark commands. The
[integrated job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49186462241/job/151311191723)
passed `scripts/check.sh` with 1,745 workspace tests, 0 failed,
98 ignored and a separate default-pack check. The totals exclude that
extra pack invocation and the explicit software runs below.

The hosted CPU adapter was llvmpipe, LLVM 22.1.2, Mesa 26.2.4. All
14 baseline query suites, six viewer suites, seven required native
Int64 cases, both B05 checksums, the oversized binding refusal and
the four preview SHA-256 comparisons passed. The native cases cover
two surface tests, three material tests, one viewer test and the
hardware-check fixture on this CPU adapter. The Naga job step passed
59 translation and pattern checks. GitHub warned that the pinned
checkout action targets Node.js 20 and ran it on Node.js 24.

## Hardware availability and limits

`cargo build --locked --release -p lithium-render --example cm_viewer --example cm_hardware_check`
passed. Running the new checker with the exact NVIDIA name and only
SwiftShader visible correctly returned a nonzero exit with no matching
discrete Vulkan adapter.

Two availability checks on the NVIDIA GeForce RTX 3070 Ti, driver
621.47, read `nvidia-smi` and Windows GPU engine counters. The first
guard sampled 240 times between 00:28 and 00:50 UTC with the prior
release checker available. The second sampled 60 times between 00:52
and 00:58 UTC with the rebuilt checker. Neither observed three consecutive
samples at or below 3% utilization with no active engine. NVIDIA Broadcast,
video encoding and other 3D work were visible. No application was stopped
and no physical check dispatched.

The Windows viewer was built but not exercised on the physical desktop.
Live cursor and focus transitions, mixed-monitor DPI, native Windows
minimize/restore and real driver loss remain unverified on this source.
The earlier private X11 run is recorded separately in the
[lighting checkpoint](1cm-lighting-checkpoint.md). Apple runtime behavior,
target-device performance, B01, B03 and the R0/R4 gates remain open.
The application retains its existing 16 cells per metre.
