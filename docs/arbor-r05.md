# R05 · Botanical trees in wide V2

This branch is an offline authoring and verification path for experimental
centimetre snapshots. The game still runs the legacy generator. B03 stays
fixed as a comparison fixture. Its hardware results do not apply to these trees.

## Quick start

Run from the repository root. Choose new output paths. The command-line
examples do not require the game to be running. The projection script needs
Pillow and NumPy.

```sh
cargo run --release --locked -p lithium-gen --example arbor_export -- --out target/trees5 --count 10000 --seed 20261214 --validate-only
cargo run --release --locked -p lithium-gen --example arbor_bake -- variant_00000 target/first.ltarb --catalogue target/trees5/recipes.toml
cargo run --release --locked -p lithium-gen --example arbor_bake -- young_oak target/oak.ltarb --verify
cargo run --release --locked -p lithium-gen --example arbor_export -- --out target/fixtures5 --relief
python3 scripts/arbor_bake_preview.py target/oak.ltarb target/oak-top.png target/fixtures5/000.junction.cmvox target/fixtures5/000.foliage.cmvox --top
cargo run --release --locked -p lithium-gen --example arbor_stream -- woodland_oak
```

Use `--manifest-only` in place of `--validate-only` to skip building graphs.
Graph and voxelizer versions are now 3. Keep R04 for exact reproduction of
v2 graphs. Regenerate catalogues from the v3 templates. Authored dimensions
and seed fields retain their interpretation, but branching and digests change.
The [LTARB04 layout](arbor-bake.md) stays the same. Its v3 example exports
use sculpted stems and the private diagnostic registry. The reader accepts
both v2 and v3 pairs. Use only trusted inputs.

### Captures

Use an isolated software Vulkan CPU adapter with shader Int64 support or
explicitly name a discrete device. There is no automatic fallback. On Windows,
use the exact adapter name printed by Vulkan. Each invocation creates one PNG.

```sh
cargo run --release --locked -p lithium-render --example arbor_gpu -- young_oak target/young.png 640 full --software --translate
cargo run --release --locked -p lithium-render --example arbor_gpu -- woodland_oak target/crown.png 800 walk --software --translate
cargo run --release --locked -p lithium-render --example arbor_gpu -- old_coast_redwood target/trunk.png 720 bark --hardware "NVIDIA GeForce RTX 3070 Ti"
```

The camera starts 164 cm above the base. Full views back away from the tree,
walk views look up and bark views face the lower stem. The image is square
with 64 to 2,048 samples per axis. Rays intersect the known region box before
quantisation to 1/4096 cm. Camera and direct-light shadow rays run through the
existing wide V2 compute shader in strips of 64 rows. The CPU checks every
returned ray against the exact snapshot walker, including status, material,
world cell, tied entry faces and the entry fraction for face hits. Host code
colours the hits with a diagnostic palette and sky. This is an isolated
renderer example. It does not invoke application lighting or terrain.

The translation option repeats a complete bake at a delta of
(1,024,000,000, −1,024,000,000, 1,024,000,000) cm. It compares the complete
ordered hit arrays, including probe counts, and the output pixels. Mismatch
aborts before image creation. The reference arrays cost up to 96 bytes
per pixel before image and temporary allocations. Use small captures first.
Uploads are capped at 32 million binary words (128 MiB). The ray work limit
is 32,768. Printed capture time includes CPU comparison, readback and shading.
It is unsuitable for estimating game frame rates.

## Growth and storage decisions

- Oak has more terminal shoots and leaves. Retain inherited vigour and
  whole-shoot admission. Exclude underground tips from the ellipsoid test.
- Redwoods have closer tiers, stronger downward branchlet bows, longer
  needle sprays, longer broken stubs and a seeded sector of reduced growth.
  Existing replacement leaders remain damage-dependent. Competition is a
  directional proxy. Adjacent trees do not yet exchange light or resources.
- The base of a thick curve swells into its parent. Irregular buttresses
  receive two tapering root forks each after crown construction. Underground
  tips carry neither leaves nor active buds. The roots use a flat soil datum.
- The conservative default sampler remains available. The optional
  `with_bark_relief` mode carves centimetre-scale grooves in thick main stems.
  Oak grooves intersect. Redwood grooves follow the axis. Damage of at least
  0.5 on a stem with DBH at least 0.8 m permits a one-sided basal opening.
  This stylised cut has no fire simulation or mechanical decay model.
- A region-level BVH rejection fills empty roots directly. A sufficient
  inner-capsule test skips full wood blocks away from potential openings.
  Mixed blocks use the existing class priority and shape predicates.
  The example permits 4.2 billion sampling units. It can reject a valid
  large recipe on region, work, storage or export limits. Graph validation
  alone does not guarantee successful whole-tree materialisation.

## Streaming contract

Each `RegionCache` borrows a single immutable sampler and fixes the base,
material IDs, registry, capacity and per-region limits. Drop it on any such
change. Each miss generates a private region using its absolute integer
address. Known air is different from an absent region. A returned region
knows nothing about neighbouring roots. Snapshot revisions are local.

`prefetch` stages up to four distinct keys concurrently. Keys are ordered
from highest to lowest priority. Success promotes all requested keys and
evicts least-recently-used entries. Failure or observed cancellation before
publication leaves the live cache untouched. Keep cancellation raised until
the job returns. A cancelled callback drains its current private root. Run on
background workers. Thread creation and transient allocations cost time.
Budget for the resident capacity plus up to four staged roots, as well as
any retained snapshots and exports. This is a count bound with per-region
budgets, not a process-wide byte cap.

The stream example visits regions nearest an eye first. It deliberately keeps
a complete oracle for validation, compares all roots, branch masks, child
references and canonical leaf bytes, then checks total occupancy. The measured
warm time covers retrieval only. Batch payload excludes metadata and old
entries. Live camera scheduling, distant proxies, persistent world edits and
a shared forest residency budget remain future application work.

## Reproduce the suite and gallery

```powershell
python scripts/arbor_verify.py target/check5 --quick --software
python scripts/arbor_verify.py target/rtx5 --hardware "NVIDIA GeForce RTX 3070 Ti"
python scripts/arbor_gallery.py path/to/r04/specimens target/fixtures5 target/gallery.html
```

The suite creates a new directory, preserves individual logs and writes
`captures.csv`. The quick option checks the translated oaks at 128².
The full suite runs eight views across six trees. The first two are repeated
at the distant anchor. Each invocation rebuilds the specimen from the recipe.
A hardware run needs the named device. No hardware results are claimed here.

The gallery takes the six original v2 graph JSON files and six matching v3
files in specimen order. R04 used the R03 graphs unchanged. The browser draws
wood segments and foliage axes at 5 mm coordinate precision. Motion temporarily
reduces the line count. The stationary view restores all graph records.
This is an inspection tool. Use the V2 captures to judge voxel surfaces.

## R05 observations

The Linux worker used software Vulkan via Mesa llvmpipe with LLVM 19.1.7.
All timing came from concurrent jobs. Avoid inferring speedups from these
numbers. The catalogue audit constructed 10,000 graphs with 10,000 distinct
geometry digests. The maximum branch count was 12,530 and maximum foliage
record count 492,914. The single-graph vector capacity peaked at 44,463,680
bytes, excluding indexing and scratch. Recipe fields matched the v2 audit
except for the version header. They represent 5,001 oaks and 4,999 redwoods.

| Specimen | Branches | Foliage records | Occupied cells | File bytes |
|---|---:|---:|---:|---:|
| Young oak | 2,153 | 21,885 | 1,139,678 | 2,446,186 |
| Open-grown oak | 5,073 | 184,432 | 19,391,275 | 27,905,973 |
| Woodland oak | 3,036 | 80,034 | 8,919,033 | 11,804,924 |
| Young redwood | 4,029 | 42,935 | 4,996,799 | 5,987,222 |
| Mature redwood | 6,073 | 121,291 | 65,357,417 | 25,257,210 |
| Old redwood | 10,507 | 300,810 | 319,304,796 | 70,424,147 |

All twelve 96³ relief crops agreed with independently decoded full exports.
The young oak passed 341,727,036 exhaustive positions. On vertical projections,
visible leaf area of woodland oak seed 103 changed from 44.5141 to 70.3693 m².
Mature redwood seed 202 changed from 68.4290 to 82.8401 m². Each pixel counts
the first visible class from above. These areas do not measure botanical leaf
area index or total leaf area. Increased detail raised the combined export
size from 73,954,704 to 143,825,662 bytes.

| Stream check | Regions | Cold total, ms | Warm retrieval total, µs | Peak batch leaf payload, bytes |
|---|---:|---:|---:|---:|
| Young oak | 8 | 339.692 | 6.249 | 1,321,848 |
| Woodland oak | 112 | 6,220.191 | 56.133 | 2,877,864 |
| Young redwood | 16 | 14,965.869 | 19.491 | 2,070,280 |

All 136 regions matched. The warm totals cover immediate repeat accesses
with at most four entries and exclude export and comparison costs.
