# R2 — canonical compressed leaf prototype

Status: experimental additive backend; not used by the existing world or renderer. See [storage design](project-bible/architecture/03-storage.md). R0 full runtime baseline and R1 migration gates are still open. The prior R1 targeted integrated CI and Naga check passed; see [units evidence](1cm-units-and-scale.md).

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

Palette selector bit position = i * bit_width, least significant bits first in each byte. Binary is a selector, NOT necessarily occupancy. Presence is derived as material !=0 for every codec; collision-solid, transparency and fluid displacement are separate material predicates. Uniform representation here still allocates a boxed byte record (4 bytes plus host allocator and object overhead); future Tree64 uniform child references should inline the ID. No disk compatibility guarantee until schema review; registry identity and separate attributes must be included by future deduplication.

Against the legacy 576-byte brick payload, a 72-byte binary record uses 8x less payload; 136-byte palette2 ~4.24x; 276-byte palette4 ~2.09x; raw8 516 bytes ~1.12x. These are exact serialized size calculations, not measured resident memory, timings or workload averages. Sparse wins over binary for k<16 and loses ties; for other material distributions the cutoff depends on best palette/raw record. No raw+occupancy codec yet; compare cached masks as part of later traversal measurements.

## APIs and tests

CompressedLeaf owns immutable canonical boxed bytes. encode/decode, checked from_bytes, random cell get, mask/count, uniform query and immutable edit are implemented. Sparse random lookup uses binary search; edit decodes/re-encodes once. No reference interning, byte budget, COW tree, persistent file header, registry extension beyond u8, or GPU allocator yet. Repeated single edits are intentionally a correctness reference, not a claim of fast mutation. Hot edits should batch using dense scratch.

Six new Rust tests cover all six tags, all 256 uniform IDs, sorted bit order and golden bytes, sparse threshold, 2048 seeded randomized dense roundtrips with cell and occupancy comparisons, 4096 seeded edits plus collapse, malformed/noncanonical records and bounded parser/truncation checks. See workflow and test logs for actual results; do not mark R2 passed until measured allocation and codec tradeoffs, schema, material width, GPU ABI and earlier stage gates are addressed.

Run `rustc --edition=2024 --test scripts/cm_foundation.rs -o /tmp/cm_foundation && /tmp/cm_foundation` or `cargo test --locked -p lithium-core --lib cm_leaf::tests`. The CI workflow runs both on the hard-fork branch. Next: byte-budget allocator and compact leaf interning, CPU microbenchmarks, explicit Tree64 child state and differential exact tree queries.
