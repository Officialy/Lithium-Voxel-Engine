# B05 · Serial Q12 trace benchmark

This [R4](project-bible/validation/15-benchmark.md) microbenchmark
measures a fixed set of 5,120 Q12 segments per submission through the
[checkerboard and seeded random regions](1cm-b05.md). It isolates
traversal from presentation and streaming. It has no camera, render
resolution, simulated time, LOD, lighting or swapchain. Its batch rate
cannot predict game FPS.

## Run

Use a clean checkout and Python 3.10 or later. Keep the output outside
the source tree. The runner requires a new output directory and builds
the example once with `cargo build --locked --release`.

For CPU Vulkan, select only the CPU ICD in the current shell. Point
`VK_DRIVER_FILES` and `VK_ICD_FILENAMES` at its JSON file. The adapter
must report Vulkan and type CPU. The first command tests the reporting
code without initializing Vulkan.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
python -B scripts/test_cm_b05_bench.py
python -B scripts/cm_b05_bench.py --software --smoke --out D:\Lithium-Build\b05-smoke
python -B scripts/cm_b05_bench.py --software --out D:\Lithium-Build\b05-software
```

For a discrete GPU, use a fresh shell without software overrides.
Check for exclusive access before starting and maintain it for the
entire suite. The program requires an exact, unique discrete Vulkan
adapter name and native `SHADER_INT64`. It cannot detect other clients.
Record background workloads, clock policy, throttling and driver settings
with `--notes` and retain external telemetry alongside the report.
Leave unavailable counters unknown.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
python -B scripts/cm_b05_bench.py --hardware "NVIDIA GeForce RTX 3070 Ti" --out D:\Lithium-Build\b05-rtx
```

Each scene runs in a fresh process five times. Each pair uses a seeded
random permutation. The default `--order-seed` is 2821. Each process
runs one untimed correctness capture, 300 warmup submissions and
1,800 measured submissions. The short `--smoke` protocol runs one pair
with two warmups and eight samples per scene. It checks integration
only. For a single diagnostic invocation under an isolated CPU ICD,
use `cargo run --locked --release -p lithium-render --example cm_b05 -- --bench checker --software --smoke`.
The other scene name is `random`. The normal B05 correctness CLI retains
its CPU-only adapter requirement and default storage refusal checks.

## Work and checks

The same V1 packet sequence runs in four independent 1,280-ray
`Q12Batch` objects. The checkerboard uses one immutable snapshot.
The random scene retains four distinct 128 cm layers. All packets are
contained in their assigned layer. The complete CPU tree supplies the
oracle. No admission limit increases or layer swaps occur during timing.

The initial submission uploads each packet set once and traces it.
Each receipt must match its upload and count. After completion, every
hit record must pass the existing full-tree CPU checks including minimum
probe counts. The aggregate checksums must be `ed74fd3a1f2e0140` and
`bca1ae4e6f0754f6`. The CPU reference and capture buffers drop before
warmup. The optional full-binding and cross-layer checks remain separate
in [the correctness fixture](1cm-b05.md#whole-region-binding-and-crossings).

| Logical buffer bytes | Checkerboard | Random layers |
|---|---:|---:|
| Bound snapshots | 22,103,384 | 138,495,584 |
| Packet plus hit buffers | 491,520 | 491,520 |
| Total retained geometry and queries | 22,594,904 | 138,987,104 |

Four layer packs add 264 bytes to the single full random pack. The
figures exclude driver resources, temporary CPU trees and exports,
upload staging and device timestamps. The production-size measurement
uses 3,600 timestamp slots when supported. Resolving them after the run
uses a 28,800-byte buffer and a same-size readback.

## What the report means

- `manifest.json` records revision, dirty flag, lockfile SHA-256, compiler,
  build command, OS, CPU, available RAM data, seeds, order and notes.
  A dirty run is exploratory. Keep the manifest with the results.
- `NN-scene.csv` holds raw samples. One row is four trace passes in one
  command buffer with exactly one submission in flight. Encoding includes
  encoder creation and finalization. Submit measures the queue call.
  Wait covers blocking device polling through completion. These three
  intervals partition `frame_wall_ms`. The completion time `t_wall_s`
  is relative to the beginning of the sample loop.
- The `gpu_trace_ms` interval uses two encoder timestamps around the
  four passes when both timestamp features are available. Each measured
  submission uses a unique pair. Resolve and read all pairs once after
  the loop. The interval includes device scheduling effects and can
  overlap host time. Never add it to wall time. CPU Vulkan timestamps
  describe the software device. Missing times remain blank in CSV and
  null in JSON. Invalid pairs reject the run.
- `summary.json` records adapter, backend, device features and limits,
  setup timings, per-run statistics and pooled scene statistics. Its
  device-local heap size, if available, describes the reported heap.
  It does not measure process residency or peak usage. The runner rejects
  changed adapter metadata, wrong checksums and incomplete samples.
  An interrupted suite can leave individual files without a summary.
- Statistics use the arithmetic mean, nearest-rank median, p95, p99 and
  maximum. The slowest 1% rate is 1,000 divided by the mean wall
  milliseconds of the slowest `ceil(N / 100)` submissions. This counts
  completed 5,120-ray batches per second.

Cold timings cover device selection and creation, checked scene
generation, export and packing including admission probes, pipeline
creation with one known air root, snapshot upload with queue drain,
and batch setup with packet upload and first completed trace. The
driver may defer compilation until dispatch or reuse a disk cache.
The runner leaves driver caches untouched. Timed submissions call
`record_uploaded` only. No packets, snapshots or hit records cross
the CPU/device boundary during that loop.
