# Last-leaf Q12 comparison · 14 December 2026

The tested implementation on `hard-fork/1cm-foundation` is
[ecc632ac80e7cacee96fb63ba273899858a7800c](https://github.com/Officialy/Lithium-Voxel-Engine/commit/ecc632ac80e7cacee96fb63ba273899858a7800c),
tree `1b2d3f4d7f7c2b6d3e4cdb97c42eb136b4f12bac`. The execution record and handoff
follow in a documentation-only commit. The [research notes](1cm-texel-atlas.md)
describe the lookup replay and its limits. The [protocol](1cm-b05-bench.md)
defines the timing boundaries and the [fixture](1cm-b05.md) defines the
three deterministic inputs.

## Decision

Keep last-leaf reuse opt-in. It reduced mean wall time in all five
checkerboard pairs and all five sparse pairs. On random layers the
leaf mean was higher in three of five pairs. The software measurements
support further hardware testing. They do not establish an RTX gain
or a frame rate for the viewer.

## Local checks

Windows used `CARGO_TARGET_DIR=D:\Lithium-Build` and the build's
`cm-tmp` directory. Both Vulkan driver variables pointed to the
Chrome SwiftShader ICD for CPU-only runs. They were scoped to the
process. Generated captures and timings stayed outside Git.

```powershell
cargo fmt --all --check
cargo clippy --locked -p lithium-render --all-targets -- -D warnings
cargo test --locked -p lithium-render --lib
cargo test --locked -p lithium-render --example cm_b05
cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1
cargo build --locked --release -p lithium-render --example cm_b05 --example cm_hardware_check
& "$env:CARGO_TARGET_DIR\release\examples\cm_b05.exe" --full
python -B scripts/test_cm_b05_bench.py
python -B scripts/cm_b05_bench.py --software --compare-leaf --smoke --out D:\Lithium-Build\cm-tmp\leaf-swift-smoke
```

- Passed 201 headless render library tests with 15 ignored and
  13 B05 tests. The standalone `rustc --edition=2024 --test
  scripts/cm_foundation.rs` binary passed 64 tests. All 12 Python
  runner tests passed. Git Bash accepted the workflow shell syntax
  and the embedded Python compiled.
- All 14 explicit CPU Vulkan suites passed. The Q12 variants agreed on
  354 targeted budget records and 11 malformed-selector cases. The
  same-upload root → leaf → root test submitted 130 retained queries,
  checked both pipelines and every hit slot, including the inactive
  tail. All six benchmark smoke runs passed with eight samples each.
- SwiftShader used the fallback comparator. The default binding
  refused the whole random region and the checkerboard survived.
  A second device accepted 138,495,320 bytes. Both traversals agreed
  on 5,120 full-region records and 1,152 cross-layer hits, with
  one-probe-short checks for both sets.
- The initial Windows smoke run and pilot used binaries built before
  the final same-upload guard. Windows full-region and Metal checks,
  Linux native checks and the complete paired suite were repeated or
  run on the clean implementation. The table excludes the preliminary
  pilot numbers in the commit message.
- Git Bash ran `scripts/check.sh` on an LF archive of the Git
  tree. All 1,437 entries, including 22 links, matched the Git blobs.
  The first run failed the 2 ms assertion in
  `session::tests::a_frame_does_not_wait_for_a_long_step` during
  concurrent WSL compilation. After the Linux job finished, the
  unchanged test passed five isolated runs with
  `cargo test --locked -p lithium-core --lib session::tests::a_frame_does_not_wait_for_a_long_step -- --exact --test-threads=1`.
  A second full run on the same verified archive passed formatting,
  workspace Clippy, 1,752 workspace tests with zero failures and 98
  ignored, and the separate default pack check. Both full runs used
  four test and four Rayon threads.
- `python scripts/metal_check.py` passed all 62 translation and pattern
  checks including the native and fallback leaf specializations.

### Native Int64 on software Vulkan

WSL used only Mesa lavapipe. Both driver variables selected
`/usr/share/vulkan/icd.d/lvp_icd.json`, and Cargo used
`/mnt/d/Lithium-Build/cm-unlit/target`. A first shell invocation used
an misquoted output path and failed before compilation. The corrected
commands used absolute paths below the D: build tree.

```sh
cargo build --locked --release -p lithium-render --example cm_b05
/mnt/d/Lithium-Build/cm-unlit/target/release/examples/cm_b05 --full-if-supported
LITHIUM_CM_TEST_INT64=1 cargo test --locked --release -p lithium-render --lib cm_gpu::gpu_tests::q12 -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p lithium-render --example cm_hardware_check native_fixture_on_software_vulkan -- --ignored --nocapture --test-threads=1
```

All three Q12 suites passed, including 66 adversarial records against
the baseline, 354 budget checks and 11 malformed selectors. The
material fixture verified 4,941 results and points, 1,752 hits,
5,256 products exceeding u32 and 9,882 color/status pairs. Native
`SHADER_INT64` was enabled. A 134,217,728-byte binding limit caused
the documented optional full-region skip.

Both local software drivers matched all 15,360 reference records
and all 15,360 reduced-budget records. Each checksum folds all 12
words of each full result, including the probe count.

| Scene | Interior hits | Exterior hits | Misses | Max probes | Checksum |
|---|---:|---:|---:|---:|---|
| Checkerboard | 3,584 | 768 | 768 | 260 | `ed74fd3a1f2e0140` |
| Random layers | 4,096 | 768 | 256 | 9 | `bca1ae4e6f0754f6` |
| Sparse band | 64 | 97 | 4,959 | 314 | `951b9148387fb51c` |

## Hosted checks

[Workflow 49258870582](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49258870582) passed both jobs.
The checked-out revision matched `ecc632ac80e7cacee96fb63ba273899858a7800c`
in both logs. The [standalone job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49258870582/job/151547448975)
passed all 64 tests. The [integrated job](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49258870582/job/151547449525)
passed the 12 Python tests and `scripts/check.sh`, including 1,754
Linux workspace tests with zero failures and 98 ignored, plus the
separate default pack check.

The CPU driver passed 14 explicit query suites and six viewer tests.
The native runs passed three Q12, two surface, three material, one
unlit viewer and one hardware-fixture test on the software ICD.
B05 verified the 15,360 full and reduced-budget pairs, printed the
expected full binding skip and ran all six native benchmark smoke
combinations with timestamps. All four PNG hashes matched. Naga
passed 62 Metal translation and pattern checks. The smoke cases are
excluded from the release measurements.

## Release comparison

The paired suite ran after the local builds and tests finished.
An initial shell guard stopped before launching the runner. Linux
Git status was then checked directly with the same line-ending
setting as Windows. The runner recorded a clean manifest at the
tested revision. The command used the CPU driver and target above.

```sh
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=true GIT_OPTIONAL_LOCKS=0
export CARGO_NET_OFFLINE=true
python3 -B scripts/cm_b05_bench.py --software --compare-leaf \
  --out /mnt/d/Lithium-Build/cm-unlit/leaf-ecc632a \
  --notes "WSL2 CPU-only lavapipe, default host clock policy unchanged, Windows RTX observed in use before comparison, no physical dispatch by this suite. Shared host, no CPU affinity or thermal controls."
```

The host was a Ryzen 9 3900X under WSL2 with 33,609,105,408 bytes
of reported system memory. Rust 1.100.1 built the release binary
with lockfile SHA-256
`737b7d669ad44da63ec621c70a05023d1cf7bcf31838cc4010be19ef0223b4fa`.
The CPU Vulkan adapter was llvmpipe, LLVM 20.1.2, 256 bits,
Mesa 25.2.8-0ubuntu0.24.04.2. It enabled native Int64 and both
timestamp features with a 1 ns period. CPU clocks, thermal throttling
and competing workloads were uncontrolled.

Each row uses 9,000 serial submissions of 5,120 rays. Each fresh
process checked the CPU reference and checksum, warmed up for 300
submissions and measured 1,800. The table gives pooled mean and
nearest-rank p99 in milliseconds. Wall time includes the completion
wait. The device interval brackets four passes on the same software
driver. Setup is the mean pipeline setup time across five processes
and is excluded from both intervals.

| Scene | Start | Wall mean | Wall p99 | Device mean | Device p99 | Setup |
|---|---|---:|---:|---:|---:|---:|
| Checkerboard | Root | 10.488 | 16.937 | 8.870 | 14.881 | 73.970 |
| Checkerboard | Leaf | 8.896 | 11.465 | 7.365 | 9.235 | 135.799 |
| Random layers | Root | 5.749 | 10.065 | 4.246 | 7.857 | 170.505 |
| Random layers | Leaf | 5.606 | 10.014 | 4.138 | 7.472 | 241.390 |
| Sparse band | Root | 9.990 | 13.092 | 8.452 | 10.917 | 87.603 |
| Sparse band | Leaf | 8.915 | 13.045 | 7.417 | 10.778 | 107.052 |

The paired mean wall ratios below divide leaf by root in each round.
Values below 1 favor reuse. Seed 2821 balanced which mode went first
to within one run per scene.

| Scene | Round 1 | Round 2 | Round 3 | Round 4 | Round 5 | Pooled wall change | Pooled device change |
|---|---:|---:|---:|---:|---:|---:|---:|
| Checkerboard | 0.8287 | 0.9243 | 0.9112 | 0.8291 | 0.7686 | −15.19% | −16.97% |
| Random layers | 1.0012 | 1.0219 | 0.9869 | 0.8792 | 1.0049 | −2.47% | −2.53% |
| Sparse band | 0.9326 | 0.8954 | 0.8979 | 0.8434 | 0.8957 | −10.76% | −12.25% |

Round four accounts for most of the pooled random-layer gain.
On sparse rays the mean fell consistently while the wall p99 barely
changed. The leaf process compiles an additional Q12 pipeline. Its
higher average setup cost matters for short runs.

An independent Python check reread all 30 CSVs, verified 54,000
indices and positive device intervals, cross-checked the 15 pair
identities and ratios, and recomputed pooled means, medians, p95,
p99, maxima and low-1% rates. The raw files and manifest remain
under `D:\Lithium-Build\cm-unlit\leaf-ecc632a`. The summary SHA-256 is
`9ecc418387e94cd3ce73b43c986da47a93807affa902e69197683a03caf35856`.

## Physical and interactive limits

The RTX 3070 Ti on driver 621.47 showed 8–79% total activity and
11–18% encoder activity across 48 samples spaced about five seconds
apart. Every sample showed encoding. Later spot checks also showed
activity. No exclusive interval was observed. No physical dispatch,
hardware timing or register and lane profile ran. No other workload
was stopped.

The application, viewer controls and presentation shader did not
change. No new native Windows window, mixed-monitor transition,
forced driver loss or Apple runtime check was performed. Metal
translation alone cannot establish Apple runtime behavior. R0 and
R4 remain open.
