# R2 — canonical compressed leaf prototype

Status: experimental additive backend; used by the isolated CPU Tree64, not the active legacy world or renderer. See [storage design](project-bible/architecture/03-storage.md) and [current review evidence](1cm-review-checkpoint.md). The original hosted CPU baseline passed; target hardware validation and runtime migration gates remain open.

## V1 byte record

Every record starts with four bytes: version=1, codec tag, auxiliary u16 little-endian. All records are multiples of four bytes, capped at 516 bytes, and have x-fastest order (x+8y+64z). All padding is zero. The canonical encoder selects the shortest record, preferring lower codec tag on equal size. Sorted palette IDs; sparse default = most frequent material with lowest-ID tie break; sorted u16 cell indices. The parser validates lengths and ranges before indexing, then re-encodes and compares byte-for-byte to reject alternative representations.

| Codec | Tag | Aux | Payload | Total bytes |
|---|---:|---|---|---:|
| Uniform (including air) | 0 | material ID | none | 4 |
| Binary | 1 | 2 | 2 IDs + zero padding + 64 selector bytes | 72 |
| Palette2 | 2 | 3–4 | 4-byte palette + 128 packed bytes | 136 |
| Palette4 | 3 | 5–16 | palette padded to multiple of 4 + 256 packed bytes | 268–276 |
| Raw8 | 4 | 0 | 512 IDs | 516 |
| Sparse | 5 | exception count k | default ID + 3 zeros; k entries (u16 index, u8 ID, zero) | 8+4k |

Palette selector bit position = i * bit_width, least significant bits first in each byte. Binary is a selector, NOT necessarily occupancy. Presence is derived as material !=0 for every codec; collision-solid, transparency and fluid displacement are separate material predicates. A standalone uniform leaf record allocates boxed bytes (4 bytes plus host allocator and object overhead); the [CPU Tree64](1cm-tree.md) instead inlines uniform IDs. No disk compatibility guarantee until schema review; registry identity and separate attributes must be included by persistent content identity.

Against the legacy 576-byte brick payload, a 72-byte binary record uses 8x less payload; 136-byte palette2 ~4.24x; 276-byte palette4 ~2.09x; raw8 516 bytes ~1.12x. These are exact serialized size calculations, not measured resident memory, timings or workload averages. Sparse wins over binary for k<16 and loses ties; for other material distributions the cutoff depends on best palette/raw record. No raw+occupancy codec yet; compare cached masks as part of later traversal measurements.

## APIs and tests

CompressedLeaf owns immutable canonical boxed bytes. encode/decode, checked from_bytes, random cell get, mask/count, uniform query and immutable edit are implemented. Sparse random lookup uses binary search; edit decodes/re-encodes once. The separate [CPU leaf store](1cm-leaf-store.md) adds interning, logical byte budgets and batched copy-on-write; [Tree64](1cm-tree.md) adds shared snapshots and atomic world edits. Persistent file headers, registry extension beyond u8 and a GPU allocator remain unimplemented. Repeated single edits are intentionally a correctness reference, not a claim of fast mutation. Hot edits should batch using dense scratch.

Six new Rust tests cover all six tags, all 256 uniform IDs, sorted bit order and golden bytes, sparse threshold, 2048 seeded randomized dense roundtrips with cell and occupancy comparisons, 4096 seeded edits plus collapse, malformed/noncanonical records and bounded parser/truncation checks. See workflow and test logs for actual results; do not mark R2 passed until measured allocation and codec tradeoffs, schema, material width, GPU ABI and earlier stage gates are addressed.

Run `rustc --edition=2024 --test scripts/cm_foundation.rs -o /tmp/cm_foundation && /tmp/cm_foundation` or `cargo test --locked -p lithium-core --lib cm_leaf::tests`. The CI workflow includes both suites on the hard-fork branch. Next: measure physical allocation/page costs on representative content and define persistent/GPU formats against the implemented CPU codec, interner and tree.

## Initial standalone validation and benchmark

[Actions run 48385335964](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48385335964), commit `8e0fa375cffde50e457b205d926a19a7db5ebdce`: standalone Rust 19 passed / 0 failed, including all six codec tests (verified in job log). Integrated validation is tracked independently.

`rustc --edition=2024 -O scripts/cm_leaf_bench.rs -o /tmp/cm_leaf_bench && /tmp/cm_leaf_bench` produces CSV timing rows for seven deterministic synthetic fixtures. Each fixture uses 10,000 encode/decode/single-edit iterations, 1,000,000 indexed reads, and 10,000 batches of 32 edits. The benchmark contrasts dense lookup with compressed lookup, and batched edits with recompressing a single edit. Timings include host allocations where performed; no engine/GPU workload, deduplication, allocator overhead or target-machine performance is measured. Hosted runner results are exploratory, not acceptance thresholds; repeat on fixed hardware, use medians across runs and a representative generated terrain corpus before codec selection is frozen. No benchmark data generated by CI is committed automatically.

### First hosted-runner measurements

[Actions run 48385525516](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48385525516), commit `9f4864af839b0317f70cbb2e5421f77acc7bb6e4`, standalone job 148594828215: 19 tests passed and release-optimized benchmark completed. Values below copied from the verified job log, rounded to displayed precision; nanoseconds per operation, with batch column per 32-edit batch. Single run, synthetic corpus and uncontrolled hosted CPU, not a target-hardware benchmark.

| Fixture | Codec | Bytes | Encode ns | Decode ns | Get ns | Dense get ns | Single edit ns | 32-edit batch ns |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| air | Uniform | 4 | 1394.04 | 36.27 | 2.40 | 1.26 | 1605.38 | 2078.44 |
| stone | Uniform | 4 | 1357.11 | 31.51 | 2.52 | 1.23 | 1577.45 | 1996.69 |
| surface | Binary | 72 | 1889.02 | 540.32 | 3.79 | 1.24 | 2460.76 | 2364.97 |
| palette4_ids | Palette2 | 136 | 1180.46 | 526.73 | 3.72 | 1.22 | 1691.05 | 1742.47 |
| palette16_ids | Palette4 | 276 | 1316.29 | 565.09 | 3.83 | 1.28 | 1542.50 | 1582.34 |
| raw_noise | Raw8 | 516 | 543.59 | 34.37 | 2.49 | 1.21 | 582.35 | 749.87 |
| sparse_edits | Sparse | 20 | 1533.70 | 35.99 | 8.66 | 1.21 | 1587.40 | 1976.23 |

Initial hypotheses: uniform early-out avoids histogram/heap work; sparse lookup is substantially more expensive than raw and palette lookup for this fixture; decode and recompress once per batch rather than on each cell edit. The benchmark repeatedly edits the original leaf, not a progressively mutated leaf, and batch index repeats can occur. The codec minimizes bytes, not measured latency; no change to selection policy yet. These results justify measuring hot-leaf scratch and mask caching next, not claiming workload-wide speedups.

The subsequent [integrated run 48385525516](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48385525516) completed successfully: 19 targeted core tests and one Naga validation, logs inspected.
