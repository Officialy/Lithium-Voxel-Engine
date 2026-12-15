# B01/B09 and wide rendering checkpoint · 15 December 2026

Two implementation commits on `hard-fork/1cm-foundation` follow the
[indexed palette checkpoint](1cm-indexed-checkpoint.md). This record
and the [handoff](1cm-next-steps.md) follow in a documentation-only
commit.

| Commit | Tree | Content |
|---|---|---|
| [e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e1e124c) | `baf7619d57d9d040a25f836c224285e485b21c45` | [Full B01/B09 plane](1cm-b01.md) and the native Int64 V2 query |
| [0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0dc1f53d8ab674bfb91e914046aa815b45fc7b2b) | `712d805da869657226ac9d7453b1a51211171e4b` | [Reusable wide batch, surface pass and camera](1cm-wide-render.md), full preview |

## Result

The complete 120 × 120 m three-layer plane is checked at both anchors
on CPU Vulkan with native `SHADER_INT64`. Every pixel of all 24
prescribed orbit views at 198 × 114 matched at both anchors, the CPU
tree with the same minimal probe count, the plane oracle and the CPU
point reference. No physical GPU has run either commit. No timing
was recorded and none is claimed.

## Review

An independent review of the B01/B09 work found no correctness defect
in the V2 shader, adapter or admission code. It found one gap: the CPU
hit distance was not checked against the oracle. `main.rs` now
requires `t_m` to equal the segment length times the oracle fraction
to a relative 10⁻¹². Its smaller findings were fixed before commit:
twin comments, a mixed-palette leaf in the native V2 test, a parity
line computed from counted pairs, the V1 refusal moved out of the
per-segment loop and a transparent `WideRayQ12`. It also noted that
each `WideSnapshotGpu::new` compiles a pipeline.
`WideSnapshotGpu::with_snapshot` now reuses it.

## Local validation

Windows used `CARGO_TARGET_DIR=D:\Lithium-Build`. Windows CPU Vulkan
checks selected the SwiftShader ICD in both driver variables. WSL
selected Mesa lavapipe in both variables and built into
`/mnt/d/Lithium-Build/cm-unlit/target`. Logs, images and build
products stayed outside Git.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p lithium-render --lib cm_
cargo test --locked -p lithium-render --example cm_b01
cargo run --release --locked -p lithium-render --example cm_b01
cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1
cargo run --release --locked -p lithium-render --example cm_b01 -- --software
python -B scripts/metal_check.py
```

```sh
LITHIUM_CM_TEST_INT64=1 cargo test --release --locked -p lithium-render --lib cm_gpu::gpu_tests::wide -- --ignored --nocapture --test-threads=1
LITHIUM_CM_TEST_INT64=1 cargo test --release --locked -p lithium-render --lib cm_gpu::gpu_tests::q12 -- --ignored --nocapture --test-threads=1
cargo run --release --locked -p lithium-render --example cm_b01 -- --software
cargo run --release --locked -p lithium-render --example cm_b01 -- --preview /mnt/d/Lithium-Build/cm-unlit/b01-preview
```

| Check | e1e124c | 0dc1f53 |
|---|---|---|
| Formatting and workspace all-target Clippy | Passed | Passed |
| `cm_b01` example tests | 4 passed, including face totals and the distance oracle | 4 passed, including the wide camera against all orbit packets |
| Windows release `cm_b01` | Passed | Not rerun |
| Metal translation | 63 passed | 64 passed, adding `cm_surface (int64_wide)` |
| SwiftShader explicit suites | 16 passed, including wide refusal | 17 passed, adding wide reuse refusal |
| SwiftShader `cm_b01 --software` | Exits with `Int64Required` | Not rerun |
| WSL native suites | wide 1, q12 3, surface 2, material 4 | wide 2, surface 2, material 4, frame 3 |
| WSL `cm_b01 --software` | 15,053 exact and 15,053 one-probe-short pairs | Not rerun |
| WSL `cm_b01 --preview` | Not available | 24 views, 541,728 pixels |
| `scripts/check.sh` on the LF archive | 1,760 passed, 0 failed, 101 ignored | 1,764 passed, 0 failed, 102 ignored |

The B01 run printed the exposed unit faces per signed axis as
`[1152000, 1152000, 144000000, 144000000, 1152000, 1152000]`, total
292,608,000. The plane has 6,336 roots, 9,412 branches, 430,711
references and 1,898,844 snapshot bytes.

The WSL adapter was `llvmpipe (LLVM 20.1.2, 256 bits)`, driver
`Mesa 25.2.8-0ubuntu0.24.04.2`, with `SHADER_INT64` enabled, a
134,217,728-byte storage binding, a 268,435,456-byte buffer and
65,535 workgroups per dimension. The native records were:

- `Wide Q12 native records: 6 resolved, 7 malformed rays, 3 invalid snapshots`
- `Q12 native and baseline parity: 66 adversarial records`
- `Q12 last-leaf parity: 354 budget records, 11 malformed-selector records`
- `Wide batch reuse: 7 records, translated, retraced, prefix 3, grown to 64`

The B01 parity probes were 18,870, 30,150 and 91,304 for the 2, 10
and 50 m orbits and 17 for the seams, with maxima of 6, 9, 25 and 4.
The preview probes were 675,892, 1,084,094 and 3,284,560 with the
same maxima. The preview took 88 s of wall time, mostly CPU
verification.

The first `check.sh` run on e1e124c failed in the unchanged
`lithium-sim` tests with `memory allocation of 1048576 bytes failed`.
Nine large-lake patch tests were running in parallel while committed
memory exceeded 24 GB. The unchanged rerun passed. The first run
on 0dc1f53 was stopped from outside the session during the workspace
tests. Its rerun limited tests and Rayon to four threads each with
`RUST_TEST_THREADS=4` and `RAYON_NUM_THREADS=4`, and passed. The LF archives
matched the Git trees byte for byte: 1,453 entries for e1e124c and
1,458 for 0dc1f53, each with 22 links.

## Hosted CI

Both jobs of the "Centimetre foundation (CPU)" workflow passed on both
commits: [49427914525](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49427914525) on e1e124c and
[49546747806](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49546747806) on 0dc1f53. Summed over the test-result
lines, the standalone job passed 64 tests both times. The integrated job
passed 1,798 with 101 ignored, then 1,805 with 102 ignored, with zero
failures. Its CPU Vulkan step ran on Mesa with native Int64 and printed:

- `B01/B09 native parity: 15053 exact pairs and 15053 one-probe-short pairs`
- `Wide Q12 native records: 6 resolved, 7 malformed rays, 3 invalid snapshots`
- `Wide batch reuse: 7 records, translated, retraced, prefix 3, grown to 64` (0dc1f53 only)

The workflow does not run `cm_b01 --preview`.

## Not run

- **Physical RTX 3070 Ti.** Twelve samples over 60 s showed
  `nvcontainer` encoding at 17–18%, NVIDIA Broadcast using the 3D
  engine and Stremio decoding video. Total GPU use was 12–18%. Access
  was not exclusive, so no physical dispatch ran. No process was
  stopped.
- **Interactive viewer.** Not run, for the same reason.
- **Windows physical `cm_b01`.** SwiftShader lacks Int64, so the
  Windows parity run only confirms the refusal.
