# Whole trees in the 1 cm world

For current commands and version 3, see [R05](arbor-r05.md). The following checkpoint describes the earlier implementation.

R04 combines the [R03 crown model](arbor-crowns.md) and the centimetre
foundation at `0bae80f`. The latter adds a [wide query](1cm-b01.md),
[thin tree and forest fixture](1cm-b03.md) and shared export. Keep the B03
fixture fixed for comparisons. It tests repeated geometry. The six distinct
assets below exercise actual species geometry and a much taller window.

## Reproduce a specimen

Run at the repository root with a new destination. The last command needs
Python 3, NumPy and Pillow. For an existing R03 export you can append the
matching junction and foliage .cmvox paths to verify both crops.

```sh
cargo test --locked -p lithium-gen baked_world_matches_cells
cargo run --locked --release -p lithium-gen --example arbor_bake -- young_oak young.ltarb --verify
python3 scripts/arbor_bake_preview.py young.ltarb young.png
```

Choose a name from [the specimen pack](../crates/lithium-content/pack/arbor-specimens.toml).
Omit `--verify` for routine exports. Exhaustive verification walks every
position in the padded local bounds, including empty space. For every
occupied position it checks the stored class against the public point sampler.
The whole snapshot count rules out extra cells. Both paths share the final
shape predicates. This tests traversal and storage, not botanical accuracy.

## CPU measurements

One release run on a shared Linux worker with overlapping builds and jobs.
Milliseconds cover region generation and shared export separately. They
exclude asset generation, indexing, occupancy audit, oracle and disk I/O.
The file size includes reference tables. It does not measure GPU memory.

| Specimen | 512 cm roots X × Y × Z | Occupied cells | Shared mixed leaves | File bytes | Bake ms | Export ms |
|---|---|---:|---:|---:|---:|---:|
| young_oak | 2 × 2 × 2 | 735,064 | 18,516 | 1,604,308 | 807 | 21 |
| open_grown_oak | 6 × 5 × 6 | 15,368,143 | 175,766 | 16,243,723 | 29,082 | 769 |
| woodland_oak | 4 × 7 × 4 | 7,484,726 | 78,124 | 6,998,407 | 9,703 | 175 |
| young_coast_redwood | 2 × 4 × 2 | 2,927,796 | 29,523 | 2,756,394 | 9,668 | 32 |
| mature_coast_redwood | 4 × 12 × 3 | 60,589,322 | 130,834 | 12,192,291 | 35,531 | 320 |
| old_coast_redwood | 5 × 19 × 4 | 311,452,939 | 367,239 | 34,159,581 | 128,581 | 1,237 |

All six R03 asset hashes matched. The Python reader independently counted
398,557,990 occupied cells and matched the twelve saved 96³ R03 crops
(10,616,832 cells including air). The young oak passed exhaustive comparison
at 325,952,900 positions. A repeat produced byte-identical output and the
reader rejected a missing footer. The old redwood peaked at 180,864 KiB RSS.
Its 380 roots cover 51,002,736,640 possible cells. Do not allocate that box
as a dense array.

## Contract and limits

`VoxelSampler::bake_cm` builds a private `TreeWorld`. The base is an integer
world position. Signed region splitting follows the engine. A one-cell margin
includes exact contacts on either boundary. Whole regions inside the window
are known, including air. Outside is unknown. A refused job drops the private
world. It cannot replace terrain. The example puts X and Z on region seams
and raises Y to include the flare. It keeps graph and voxelizer versions at 2.

The sampler traverses the primitive index once per 8³ block and clips
candidate cell ranges to closed primitive bounds. Wood wins over foliage
before mapping to caller-supplied materials. Callers provide a registry key
and four non-air IDs in wood, bark, oak leaf and redwood spray order.
The example uses IDs 1 through 4 and a private key of 32 repeated 0xa4 bytes.
Rebind those IDs to the target content registry before any game use.

Region work counts all engine nodes including empty ones. Sampling work
counts index visits, primitive visits and candidate cells. The core callback
is infallible, so exhaustion drains the current region with air and then
discards the job. Storage and export budgets are separate and do not cap
process memory. The example admits 512 regions, four billion sampling units,
192 MiB of leaf payload and two million leaves. These are example ceilings.
Keep 10,000 variants as recipes. Bake selected assets off the frame thread.
A region cache should key on both versions, asset identity, registry, material
mapping, placement relative to the grid and region coordinate.

## Diagnostic interchange

`arbor_bake` writes a new file exclusively. LTARB04 is an inspection format
for trusted local data. It has no runtime loader. The little-endian header
uses Python struct layout `<8sIIQ32s3q3q3I4I` with magic LTARB04 plus NUL,
graph and sampler versions, asset hash, registry, base and window anchor in
cm, region counts and four table lengths. The four tables follow in order.

1. X-fast roots use a u8 tag and u32 index. Tags 0, 1 and 2 indicate a
   uniform material, branch or shared mixed leaf.
2. Branches contain a u8 default, u64 exception mask and u32 first child.
   Bit x + 4y + 16z selects the next exception in ascending order.
3. Packed child references use the root encoding.
4. Each shared leaf has a u16 length followed by canonical V1 engine bytes.

A final eight-byte COMPLETE marker detects interrupted files. The preview
traverses the tables, projects the nearest occupied cell from positive Z
and applies illustrative screen-space shading. Each source pixel covers
one centimetre. No GPU dispatch, terrain composition or live streaming is
part of this check. The sparse needle tiers and smooth stem surfaces remain
visible areas for further species work.
