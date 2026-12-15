# Standalone oak and coast-redwood generator

For current commands and version 3, see [R05](arbor-r05.md). The following checkpoint describes the earlier implementation.

R04 adds [whole-tree centimetre baking](arbor-bake.md) to the R03 generator described below.

R03, 15 December 2026. The Rust `lithium_gen::arbor` module constructs physical
tree assets independently of the current terrain tree stage. It provides an
inspectable parent-attached branch graph, reproducible species recipes,
physically sized foliage, and a CPU sampler for bounded 1 cm detail crops.
The [research](research/procedural-trees.md) explains the algorithm comparison
and the later constrained-growth direction. The
[session handoff](1cm-next-steps.md) records the publication and verification.
The [R02 coverage checkpoint](arbor-coverage.md) records the conservative
woody voxelization and support audit. The [crown study](arbor-crowns.md) explains graph version 2,
its viewer and catalogue migration. Voxel occupancy remains at version 2.

## What is implemented

`TreeRecipe` describes a tree in metres: height, stem diameter at 1.3 m (DBH),
crown width and base, physical leaf or needle dimensions, growth habit, damage,
foliage density and a full-width `u64` seed. TOML output writes seeds as strings
so values above the signed 64-bit integer limit roundtrip. Input accepts both
integer and decimal/hexadecimal string seeds. Nonfinite geometry, unsupported
dimensions, unknown TOML fields and duplicate names are rejected.

`generate` produces a rooted graph with stable branch IDs, explicit parent
segment/fraction attachments, centreline radii, retained buds and attached
foliage. Parents precede children, and child centreline origins coincide with
the interpolated attachment. Foliage has its own keyed random stream; changing
foliage density leaves wood, buds and the skeleton hash unchanged.

The architecture rules distinguish:

- **Pedunculate oak** (`Quercus robur`): competing scaffold axes, curved limbs,
  parent-local branching cones, unequal reach and inherited vigour, root flare and
  individual lobed leaves. Young, open-grown and woodland recipes differ in
  physical dimensions, crown position and scaffold count.
- **Coast redwood** (`Sequoia sempervirens`): a dominant tapered bole, irregular
  spiral lateral placement, alternating planar branchlets and needle-bearing
  sprays. The old-growth damage control permits a shortened original leader
  with attached replacement growth and dead branches.

These are architectural heuristics. The generator does not simulate physiological age,
sunlight, resource transport, branch competition, collision avoidance or wind.
It has no pipe-model thickness solve, scanned reference fit or detailed bark
displacement. Species identity is explicit; giant sequoia is not the redwood
profile.

The six authoring fixtures are in
`crates/lithium-content/pack/arbor-specimens.toml`:

| Recipe | Height target | DBH target | Crown width target | Live crown base |
|---|---:|---:|---:|---:|
| Young oak | 8 m | 0.25 m | 6 m | 1.5 m |
| Open-grown oak | 22 m | 1.10 m | 24 m | 4 m |
| Woodland oak | 30 m | 0.80 m | 13 m | 13 m |
| Young coast redwood | 18 m | 0.50 m | 6 m | 2.5 m |
| Mature coast redwood | 60 m | 2.00 m | 12 m | 26 m |
| Old coast redwood | 90 m | 4.00 m | 18 m | 39 m |

These are chosen content targets, not claimed species population statistics.
Oak leaves are nominally 100 × 55 mm with size variation. Redwood needles are
nominally 20 × 2 mm; a 140–240 mm spray contains many needles and is recorded
separately from an individual needle. No voxel-size multiplier inflates these
physical authoring dimensions.

## Reproduce the specimens

Run from the repository root, with Rust 1.95 or later. Use a fresh output
directory: the exporter refuses to replace its existing files.

```sh
cargo run --release --locked -p lithium-gen --example arbor_export -- \
  --out target/arbor-r03
python3 scripts/arbor_preview.py target/arbor-r03 --revision R03
```

The optional preview script requires Pillow and NumPy. It creates three
contact sheets: whole-tree graph previews, the same graphs with foliage hidden,
and occupied-cell renders of native 1 cm crops. Whole-tree views use different
scales per panel; redwood foliage in those views draws the physical spray
envelope. They are not engine screenshots, full-tree voxel bakes or individual
needle renders. The detail views draw the actual semantic cell bytes, including
the sampler's gaps and minimum-thickness approximations.

The exporter writes a recipe manifest, diagnostic graph JSON, two detail crops
per specimen and `summary.csv`. Each crop defaults to 96 × 96 × 96 cells, or a
0.96 m cube. `--crop-edge` accepts 16–128 cm. Junction selection prefers a fork
small enough to fit the crop; foliage crops are centred on an attached record.
The files report measured geometry bounds, calibrated DBH, graph and BVH vector
capacity, elapsed times, occupancy and geometry digests.

### Measured six-specimen output

These values come from the release exporter on the R03 implementation. MiB
means 1,048,576 bytes; memory is retained vector capacity, not peak process RSS.
An oak foliage record is one leaf; a redwood record is one needle-bearing spray.

| Specimen | Measured height | Branches | Foliage records | Graph MiB | BVH MiB |
|---|---:|---:|---:|---:|---:|
| Young oak | 8.226 m | 1,343 | 10,231 | 1.53 | 2.86 |
| Open grown oak | 22.500 m | 3,073 | 82,543 | 10.60 | 16.47 |
| Woodland oak | 30.539 m | 1,920 | 36,880 | 5.33 | 7.83 |
| Young coast redwood | 18.002 m | 2,085 | 18,674 | 3.01 | 4.91 |
| Mature coast redwood | 60.003 m | 3,217 | 54,666 | 5.61 | 11.91 |
| Old coast redwood | 90.009 m | 5,693 | 143,003 | 21.15 | 28.83 |

All six measured DBHs equal their targets at the exporter's six-decimal
precision. Their twelve 96³-cell crops evaluate 10,616,832 cell positions in
total. The specimen graph digests, in catalogue order, are:

```text
6c5c1a4688317e8a  bd73daae8f351bd5  f00d7398e1637a8b
a471f0bd5316cd89  8ba4cf5ad3e60a8d  a9e7797b59f6eb05
```

The fixture acceptance tests check geometry and repeatability, not botanical
realism. CPU previews were inspected with and without foliage; the first
upward-biased oak fork rule was replaced by parent-local branching cones to
remove its narrow, parallel shoot bundles.

## Ten thousand variants

`TreeCatalogue::variants(10_000, seed)` expands the six templates in stable
round-robin order. It varies height, DBH, crown dimensions and foliage quantity
with correlated seeded authoring distributions. It does not claim biologically
fitted allometry or ecological competition. There is a stable prefix when the
requested count increases.

To retain only the recipes:

```sh
cargo run --release --locked -p lithium-gen --example arbor_export -- \
  --out target/arbor-recipes --count 10000 --seed 20261214 --manifest-only
```

To actually construct and validate all 10,000 graphs while retaining only
recipes, counts, dimensions, hashes and timings:

```sh
cargo run --release --locked -p lithium-gen --example arbor_export -- \
  --out target/arbor-audit --count 10000 --seed 20261214 --validate-only
```

This mode processes one graph at a time and checks distinct geometry digests.
It does not allocate a BVH or voxelize each tree. Its mean/p99 are graph
construction timings for the running host, not a runtime streaming benchmark.
Removing both flags exports every selected graph and two crops, so choose a
small count for visual iteration. A later asset cache should retain recipes
and selectively materialize graphs/regions; 10,000 full graphs and indices are
not intended to stay resident together.

### Actual 10,000-graph audit

The R03 release audit completed all 10,000 graphs with master seed `20261214`,
including graph validation and distinct geometry digests. Round-robin expansion
produced 5,001 oak and 4,999 coast-redwood recipes. The retained manifest and CSV
were independently checked for matching names/seeds, unique hashes and budgets.
All exported height/crown bounds also met the fixture tolerances: oak heights
were 94.8–104.6% of target and maximum horizontal widths 89.9–124.2%; redwood
heights were 100.0–100.1% and widths 87.3–120.2%. Exported DBHs differed from
their recipe values by less than one micrometre at CSV precision. These are
geometric checks, not biological accuracy or perceived-diversity measurements.

| Measurement | Result |
|---|---:|
| Completed graphs | 10,000 |
| Distinct geometry digests | 10,000 |
| Overall sequential audit time | 215.9 s |
| Mean `generate` time | 14.715 ms |
| p99 `generate` time | 51.604 ms |
| Largest graph vector capacity | 22,288,576 bytes / 21.26 MiB |
| Largest branch count | 6,831 |
| Largest foliage record count | 227,336 |

Environment: Linux x86-64, Rust 1.95 release profile, with concurrent workspace
compilation. `generate` time includes its graph validation but excludes later
hashing, bounds/report output, BVH construction and voxelization. Overall time
includes the audit's hashing and CSV work. These are measurements from this
host under load, not client hardware or engine frame-time promises. The audit
does not visually review all specimens or bake 10,000 full voxel trees.

The original R01 run found a seed-dependent endpoint rounding defect at variant 6 before
completion. Stem endpoints now preserve their declared height exactly, and a
regression covers that recipe. The complete reported run uses the fix.

## Centimetre sampling contract

`VoxelSampler` indexes branch segments and foliage in a deterministic BVH.
`sample_cm([x, y, z])` tests the closed 1 cm cell against swept woody volumes.
The cell centre at `([x, y, z] + 0.5) × 0.01 m`, relative to the tree base,
still selects bark/interior appearance and the foliage mask. Queries allocate
no heap storage. `rasterize_crop` checks dimensions, integer endpoints, volume and the
caller budget before reserving the x-fastest byte buffer. Adjacent and negative
coordinate crops use the same sampling lattice.

| Byte | Meaning |
|---:|---|
| 0 | Air |
| 1 | Inner wood |
| 2 | Bark shell |
| 3 | Oak leaf |
| 4 | Redwood foliage |

These are semantic classes, not engine material registry IDs. Inner wood wins
over bark and foliage at overlaps. The woody union is a sequence of swept
balls with linearly interpolated radii; the bark shell has no sculpted fissures.
Cells touched only by a woody boundary receive bark. Foliage has a minimum 1 cm
sampling slab/footprint, a lobed oak mask and a sparse redwood rib/needle-row
mask. Redwood ribs and selected feather axes additionally cover every touched
closed cell, with rows rooted inside and clipped to the sampling envelope. That
sampling convention is not the physical thickness of a leaf or needle.

**Coverage and support have separate contracts.** R01 centre sampling could
lose a 2 mm-radius twig entirely, or retain only diagonal cells after a 5 mm
translation. R02 includes cells touched on faces, edges or corners and tests
actual six-neighbour woody connectivity across those cases and millimetre
phases. Authored radii are preserved; sub-centimetre twigs can occupy multiple
centimetre cells. The separate `arbor_support` example checks 26-neighbour
foliage paths and records boundary uncertainty. These diagnostics do not
replace material-dependent runtime support rules or establish whole-tree
connectivity merely from an analytic attachment. See the
[coverage checkpoint](arbor-coverage.md) for the measured comparison and limits.

Full formulas and budgets are in [generation](systems/generation.md#9b-standalone-arbor-assets)
and [generation maths](systems/generation-math.md#9b-standalone-arbor-sampling).
Default graph admission is 25,000 branches, 200,000 centreline points, 25,000
buds and 500,000 foliage records. The default BVH admits one million segment
and foliage primitives. Graph capacity and BVH capacity are reported separately;
neither metric is process peak RSS or includes allocator overhead, validation
sets, exporter buffers or the Python preview renderer. There is no per-frame
CPU/GPU cost because this module is not invoked by the runtime.

## Diagnostic file layout

The JSON is an inspectable export, not a supported engine persistence format.
Branch points are `[x, y, z, radius]` in metres. A parent is either `null` for
the root or `[branch_id, segment, t]`. Foliage entries contain:

```text
[kind, centre[3], axis[3], side[3], envelope_length, envelope_width,
 leaf_length, leaf_width, shade, supporting_branch_id]
```

Kinds are 0 for an oak leaf and 1 for a redwood spray. The diagnostic JSON omits
buds and full foliage attachment records; retain the versioned recipe to rebuild
the complete asset. Geometry hashes are FNV-based diagnostic digests, not
cryptographic identities or cross-version persistence guarantees.

The crop format is a 48-byte little-endian header followed by raw class bytes:

| Offset | Type | Meaning |
|---:|---|---|
| 0 | 8 bytes | `LTCMVOX\0` |
| 8 | `u32` | Voxelizer version, currently 2 |
| 12 | 3 × `i64` | Minimum local centimetre coordinate |
| 36 | 3 × `u32` | Dimensions, x/y/z |
| 48 | `u8[]` | `x + y*nx + z*nx*ny` cell order |

`ARBOR_VERSION` and `VOXELIZER_VERSION` version graph interpretation and sample
rules separately. Cache invalidation must include the relevant version, full
recipe and any future material/coverage policy. No runtime cache is introduced
by this checkpoint.

## Verification

The [crown study](arbor-crowns.md) records the comparison against R02, the
native support audit and offline viewer. The [session handoff](1cm-next-steps.md)
records the workspace checks. Diagnostic graph counts and hashes match the
six exported summaries. All twelve native crop headers, lengths, semantic
classes and occupied-cell counts agree with the exporter. The catalogue
audit covers graph generation and dimension checks. Visual review covers
the reference specimens and six woodland seeds.

## Integration boundary and next work

The live application still uses its existing terrain generator at 16 cells per
metre. Its world generator version remains 35. The new fixture TOML is loaded
only by the standalone example, not the built-in terrain pack loader. No shader,
streaming stage, world mutation, physics rule or centimetre persistence format
is changed to consume these assets.

Next, build sparse bounded export with uniform interior classification,
region budgets, paging and recoverable metadata. Continue calibrating major
limb angles, upper crown density and old-redwood reiteration against references.
Full-size redwoods require a larger scene than the current centimetre
GPU preview window. Whole-tree 1 cm rendering and runtime performance remain
separate acceptance gates.
