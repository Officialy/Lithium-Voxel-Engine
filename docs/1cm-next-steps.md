# Centimetre development — next steps and session handoff

## Direct compact camera rays · 31 December 2026

- Committed and pushed [bfd243b](https://github.com/Officialy/Lithium-Voxel-Engine/commit/bfd243bedfe47ef28c4eb41d44c88f5c0fae23e4)
  on `hard-fork/1cm-foundation`, tree `b0660320d70d223d8c3f6e3c4039725a9ffe0566`.
  This handoff and the [execution checkpoint](1cm-showcase.md#direct-camera-execution-checkpoint)
  are the only follow-up changes. PR 1 remains a draft. No generated
  files or unrelated edits are included.
- Run `& 'D:\Lithium-Build\cm_showcase.exe' --direct --scene 3 --fullscreen --resolution 1440p`.
  Use 5 for city, 8 for random slab or 9 for B06. F2 shows ray
  uploads. Without `--direct` the original expansion path remains
  active. Both paths send 16 bytes per pixel. Direct traversal and
  reconstruction read a 32-byte shared header and active deltas,
  saving 168.75 MiB plus 16 bytes of reserved storage at 1440p.
- Windows and WSL `cargo build --locked --release -p lithium-render --example cm_showcase`
  passed. The installed Windows binary matched the build. The
  previous executable is `D:\Lithium-Build\cm_showcase-532f04b.exe`.
  `cargo test --locked -p lithium-render --example cm_showcase`
  passed 39 tests and `--lib direct` passed three. Fixed the initial
  Clippy slice warnings. Strict Clippy and all 69
  `python -B scripts/metal_check.py` translations passed.
- Windows `scripts/check.sh` passed on the verified LF archive with
  1,868 workspace tests, zero failures, 103 ignored and a separate
  pack check. [Hosted CI](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/53002702703)
  passed on the same implementation, including 72 standalone tests,
  1,870 workspace tests, software Vulkan and Metal translation.
- `--verify` and `--verify-hd` with `--hardware 'NVIDIA GeForce RTX 3070 Ti'`
  matched all 37 reference PNGs. With `--software` they matched
  36 PNGs. The 128 MiB software binding limit excludes 1440p.
  WSL also passed three ignored wide tests with native Int64 and
  the private 1080p Xvfb motion, resize and repair check. Physical
  Windows interaction, mixed DPI and Apple GPU execution remain open.
- Competing training delayed the RTX checks. A supplemental CPU-only
  replay completed three cases before being stopped for RTX timing.
  Two full `--bench --scene all --hardware 'NVIDIA GeForce RTX 3070 Ti'`
  runs then passed all camera and image comparisons on the RTX.
  [Mean and p99](1cm-showcase.md#direct-camera-timing) both improved
  in each run for random slab and B06 at 1080p and 1440p. The forest
  and city results leave promotion open. No user decision is needed.
  See [next actions](#next-actions-and-acceptance).

## Compact showcase camera upload · 29 December 2026

- Branch `hard-fork/1cm-foundation`, [implementation 532f04b](https://github.com/Officialy/Lithium-Voxel-Engine/commit/532f04b585c6e78c655c3d8107aded20064eeb4a),
  tree `8552c0687d0d8752558b63a0d0ed63932773b2f9`. Committed and pushed.
  This handoff and the [checkpoint](1cm-showcase.md#compact-upload-execution-checkpoint)
  are the only documentation follow-up. The existing PR stays in draft.
- Run `& 'D:\Lithium-Build\cm_showcase.exe' --fullscreen --resolution 1440p`
  or select 1080p. **F2** shows CPU samples and upload size. A changed
  view sends a 48-byte template plus 16 bytes per pixel. A GPU pass
  restores the 48-byte V2 packets. Edits reuse the expanded rays.
  The window and native Int64 requirements are unchanged.
- After fixing a missing resolution import, the release build
  `cargo build --locked --release -p lithium-render --example cm_showcase`
  passed on Windows and WSL. The installed release hash matched.
  `cargo test --locked -p lithium-render --example cm_showcase` passed
  38 tests and `--lib camera_expansion` passed the shader layout test.
  Focused Clippy and all 67 `python -B scripts/metal_check.py` checks passed.
- `--verify` and `--verify-hd` with `--hardware 'NVIDIA GeForce RTX 3070 Ti'`
  and `--software` matched 37 RTX and 36 WSL captures respectively.
  The 128 MiB software limit excluded 1440p. A private Xvfb session
  checked 1080p, F2, motion, fullscreen restore, cycling and repair.
  Native Windows interaction and mixed-monitor moves remain open.
- Two `--bench` runs with the hardware selector improved all 600
  measured pairs. The [timing results](1cm-showcase.md#measured-upload-cost)
  record wall time, extra storage and desktop activity. Hosted
  [CI](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/52546075104)
  passed on the implementation revision, including the full workspace
  gate and software Vulkan packet tests.
- Windows `scripts/check.sh` passed uninterrupted on the verified LF
  archive, with two Cargo jobs, two Rayon workers and one test thread.
  Formatting, Clippy, 1,865 tests and the separate built-in pack check
  passed. Zero failed and 103 were ignored. The [hosted and local
  results](1cm-showcase.md#compact-repository-checks) cover the same
  source. Generated files remain under `D:\Lithium-Build`. No unrelated
  changes remain. See [next actions](#next-actions-and-acceptance).

## Camera generation and motion replay · 27 December 2026

- Branch `hard-fork/1cm-foundation`, [dacf177](https://github.com/Officialy/Lithium-Voxel-Engine/commit/dacf177afb1d15609515aa7704d9c95f61010797),
  committed and pushed. The [motion checkpoint](1cm-showcase.md#motion-execution-checkpoint)
  records the test counts, limitations and split Windows verification.
- `cargo test --locked -p lithium-render --lib tick_encoder` and 37
  showcase tests passed. Clippy passed for the affected examples.
  `cargo build --locked --release -p lithium-render --example cm_showcase`
  passed on Windows and WSL. The release copy matched the Windows build.
  Both `--verify` and `--verify-hd` passed on RTX and software Vulkan.
  The full Linux `scripts/check.sh` passed on the exact source.
- **F2** shows sampled CPU work. `--bench --hardware 'NVIDIA GeForce RTX 3070 Ti'`
  showed faster exact CPU generation at all three sizes. Staging the
  48-byte rays dominated the remaining cost. Test a compact camera upload
  with byte-equal GPU reconstruction and paired measurements next.

## Native 1080p and 1440p · 16 December 2026

- Branch `hard-fork/1cm-foundation`, [implementation 48be341](https://github.com/Officialy/Lithium-Voxel-Engine/commit/48be341f83f46c023a9d8be4194a4d565a4bb4a8),
  tree `2d9f9c3bf080b55ed38d24243b2e6b12af1c0390`. Committed, pushed and matched
  to the remote branch. This handoff and the [HD checkpoint](1cm-showcase.md#hd-execution-checkpoint)
  are the only follow-up changes. [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains in draft.
- Run `& 'D:\Lithium-Build\cm_showcase.exe' --fullscreen --resolution 1440p`
  or use `1080p`. **F11** toggles borderless fullscreen. **I** cycles
  the preset. The HUD distinguishes the selected limit and actual
  ray grid. The default stays at 360p. Packet capacity grows on
  demand, and centre picks now have even-sized verification coverage.
- `cargo test --locked -p lithium-render --example cm_showcase --example cm_viewer`
  passed 31 showcase and 19 viewer tests with seven viewer GPU tests
  ignored. Clippy passed on both examples with warnings denied.
  `cargo build --locked --release -p lithium-render --example cm_showcase`
  passed on Windows and WSL. The release copy and Cargo binary matched.
- `--verify-hd` on the RTX 3070 Ti passed both native HD sizes and
  resize recovery, 5,876,202 pixels and 22,879 CPU rays. A competing
  desktop application delayed one attempt. No benchmark was run.
  Software Vulkan initially refused the 1440p binding. Its 128 MiB
  limit now produces an explicit skip and the verified 1080p path.
  Hardware verification still requires both sizes. See the
  [device results](1cm-showcase.md#native-frame-checks).
- The software `--verify` regression covered 11 scenes and 33 views.
  A [private X11 session](1cm-showcase.md#window-behaviour) verified
  native 1080p fullscreen, F11 restore, cycling and B06 repair.
  Native Windows fullscreen, physical mixed-DPI moves, forced driver
  loss and Apple hardware remain untested.
- An initial format check identified wrapping in the shared display
  setup. After rustfmt, `scripts/check.sh` passed on the verified LF
  tree with three Cargo jobs and one test thread. Windows passed
  1,856 workspace tests with zero failures and 103 ignored, then
  loaded the default pack. The standalone Rust tests, B05 parser
  and Metal checks passed 72, 12 and 66 checks respectively.
- Both [hosted jobs](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49912315151)
  passed for `48be341` with 1,858 Linux workspace passes, zero failures
  and 103 ignored. Software results matched the two local suites.
  [Full verification](1cm-showcase.md#full-verification) records the
  source and limits. Build outputs remain outside Git under
  `D:\Lithium-Build`. No unrelated changes remain.

See [next actions and acceptance](#next-actions-and-acceptance).

## Interactive 1 cm showcase · 16 December 2026

| Item | Verified state |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Implementation | [6e6021e](https://github.com/Officialy/Lithium-Voxel-Engine/commit/6e6021e17fd872d48ab47dbd86d2b731679b6e88), tree `5321eb45cad7c2262086f258101bc7353d86bd89` |
| Publication | Pushed and matched to the remote branch. This handoff and the [execution checkpoint](1cm-showcase.md#execution-checkpoint) follow in a separate documentation commit. [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains in draft. |

The [showcase](1cm-showcase.md) opens on B06. Use **Tab** for all 11
scenes, **X** to split and rejoin, **G** then **J** for the bore, and
**1** then **O** for the 50 m plane. Each scene retains its edit history
for the session. Freehand changes suspend B06's structural tools until
undone or reset. Switching scenes regenerates the selected world in
the background. A new compact snapshot replaces the entire active
upload on a geometry change.

Run the previous Windows build for this checkpoint with
`& 'D:\Lithium-Build\cm_showcase-6e6021e.exe'`. For a fresh build, set
`$env:CARGO_TARGET_DIR = 'D:\Lithium-Build\b06-windows-target'`
and run `cargo run --locked --release -p lithium-render --example cm_showcase`.

### Validation of 6e6021e

- `cargo test --locked -p lithium-render --example cm_showcase` passed
  26 tests. The B01, B04, B05 and viewer examples passed 18, 22, 13
  and 19 tests respectively. Seven viewer GPU tests were ignored in
  the CPU run. `cargo clippy --locked -p lithium-render --examples -- -D warnings`
  passed.
- `cargo build --locked --release -p lithium-render --example cm_showcase`
  on Windows and WSL produced the builds used for
  [hardware and software verification](1cm-showcase.md#release-and-device-checks).
  Both `--verify` runs passed 33 views, 1,775,657 pixels and 7,031 CPU
  rays on native Int64 Vulkan. Hardware checks waited for the unrelated
  GPU workload to clear and valid telemetry. No performance run.
- A [CPU replay](1cm-showcase.md#camera-comparison) traced 15 larger
  differences in shaded pixels to platform rounding in the initial
  camera angles. With matching angles the maximum per-channel
  difference was one. The [window tests](1cm-showcase.md#window-checks)
  passed under Xvfb at 100% and 150% scale, including switching all
  scenes, B06 repair, editing, focus loss and resizing.
- `scripts/check.sh` passed on a verified LF archive of the implementation
  tree with `RUST_TEST_THREADS=1`. Windows passed 1,851 workspace tests,
  zero failed and 103 were ignored. The default pack loaded.
  `rustc --edition=2024 --test scripts/cm_foundation.rs` and its test
  binary passed all 72 tests. `python -B scripts/test_cm_b05_bench.py`
  passed 12 tests and `python -B scripts/metal_check.py` passed 66 checks.
- Both jobs of [run 49896046327](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49896046327)
  passed on `6e6021e`. Linux passed 1,853 workspace tests with zero
  failures and 103 ignored. All 72 standalone tests, the pack check,
  software Vulkan and 66 Metal checks passed. Hosted llvmpipe matched
  all 34 showcase result lines including the summary.

Only the checkpoint and this handoff follow the implementation.
Generated files stay under `D:\Lithium-Build`. No unrelated changes
remain. The random scene includes the first 128 cm slab. Interactive
Windows presentation, movement between physical displays, forced
driver loss and Apple GPU execution remain untested for the showcase.
There is no dynamic collapse, persistence or runtime density change.
See [next actions](#next-actions-and-acceptance).

## Full B06 building · 16 December 2026

| Item | Verified state |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Implementation | [c3e5fc5](https://github.com/Officialy/Lithium-Voxel-Engine/commit/c3e5fc5bc96897c3e9c366afcfb7b9b09b4712d1), tree `e0f3a7c15cc9dda9eec7ed58bc8006718686fe74` |
| Publication | Pushed and matched to the remote branch. The [execution checkpoint](1cm-b06.md#execution-checkpoint) and this handoff follow in a documentation-only commit. [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains in draft. |
| Hosted checks | Both jobs of [run 49850003110](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49850003110) passed for `c3e5fc5`. Linux had 1,827 workspace passes, zero failures and 103 ignored. All 72 standalone tests and 65 Metal checks passed. Hosted llvmpipe 26.2.4 matched all 25 full-building result lines. |

`cm_b04 --b06` exercises a two-storey 20 × 10 × 8 m building at two
world positions. A 1 cm² bore clears 16 wall cells. A through-cut
removes a 16 cm partition and the slab intersections, leaving two
six-face components of 78,931,952 and 78,931,968 cells. Both repairs
restore their reference exports exactly. Repeating an edit changes
neither the revision nor the uploaded buffers. The V1 cache compares
immutable region roots and registries, including when cell counts
stay constant. The smaller `--destructible` regression remains.

### Validation of c3e5fc5

- The initial `--b06` CLI test failed before implementation.
  `cargo test --locked -p lithium-core cm_tree` passed 30 tests and
  `cargo test --locked -p lithium-render --example cm_b04` passed 22.
  Targeted Clippy, 72 tests compiled with
  `rustc --edition=2024 --test scripts/cm_foundation.rs` and all
  12 tests from `python -B scripts/test_cm_b05_bench.py` passed.
- Windows Git Bash ran `scripts/check.sh` on an LF archive matching
  all 1,490 entries of the implementation tree, including 22 links.
  The first run with four test threads stopped in `lithium-sim`
  when a 1 MiB allocation failed. The full retry with
  `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=2` and
  `CARGO_BUILD_JOBS=2` passed formatting, workspace Clippy, 1,825
  workspace tests with zero failures and 103 ignored, and the separate
  default pack check. Both logs are under `D:\Lithium-Build` as
  `gate-b06-full.log` and `gate-b06-serial.log`.
- `cargo build --locked --release -p lithium-render --example cm_b04`
  initially used a stale Windows core artifact. Cargo refused a
  package clean without a cache tag. A fresh target directory at
  `D:\Lithium-Build\b06-windows-target` resolved it. Windows ran
  `--b06` and `--b06 --hardware "NVIDIA GeForce RTX 3070 Ti"`.
  The first GPU preflight deferred dispatch until clocks settled.
  WSL ran `--destructible --software` and `--b06 --software`.
  The workflow's 15 smaller-building and 25 full-building log
  checks passed locally using Git Bash.
- Windows and WSL ran [the ten-minute script](1cm-b06.md#ten-minute-churn)
  with `--b06 --churn` and the same Vulkan selectors. The two runs
  completed 52,564 edits. Every stage repeated its expected tree and
  buffer counts. Both Vulkan paths matched on all 25 result lines.
- A Windows `--b06 --churn` control without GPU uploads added 54,176
  edits. `python -B D:\Lithium-Build\b06-c3e5fc5-verify.py` checked
  all 106,740 rows and recomputed the period percentiles. Independent
  component counts agreed across all five preflights. See the
  [process memory comparison](1cm-b06.md#process-memory) for the
  roughly 7 MiB working set increase during the RTX run.

All build and measurement output stays under `D:\Lithium-Build`.
The logs and raw CSVs are in `b06-full-rtx`, `cm-unlit` and
`b06-full-cpu`. No unrelated or generated changes remain in the
checkout. No shader, interactive viewer or application changes.
Apple hardware and interactive checks were outside this headless
run. See [next actions](#next-actions-and-acceptance).

## Compact B01 preview · 16 December 2026

| Item | Verified state |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Implementation | [2937626](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2937626d5e9d5ab975105e287a8fe8e522c470f9), tree `905f97d207046f94dcf22226bdc5005fb30601c7` |
| Publication | Pushed and verified against the remote branch. This handoff and the [B01 checkpoint](1cm-b01-checkpoint.md) follow as a documentation-only commit. [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains in draft. |
| Hosted checks | Both jobs of [run 49839011273](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49839011273) passed for `2937626`. Linux had 1,818 workspace passes, zero failures and 103 ignored. The 19 B01 log checks against local results, all six PNG hashes and 65 Metal checks passed. |

The [compact plane](1cm-b01.md#compact-plane-storage) now feeds
`cm_b01 --preview` and `--time`. Both buffers hold 26,604 bytes each,
down from 1,898,844. Untimed parity also uploads the copied reference
at both anchors. It requires exact records at full budget and with
one fewer probe. The CPU report counts shared branches once per
stored record. The interactive viewer still uses narrow windows.

### Validation of 2937626

- The size test failed against the copied default before integration.
  `cargo test --locked -p lithium-render --example cm_b01` then passed
  18 tests. Targeted Clippy, 71 standalone Rust tests from
  `scripts/cm_foundation.rs` and 12 tests from
  `python -B scripts/test_cm_b05_bench.py` passed.
- Windows Git Bash ran `scripts/check.sh` on an LF archive matching
  all 1,486 entries of the implementation tree, including 22 links.
  Formatting, workspace Clippy and the default pack check passed.
  Workspace tests had 1,816 passes, zero failures and 103 ignored.
- `cargo build --locked --release -p lithium-render --example cm_b01`
  built the Windows and WSL executables under `D:\Lithium-Build`.
  The two `--measure` reports agreed on all 44 lines.
  WSL llvmpipe ran `--software` and `--preview DIR` twice. All ten
  workflow log checks and six image hashes passed locally. An initial
  wrapper for the repeat lost the output directory during shell
  expansion. Explicit WSL paths fixed it.
- Windows ran `cm_b01 --hardware "NVIDIA GeForce RTX 3070 Ti"` and
  the same selector with `--preview DIR` and twice with `--time`.
  Native Vulkan Int64 matched all 15,053 pairs and 15,053 short
  replays across both layouts. Each preview checked 541,728 pixels
  at both anchors. The 50 m orbit had 109,152 hits, 71,424 misses
  and 3,284,535 probes. All six PNGs matched the copied references
  and llvmpipe. See the [execution record](1cm-b01-checkpoint.md)
  for hashes, host conditions and timings.

Logs and images remain under `D:\Lithium-Build` in
`b01-verified-rtx`, `b01-integration-software`,
`b01-integration-validation`, `cm-unlit\b01-integration.log`,
`b01-integrated-windows.log` and `gate-b01-compact.log`.
No generated files or unrelated changes remain in the checkout.
No shader or application changes were needed. No Apple GPU or
interactive viewer checks ran. See [next actions](#next-actions-and-acceptance).

## B06 test building · 16 December 2026

| Item | Verified state |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Implementation | [22b6a1f](https://github.com/Officialy/Lithium-Voxel-Engine/commit/22b6a1f3094dd1f65faf4f69f666a9f3f79297f2), tree `9f809e3175c4d2774781d37f6b6dab535fe28444` |
| Publication | Pushed and checked against the remote branch. This handoff follows as a documentation-only commit. No other local changes. [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains in draft. |
| Hosted checks | Both jobs passed for the previous [9deee56 run](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49672747214). The next commit, `114f9aa`, changed only this file. Both jobs passed for [22b6a1f](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49814357097), including workspace tests, software Vulkan and 65 Metal checks. All 20 hosted B06 result lines matched the local Vulkan run. |

[The B06 example](1cm-b06.md) reuses the B04 test building. The drill
clears eight wall cells in one region. The cut clears 68,640 floor
cells across four regions. Each repair reverses one change. Tests
recheck old snapshots, reject stale revisions and require recovery
after a failed cache update. Every immediate repeat leaves the
revision and all root uploads unchanged.

### Checks on the implementation

- The CLI regression failed before `--destructible` existed.
  `cargo test --locked -p lithium-render --example cm_b04 --example cm_b03 --example cm_b01`
  passed 14, 10 and 15 tests respectively. Targeted Clippy and formatting passed.
- Windows Git Bash ran `scripts/check.sh` from an LF archive matching
  all 1,486 Git tree entries, including 22 links. Formatting, workspace
  Clippy and the default pack check passed. Workspace tests had
  1,813 passes, zero failures and 103 ignored tests.
- `rustc --edition=2024 --test scripts/cm_foundation.rs` and its test
  binary passed all 71 tests. `python -B scripts/test_cm_b05_bench.py`
  passed all 12 tests.
- WSL release runs of `cm_b03 --software`, `cm_b04 --software` and
  `cm_b04 --destructible --software` passed on CPU Vulkan with
  llvmpipe, LLVM 20.1.2, Mesa 25.2.8 and `SHADER_INT64`.
  The workflow's four B03/B04 and 15 B06 checks matched the log.
  All five B06 states matched across both anchors for 56,518 wide
  rays each, including the one-probe-short replay. Each lookup pass
  checked 89,868 cells per anchor. V1 root traffic for the drill and
  cut was 5,312 and 21,012 bytes per anchor. The separate V2 checks
  uploaded complete windows. See [the traffic table](1cm-b06.md#what-gets-uploaded).
- The RTX 3070 Ti matched the B06 results, including every root byte
  count and probe total. The native B01/B09 check matched all 15,053
  ray pairs and one-probe-short replays. The B03 tree and forest and
  both B04 scenes reproduced their previous exact results.
  No shader source changed. Metal translation passed on hosted Linux.
  No Apple GPU runtime checks ran.

### Hardware verification

The earlier independent GPU run had ended before the hardware checks.
Windows GPU engine samples showed desktop activity only. The release
programs selected `NVIDIA GeForce RTX 3070 Ti`, Vulkan driver 621.47
and native `SHADER_INT64`. Each of these calls used the suffix
`--hardware "NVIDIA GeForce RTX 3070 Ti"` and the build directory
`D:\Lithium-Build\release\examples`.

- `cm_b01` and `cm_b01 --time`
- `cm_b03` and `cm_b03 --forest`
- `cm_b04`, `cm_b04 --city` and `cm_b04 --destructible`

The first repeat stopped before dispatch on a desktop load spike.
It restarted after three consecutive quiet samples. GPU clocks were
unlocked. Each timing used 100 warmup and 300 measured rounds per set.
The table reports nearest-rank device medians for the full ray sets.
Use the recorded clock samples as context. Small differences do not
establish a speedup.

| Scene and export | Run 1 (ms) | Run 2 (ms) |
|---|---:|---:|
| B01 orbit, per occurrence | 0.1055 | Not run |
| B03 forest, shared | 2.2088 | 2.2098 |
| B03 forest, compact | 2.1944 | 2.1944 |
| B04 building, per occurrence | 0.1638 | 0.1638 |
| B04 building, shared | 0.1638 | 0.1638 |
| B04 building, compact | 0.1618 | 0.1618 |
| B04 city, shared | 0.2836 | 0.2836 |
| B04 city, compact | 0.2806 | 0.2806 |

Sustained desktop activity prevented a second quiet B01 timing run
and a new paired B05 suite. The installed tools did not include Nsight
Graphics. Shader registers, spills and active lanes remain unmeasured.
No traversal default changed. Hardware logs and clock samples are in
`D:\Lithium-Build\b06-rtx-22b6a1f`.

### CPU edit times

One Windows release run of `cm_b04 --destructible` on a Ryzen 9 3900X
with 64 GiB RAM, Windows build 28120, used 100 warmups and 300 timed
transactions per operation. Nearest-rank percentiles cover the edit
calls only. Other workloads were active. These are single-run samples.

| Operation | p50 (ms) | p99 (ms) |
|---|---:|---:|
| Drill | 0.0246 | 0.0352 |
| Floor cut | 0.1766 | 0.2372 |
| Repair floor | 0.1196 | 0.1580 |
| Repair wall | 0.0247 | 0.0367 |

### B01 compact export experiment

A separate archive of `22b6a1f` under `D:\Lithium-Build\b01-probe-22b6a1f`
added a temporary comparison example. It timed `export` and
`export_compact` on the same snapshot in alternating order. Each
anchor had 100 warmup and 300 measured pairs in WSL release mode.
Verification and buffer creation ran outside each CPU timer.

| Export | Branches | Child references | V2 bytes | Near p50 / p99 (ms) | Far p50 / p99 (ms) |
|---|---:|---:|---:|---:|---:|
| Per occurrence | 9,412 | 430,711 | 1,898,844 | 5.603 / 7.800 | 5.283 / 7.096 |
| Compact | 13 | 247 | 26,604 | 3.936 / 5.454 | 3.684 / 4.931 |

The repeated plane shares branch subtrees even with zero mixed leaves.
Both forms retained all 6,336 roots. The 15,053 packet pairs and
full-budget hit records matched on llvmpipe, and both forms passed the
one-probe-short replay. Each preview verified 541,728 pixels across
24 views at both anchors. All six material and diagnostic PNGs matched
by SHA-256 between forms on llvmpipe.

The first Windows experiment stopped during CPU setup when another
Cargo process started. The retry checked both forms on the RTX.
All 15,053 pairs and their short replays passed for each form. The
copied preview completed, as did the compact 2 m and 10 m orbits.
An independent GPU job restarted, so the monitor stopped the optional
comparison before the compact 50 m orbit finished. All ten completed
PNGs matched their software references. That experiment left the
repository's B01 export path unchanged. The compact integration
above completed the missing 50 m check.

Builds, captures and logs stay under `D:\Lithium-Build`, including
`b06-validation.log`, `cm-unlit\b06-verified.log`, `gate-b06-edits.log`
and the experiment's `run.log` and `preview.log`.

### Resume

The next B06 geometry tests are independent of the outstanding shader
profile.
See [the ordered work and acceptance criteria](#next-actions-and-acceptance).

## Scene verification checkpoint · 15 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Reviewed base | `cba3935650e5aacbe3189e58ab89a67bf0bdc4a7`. Both jobs of [hosted run 49667069526](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49667069526) passed on this base |
| Implementation | [d599875](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d5998755140998aed34b089cd3b7db35c12f2144), tree `6b9a36d29d15769335e87b06a04d5ec40612ea1e` |
| Publication | Pushed the implementation and [its verification record](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9deee56074d2bbc545b120340636de71fd530a88) to `origin/hard-fork/1cm-foundation`. `git ls-remote` confirmed `9deee56` and the working tree was clean. [Hosted run 49672747214](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49672747214) started for that revision. |

The [B03/B04 checker](1cm-b03.md#native-parity) now requires the CPU
to reproduce the result at the reported probe count and exhaust its
budget with one fewer. A two-root miss reported as one probe passed
the old checker. The regression failed before the fix and passed
afterwards. The checker also rejects incomplete readbacks and malformed
miss or budget records. [B04 tests](1cm-b04.md#checks) now cover floor
slabs and pin the six seam entries for both scenes.

[B01 timing](1cm-b01.md#device-timing) retains the original verified hits
and packets and checks the orbit digest. Future B01/B03/B04 runs use
B05's nearest-rank convention. Historical B01/B03/B04 timings retain
their upper medians. [Compact export](1cm-tree.md) no longer retains an address
entry for every source branch.

### Local verification

- `cargo test --locked -p lithium-core --lib cm_tree` passed 29 tests.
  The `cm_b01`, `cm_b03` and `cm_b04` example tests passed 15, 10 and 12.
  `rustc --edition=2024 --test scripts/cm_foundation.rs` and its test
  executable passed all 71 standalone tests.
- Windows Git Bash ran `scripts/check.sh` on an LF archive matching all
  1,482 entries of the tested Git tree. Formatting, workspace Clippy
  and the default pack check passed. The workspace suite had
  1,811 passes, 0 failures and 103 ignored tests.
- In WSL, `cargo build --locked --release -p lithium-render --example cm_b01 --example cm_b03 --example cm_b04` passed. All five runs used
  software Vulkan with Mesa llvmpipe 25.2.8 and `SHADER_INT64`.
  Shell expansion dropped the first executable's directory on the
  initial attempt. All runs passed with absolute paths under
  `D:\Lithium-Build`.
  All seven expected scene lines in the workflow matched. B01/B09
  retained the digest `0x5667df38adf01389`. Every scene passed its
  one-probe-short replay.

| Release example and arguments | Exact records or pairs | Probes per anchor |
|---|---:|---:|
| `cm_b01 --software` | 15,053 pairs | 140,313 |
| `cm_b03 --software` | 60,198 | 1,655,513 |
| `cm_b03 --forest --software` | 45,144 | 4,548,254 |
| `cm_b04 --software` | 56,436 | 1,142,087 |
| `cm_b04 --city --software` | 45,150 | 1,631,511 |

The compact uploads stayed at 592,296 bytes for the forest and
345,308 for the city. No shaders changed. This review added no new
physical GPU results or hardware timings.
Logs and build output remain under `D:\Lithium-Build` outside Git.

### Next steps at the previous checkpoint

1. Verify hosted CI against the latest pushed revision,
   including the pinned B01/B03/B04 results.
2. With exclusive RTX access, repeat B03/B04 with the stricter probe
   checks and run B01 timing against the retained records. Require the
   same counts above and byte-identical final records. Keep historical
   and new percentile conventions separate.
3. Continue with [the remaining work](#next-actions-and-acceptance).
   No design decision is needed to resume.

## Previous published checkpoint · 15 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Committed and pushed implementation | [e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e1e124c) (B01/B09 and the V2 query), [0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0dc1f53d8ab674bfb91e914046aa815b45fc7b2b) (wide rendering), then [d13829d](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d13829d29d4ca7c7fbb6ac1b0a8e3ce9f4aaae08), tree `092cec68b94bb5c4cccdcd6988b582c55ddffd41` (wide material pass and `--hardware`), then [5f65a90](https://github.com/Officialy/Lithium-Voxel-Engine/commit/5f65a90), tree `98978a0091d373b136d262027108a39b8b19306a` (exact B01 orbit lens), then [589e8b4](https://github.com/Officialy/Lithium-Voxel-Engine/commit/589e8b4), tree `0d892349bd98243b404f49435c8340de530cd755` (B01 CPU work counts, `cm_b01 --measure`), then [0e8fad5](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0e8fad5) (shared exact walk, `RationalLens::from_triples`) and [3e82ae1](https://github.com/Officialy/Lithium-Voxel-Engine/commit/3e82ae1), tree `41f9f56696167c0e56c134072df463e9a007abb6` (B03 stage 1, `cm_b03`), then [04d9a2b](https://github.com/Officialy/Lithium-Voxel-Engine/commit/04d9a2b), tree `4e2de8f10945d5d2533dfa11c38849cc6c4b957e` (`TreeSnapshot::export_shared` and the B03 forest, `cm_b03 --forest`), then [34e291d](https://github.com/Officialy/Lithium-Voxel-Engine/commit/34e291d), tree `2fd37f05c355b48e37cf82f05208f8245318f5c7` (`cm_b03 --hardware` and RTX forest timing), then [67bc4d2](https://github.com/Officialy/Lithium-Voxel-Engine/commit/67bc4d2) (`export_compact`), [f0bef38](https://github.com/Officialy/Lithium-Voxel-Engine/commit/f0bef38) (shared scene modules, B03 compact parity), [59b11c6](https://github.com/Officialy/Lithium-Voxel-Engine/commit/59b11c6) (`cm_b01 --time`) and [dd536ff](https://github.com/Officialy/Lithium-Voxel-Engine/commit/dd536ff), tree `87bd435abcb646734230e715c64085385f3685d0` (B04) |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [First RTX 3070 Ti runs](1cm-rtx-checkpoint.md), [B01/B09 and wide rendering checkpoint](1cm-b01-checkpoint.md), [hosted workflow for e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49427914525), [hosted workflow for 0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49546747806), [hosted workflow for d13829d](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49563841061), [hosted workflow for 56d4881](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49590838254) (exact lens; printed the pinned digest on hosted Linux) |
| Workspace | No uncommitted changes remain. Logs, preview images and build products stay on D: outside Git. VoxelFluids is untouched |

## Completed work

- The [full B01/B09 fixture](1cm-b01.md) builds the 120 × 120 m
  three-layer plane at the origin and at the world edge. It counts
  292,608,000 exposed unit faces. A CPU plane oracle checks every
  entry cell, parameter and distance.
- The separate [native Int64 V2 query](1cm-b01.md#native-wide-v2-query)
  admits windows of up to 24 roots per axis and requires
  `SHADER_INT64`. V1 still admits only two roots and refuses V2 words.
- [Reusable wide rendering](1cm-wide-render.md) adds `WideQ12Batch`,
  `WideTraceReceipt`, `WideSurfacePass`, `wide_surface_point` and
  `WidePerspectiveQ12`. They reuse the V1 machinery without widening
  any V1 type. `cm_b01 --preview DIR` renders every prescribed orbit
  view at both anchors and verifies every pixel.
- `WideMaterialPass` and `wide_material_pixel` give wide traces a
  registry-checked unlit image under the V1 material contract.
  `CmDiagnostic` binds wide hits unchanged. The preview now saves the
  GPU material and diagnostic images and requires them byte-identical
  at both anchors and equal to the CPU references.
- `cm_b01 --hardware NAME` and `--preview DIR --hardware NAME` select
  only the single discrete Vulkan adapter with that exact name and
  require `SHADER_INT64`. SwiftShader refuses them, and both passed on
  the RTX.
- The first physical RTX 3070 Ti runs, on revision 86494ac, passed
  the native Q12/material fixture, B01/B09 parity and the full preview.
  The B05 last-leaf comparison ran on the same device. The native
  Windows viewer passed its controls in raw and indexed modes, and the
  user reported passing focus-loss and multi-monitor DPI tests by hand. See the
  [RTX checkpoint](1cm-rtx-checkpoint.md).
- `RationalLens` builds directions from an integer basis and a rational
  half-FOV tangent with correctly rounded arithmetic only.
  `WidePerspectiveQ12::with_lens` samples it; the V1 producer and the
  viewers keep the angle camera. Every B01 view now uses an exact lens
  with a 33/43 tangent (75.008°), and `ORBIT_DIGEST` pins the 24-view
  packets at `0x5667df38adf01389`. Windows (release and debug tests),
  WSL (release and debug tests) and the RTX gave that digest, the same
  15,053-pair parity and the same 541,728 preview pixels. All six RTX
  images are byte-identical to lavapipe's. Under WSL, debug builds of
  the four V1 frame, material, perspective and orthographic previews
  still match the workflow's pinned SHA-256 values. `scripts/check.sh`
  on an LF archive of tree `98978a0` passed 1,773 tests with 0 failed
  and 103 ignored, plus the pack check. The angle-camera test now hides its constants from the
  compiler, because folded and runtime `sin`/`tan` differed in the last
  bit under Linux.
- The [Texel Atlas notes](1cm-texel-atlas.md#regression-checks-for-b01)
  record the DDA tie and exposed-face checks adopted from the review.
  No code was imported.

## Reproduce

Use a fresh shell without software driver overrides for hardware
work. Launch the [viewer](1cm-viewer.md) from the repository root
with exclusive graphics access. Omit `-- --indexed` for the raw path.
Both modes start in diagnostics. V switches to materials, L toggles
directional lighting and P switches palettes.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --release --locked -p lithium-render --example cm_viewer -- --indexed
```

WASD and E/Q move. Use arrows or left-click and mouse motion to look.
Escape releases capture. `=` and `-` change FOV, brackets change range
and R resets the camera. T toggles the 4 cm bar, M switches missing data,
B switches the probe budget and F5 recreates the surface.

For the physical check use a fresh shell with no software driver
overrides. Check NVIDIA and Windows GPU engine activity first.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --locked --release -p lithium-render --example cm_hardware_check -- "NVIDIA GeForce RTX 3070 Ti"
```

See [the paired comparison](1cm-palette-bench.md) for the
CPU-only release command, output format and driver isolation.

## Verification

[Execution details](1cm-b01-checkpoint.md) list the exact commands,
adapters and results.

- Windows Git Bash ran `scripts/check.sh` on byte-verified LF archives
  of all three trees. Formatting, workspace all-target Clippy and the
  default pack check passed each time. Workspace tests passed 1,760,
  1,764 and 1,767, with 101, 102 and 103 ignored and zero failures.
- WSL Mesa lavapipe (llvmpipe, LLVM 20.1.2, Mesa 25.2.8) with
  `SHADER_INT64` enabled matched 15,053 exact and 15,053
  one-probe-short B01/B09 pairs. The preview matched 541,728 pixels
  over 24 views at both anchors against the CPU tree, plane oracle,
  CPU points and, from d13829d, the material and diagnostic references.
- Windows SwiftShader passed 18 explicit CPU Vulkan suites. It lacks
  Int64, so the wide paths only confirm the `Int64Required` refusal.
- All 65 Metal translation checks passed.
- Hosted CI passed both jobs on e1e124c and 0dc1f53, including the
  15,053-pair B01/B09 parity and wide reuse lines. Both jobs also passed on d13829d, including the wide material line and
  the unchanged V1 material preview hash. It
  does not run the preview.
- On the RTX 3070 Ti (Vulkan, NVIDIA 621.47, `SHADER_INT64` enabled)
  the hardware check matched 4,941 results and points and 9,882
  color/status pairs. `cm_b01 --hardware` matched 15,053 exact and
  15,053 one-probe-short pairs. The RTX preview matched all 541,728
  pixels. Its material sheets were byte-identical to lavapipe's; one
  diagnostic pixel differed because Windows and Linux computed view 5's
  camera yaw one ulp apart. The exact lens removed that difference.
- `cm_b01 --measure` gives the B01 benchmark metrics as CPU work
  counts at both anchors: minimal tree probes against flat 1 cm,
  32 cm and 512 cm walks, the export payload by level, and the
  extractable exposed surface against the top cells the orbit reaches. Its probe totals
  equal the GPU totals. Each probe replaces 87, 274 and 453 unit-cell
  steps at 2, 10 and 50 m. Windows and WSL print identical output. See
  [B01 work counts](1cm-b01.md#cpu-work-counts). `scripts/check.sh` on
  an LF archive of tree `0d89234` passed 1,778 tests with 0 failed and
  103 ignored, plus the pack check. No workflow step runs `--measure`.
- [B03 stage 1](1cm-b03.md) builds one thin-leaved tree with
  `generate_region` from an integer membership function, at the origin
  and at the world edge. All 60,198 ground-walk and seam rays match an
  independent brute-force 1 cm walk, including two- and three-face tied
  entries. On lavapipe, V1 and wide records are byte-identical at both
  anchors and equal to the CPU tree, with minimal probes (1,655,513)
  and one-probe-short budgets. This is the first wide fixture with
  mixed leaves. One tree interns 20,425 leaf references to 3,426 unique
  leaves. `scripts/check.sh` on an LF archive of tree `41f9f56` passed
  1,782 tests with 0 failed and 103 ignored, plus the pack check. The
  workflow runs `cm_b03 --software` and pins its totals.
- `TreeSnapshot::export_shared` gives identical canonical leaves one
  export index; the GPU packers need no change. The [B03 forest](1cm-b03.md#forest)
  repeats the tree 256 times in a 13 × 4 × 13-root window. Volume,
  exports and all 45,144 ten-metre rays match the brute-force walk at
  both anchors, and on lavapipe the shared wide uploads give exact,
  minimal records (4,548,254 probes). Leaves shrink from 5,228,800
  copies (356,927,488 bytes) to 3,426 shared (185,672 bytes). Each probe
  replaces 8.12 unit-cell steps, against 87–453 on B01. The CPU
  lane-utilization proxy is 0.311. The forest runs locally, not in
  hosted CI. Hosted [run 49603707788](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49603707788)
  passed both jobs on 4d89b9d with the stage-1 B03 parity line.
  `scripts/check.sh` on an LF archive of tree `4e2de8f` (commit
  04d9a2b) passed 1,785 tests with 0 failed and 103 ignored, plus the
  pack check, in a fresh build directory. In the shared
  `D:\Lithium-Build` directory the same run failed in clippy: it kept a
  stale `lithium-core` without `export_shared`, although `cargo check`,
  tests and per-package clippy saw the new method. The cause is not
  known. With the user's approval, `cargo clean -p lithium-core` removed
  that package's cached output there, after which workspace clippy
  passed in that directory too. After `WideSnapshotGpu::size_bytes`
  (each forest upload measures 27,348,952 bytes on lavapipe), the same
  gate on tree `94d841a` again passed 1,785 tests with 0 failed and 103
  ignored. Hosted [run 49618034898](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49618034898)
  passed both jobs on c7bbab4. Both re-pinned B03 lines matched (eight
  uploads), and the integrated job took 21 min 12 s of its 45 min limit.
- The RTX B05 suite reproduced all three checksums in 30 runs. Leaf
  reuse cut pooled device time by 14.66% on the checkerboard and
  16.23% on the sparse band, in every round, and left random layers
  unchanged (−0.20%, with wall time +5.30%). The host was shared, with
  the user's agreement, with NVIDIA Broadcast, TeamSpeak, Stremio and
  an 18–19% encoder session. No process was stopped.
- Two repeat RTX B05 suites at bb09b88 (order seeds 2821 and 2822)
  reproduced all three checksums in 60 runs. Leaf reuse cut pooled
  device time by 15.08% and 16.50% on the checkerboard and by 14.19%
  and 13.72% on the sparse band, in every round. Random layers
  changed by +14.84% and −1.27%, driven by run-to-run state, not
  traversal. Clocks were unlocked but recorded, and desktop
  applications kept the GPU 21–24% busy before the start. No process
  was stopped.
- `cm_b03 --hardware NAME` runs the B03 parity on one named discrete
  adapter; the B05 timestamp clock moved to `examples/support/cm_clock.rs`
  for both examples. On the RTX the tree and forest reproduced the
  lavapipe records, probes and budgets exactly. Two
  [forest timing runs](1cm-b03.md#rtx-forest-timing) gave median device
  times of 2.21 ms for all 45,144 rays, and 0.19, 1.73 and 1.99 ms for
  the lowered, level and raised pitches. Those times order with each
  set's longest ray (167, 1,924 and 2,336 probes), not its total
  probes. The host conditions matched the B05 repeat suites.
  `scripts/check.sh` on an LF archive of tree `2fd37f0` (commit
  34e291d) passed 1,789 tests with 0 failed and 103 ignored, plus the
  pack check.
- `TreeSnapshot::export_compact` gives identical branch subtrees, as
  well as leaves, one index, in post-order of first occurrence. Its
  core tests pass. It cuts the B03 forest from 172,518 branches and
  6,093,204 child references to 3,034 and 81,976, and its wide upload
  from 27,348,952 to 592,296 bytes. On the RTX the shared and compact
  forest uploads gave identical records and timed within 0.8% in the
  same rounds. B03's tree parity now covers twelve uploads (three
  forms, V1 and wide), with the pinned lines unchanged on lavapipe and
  the RTX.
- B03's oracle, parity, timing and segment code moved to
  `examples/support/cm_scene_*.rs` and `cm_segment.rs`, shared with
  B04; each example names itself through `SCENE`.
- `cm_b01 --time --hardware NAME` timed the verified orbit on the RTX:
  medians of 0.0205, 0.0338 and 0.1004 ms for the 2, 10 and 50 m orbits
  and 0.1055 ms for all 15,048 rays ([B01 device timing](1cm-b01.md#device-timing)).
- [B04](1cm-b04.md) builds brick buildings with windows, frames, floors,
  mosaic and sign bands, as one test building and an eight-block 64 m
  city. At both anchors the volumes, exports and every ray match the
  brute-force walk; distinct leaves cover binary, palette2, palette4
  and raw8. Lavapipe and the RTX gave the same parity lines: 56,436
  records and 1,142,087 probes for the test building, 45,150 and
  1,631,511 for the city. Compact exports are 27,252 and 345,308 bytes
  against 402,020 and 18,851,776 for shared leaves, with no resolved
  timing difference. The hosted workflow now runs the test building
  and pins its lines.
- These runs used unlocked clocks with desktop applications open; the
  GPU read 2–31% busy in single readings between runs.
- `scripts/check.sh` on an LF archive of tree `87bd435` (commit
  dd536ff) passed 1,806 tests with 0 failed and 103 ignored, plus the
  pack check. `cargo check --workspace --all-targets` passed on the
  trees of each of the three commits before it, and the first one's
  29 `cm_tree` tests passed.

## Next actions and acceptance

1. **Review native Windows fullscreen.** On a 16:9 display, confirm
   the HUD's actual size matches the chosen 1080p or 1440p grid when
   the display can fit it. Exercise the forest and random slab, then
   toggle **F11** twice. Check that the HUD and centre picks remain
   aligned across display scales. Confirm **Esc** releases the pointer,
   **X** cycles one structure to two and back, and the B01 and B09
   50 m views agree.
   Report scene, resolution, view mode and input sequence for any
   discrepancy. Include the **F2** upload amount while moving and on
   edits. Fix the interval label so long redraws during continuous
   motion can be distinguished from a sleeping window.
2. **Isolate the direct camera traversal cost.** Start with the 1080p
   forest, where direct traversal added 2.80 ms on average. Capture
   per-dispatch clocks and shader register use on both paths. Check
   whether the shared origin load changes occupancy or memory stalls.
   Repeat the four-scene matrix with the same poses and comparisons.
   Retain the storage reduction and require repeatable mean and p99
   wins with identical outputs before changing the default.
3. **Profile B05 before changing traversal defaults.** With exclusive
   access on an idle host, repeat `cm_b01 --time` and the B05 paired
   suite with clock telemetry. Use the hardware selector above. The
   [earlier RTX suites](1cm-rtx-checkpoint.md#two-repeat-suites) found
   a repeatable benefit on checkerboard and sparse scenes. Root
   traversal stays the default. A Vulkan shader profiler is still
   needed. For headless `cm_b05 --bench sparse --hardware "NVIDIA GeForce RTX 3070 Ti"`
   and the same command with `--leaf-cache`, use
   [GPU Trace submit limits](https://docs.nvidia.com/nsight-graphics/UserGuide/gpu-trace-overview.html)
   to isolate warmed dispatches. Repeat for checker and random.
   Record registers per thread and active threads per warp when
   [Shader Profiler](https://docs.nvidia.com/nsight-graphics/UserGuide/shader-profiler.html)
   exposes them. Keep missing spill counts unknown. Compare B03
   forest measurements with its 0.311 CPU lane proxy separately.
4. **Isolate [B06 process memory](1cm-b06.md#process-memory).** Repeat
   the CPU control and RTX churn on an idle host. Compare repeated
   lookups on one unchanged uploaded root at equal submission counts.
   Use `device.generate_allocator_report()` where available. Record
   working set, private bytes and live GPU allocations after
   warmup, over longer intervals and after dropping the device.
   Require matching exports and stable residency for every stage.
   Report per-period p99 and either demonstrate a memory plateau or
   identify the retained allocations before closing PERF-005.
5. **Add a wide indexed material output** only when a wide consumer
   needs deferred palette lookup. Require byte-equal indexed words at
   both anchors on software Vulkan and the RTX.

Keep the [R0 baseline](1cm-fork-preparation.md) gate in place before a
runtime density change. The application still uses 16 cells per metre.
Apple runtime behavior and forced driver loss remain unverified. The
user reported passing mixed-monitor DPI checks in both `cm_viewer` modes.
No user design decision is required for these checks.

## End-of-session record

Update this handoff every session. Record the branch, exact implementation
revision, commit and push status, actual commands and results, unrun or
failed checks and why, remaining workspace changes, decisions and ordered
next actions with acceptance criteria. Link the checkpoint for that source
and distinguish later evidence-only commits. Include next steps in the
closing response.
