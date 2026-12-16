# R2 — CPU leaf sharing and budget accounting

Status: additive experimental candidate; standalone and targeted Cargo tests passed, including the nine interner tests in [run 48431877296](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48431877296). See [current review evidence](1cm-review-checkpoint.md) for the expanded branch checks. This is a CPU logical payload interner, not a physical arena, GPU allocator or complete world-memory limit. See [codec](1cm-leaf-codec.md) and [storage design](project-bible/architecture/03-storage.md).

## Model

One LeafStore is scoped to one caller-supplied immutable material registry identity (32 bytes). Canonical bytes are interned with a process-local keyed hash and exact equality; hashes are not durable content IDs. A forced-collision test checks equality. Separate attributes are not part of this prototype; the future tree must own/version those independently. No deduplication across registry stores, even if bytes match. Strong cryptographic digests with registry/schema identity are deferred to durable storage.

LeafHandle is a cloneable Arc to immutable content; CPU readers can retain old versions and move across threads. The store has exclusive mutable admission; external readers never mutate contents. The index owns weak handles only. Logical payload charges are released on final strong drop, even on other threads or after store destruction; atomic accounting prevents lost updates. Stale weak entries are removed on bucket access or when the separate index-entry limit is reached, and via explicit prune/compact calls. No reusable integer slot, so no stale slot aliasing; GPU generation IDs remain future work.

## Budget definition

Serialized bytes are rounded to one of 32,64,128,256,512,1024 bytes and charged once per unique live allocation. Uniform is currently charged 32; binary 128; raw8 1024. The 516-byte raw record crossing the 512 boundary illustrates why candidate size classes must be benchmarked. These are logical classes, not actual allocator bins. Actual canonical data remains a boxed byte array of its encoded length. Index entries have a separate count limit; dead weak entries cannot grow without bound. Hash table/bucket capacity, Arc control blocks, allocator overhead, temporary encoding/scratch and other engine allocations are **not** included in payload charge; no total-RSS guarantee. StoreStats exposes charged bytes, serialized unique bytes, live and indexed entries. Observations during concurrent handle release are not a linearizable snapshot. Limit exhaustion is a recoverable error; system allocator OOM is not handled by standard collection allocation.

Budget admission checks before creating the new shared allocation. Encoding a candidate uses bounded temporary data before admission. Equal content can be reused even when limits are full. Old+new versions count simultaneously until readers release the old one; no credit for potentially reclaimable old data before publication. Index and payload limits can be independently exhausted. No eviction of live authoritative data.

## Batched edits

Validate all indices before any candidate is admitted. Decode once into fixed stack scratch, apply in input order (last write wins), compare to original, intern new canonical bytes only on change. Failed bounds, wrong-store handles and exhausted budgets leave the original immutable handle intact; no new handle published. No-op returns a cloned original handle. This store provides leaf-local transactional behavior; the separate [CPU Tree64](1cm-tree.md) now provides multi-region atomic publication and revision conflict checks, while durable journaling remains future work. Tree64 inlines uniform IDs instead of allocating them through the store.

## Verification

Nine tests: sharing/release, payload rejection and recovery, index cap and churn reclamation, forced hash collision, immutable batched edits and undo reuse, failed edits and foreign store, classes/zero limits, cross-thread release and store lifetime, 512 seeded 32-edit batches against dense arrays. All are added to both the std-only and Cargo-integrated harness. Earlier R2 integrated run 48385525516 passed 19 core tests and one Naga validation.

Next: compare logical classes against exact-sized alternatives and measure allocator metadata/peak bytes on representative generated content. The [CPU Tree64](1cm-tree.md) supplies branch/region representation, cached counts and sparse exact queries. Do not switch legacy world density or claim R2 acceptance until the target baseline, migration and remaining storage gates pass.

## First standalone evidence

[Actions run 48390068743](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48390068743), commit `995b6a22216a2ab82f906ae15d41f8bb965e58dc`: 28 standalone tests passed, zero failures (9 store tests plus previous 19 foundation tests); inspected job log. Cargo integration tracked separately.

## Synthetic interner and size-class experiment

Run `rustc --edition=2024 -O scripts/cm_store_bench.rs -o /tmp/cm_store_bench && /tmp/cm_store_bench`. Five deterministic distributions, 4,096 logical leaf references each: repeated uniform, repeated planar surfaces, sparse overrides, mixed synthetic and unique random noise. Compare unshared canonical payload with unique payload and three charging policies: current powers of two, candidate tight classes [32,64,80,144,288,528], and 16-byte alignment. Only current power-of-two classes are implemented in the store; other columns are counterfactual calculations from unique encoded sizes. No claims about actual allocator bins, cache locality or RSS.

Benchmark intern_dense across all input leaves, then 1,024 independent 32-cell edit batches while retaining old handles; compare old+new charges with charges after snapshot release and after dropping all handles/pruning. Dense results and old snapshots checked, unique canonical byte count independently checked with a HashSet. Timing includes encoding, dedup hash/equality and shared allocation as applicable but excludes fixture construction and independent validation. The phase-end snapshot charge is a logical accounting observation; not measured physical peak process memory. Hosted single-run timings are preliminary, not acceptance thresholds. The benchmark is run in CPU CI.

### Measured results (hosted CPU)

[Actions run 48390320878](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48390320878), commit `96b9d843e01774cb28cd970b66b10aba4b978e1d`, standalone job 148612050358: 28 tests passed and optimized synthetic benchmark completed. Rows below are copied from the job log. Each fixture represents 4,096 logical leaves and 1,024 edit batches. Bytes are serialized lengths or modeled logical charges, not physical heap measurements. The tight and aligned16 columns are counterfactual policies, not yet implemented.

| Fixture | Unique | Unshared bytes | Shared bytes | Current charge | Tight charge | Align16 charge |
|---|---:|---:|---:|---:|---:|---:|
| Uniform repeated | 8 | 16384 | 32 | 256 | 256 | 128 |
| Surface repeated | 112 | 294912 | 8064 | 14336 | 8960 | 8960 |
| Sparse overrides | 4096 | 63488 | 63488 | 131072 | 131072 | 65536 |
| Mixed synthetic | 2078 | 622080 | 546280 | 1084992 | 575744 | 559328 |
| Unique noise | 4096 | 2113536 | 2113536 | 4194304 | 2162688 | 2162688 |

| Fixture | Intern ns/leaf | Edit ns/32-cell batch | Old + new charged bytes | After releasing old snapshots |
|---|---:|---:|---:|---:|
| Uniform repeated | 1314.80 | 2451.63 | 223872 | 223872 |
| Surface repeated | 1897.65 | 2648.20 | 912896 | 912896 |
| Sparse overrides | 1746.39 | 2305.00 | 390528 | 357760 |
| Mixed synthetic | 1593.38 | 2298.47 | 1692224 | 1421888 |
| Unique noise | 1547.66 | 1773.23 | 5242880 | 4194304 |

After dropping all handles and compacting the weak index, every fixture reported **0 charged bytes, 0 indexed entries**. In repeated cases, the unedited references retain all original unique content after snapshot release; this explains why the charged bytes do not drop until the remaining handles are released. This is not a heap leak. The mixed fixture shares only 12.2% of serialized bytes because most bytes are in random raw leaves; dedup is not a replacement for compression. Tighter classes reduce modeled charge ~46.9% in mixed and ~48.4% in unique noise, compared with power-of-two classes. No change to actual accounting policy in this commit; compare real allocator/page placement and cache behavior before selecting a permanent arena class policy.

The prior store-specific integrated Cargo job was not yet verified complete when this evidence was recorded.

[Integrated run 48390320878](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48390320878) completed successfully: 28 targeted core tests (including nine store tests) and one Naga test; job logs inspected. See [R3 tree prototype](1cm-tree.md).
