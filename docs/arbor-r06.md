# Mixed stands and branch edits · R06

This is an offline experiment on the [R05 graph and sampling format](arbor-r05.md).
The default content pack, in-game terrain, shader, persistent saves and isolated
recipes are unchanged. No application CPU time or device memory is reserved.

## Reproduce

Run from the repository root. Create the outer directory first and use fresh
output directories for each capture. Python comparison uses NumPy and Pillow.

```sh
mkdir -p target/grove
cargo run --locked --release -p lithium-gen --example arbor_export -- --competition-study --out target/grove/study
cargo build --locked --release -p lithium-render --example arbor_gpu
target/release/examples/arbor_gpu stand-stream
target/release/examples/arbor_gpu stand target/grove/full 540 suite --software > target/grove/full.log
target/release/examples/arbor_gpu stand-lod target/grove/lod 540 trail --software > target/grove/lod.log
python3 scripts/arbor_stand_compare.py target/grove
cargo test --locked -p lithium-gen --test arbor_stand
cargo test --locked -p lithium-render --example arbor_gpu
```

Use `--hardware "NVIDIA GeForce RTX 3070 Ti"` instead of `--software` only with exclusive
access to the named adapter. The example requires SHADER_INT64. The four
available views are trail, crown, overlook and above. Each runs CPU checks
for every submitted camera and sunlight segment, including misses. Timings
include readback and host shading. The sky, ground and material colours
are diagnostic. No full game lighting or atmospheric renderer runs here.

## Growing a stand

The [generator](../crates/lithium-gen/src/arbor/stand.rs) accepts a slice
of one to 256 recipes with distinct horizontal positions. Supply the complete
overlap neighbourhood for each tree. Subtract integer centimetre positions
before conversion to metres. Querying one tree scans the slice once and tests
each non-root branch against candidate neighbours. Maximum pressure keeps
the result independent of input order. Large forests should query a spatial
index for each neighbourhood rather than generating a quadratic all-pairs list.

The isolated generator supplies the initial architecture. Each neighbour
with overlapping target radii and sufficient height contributes a pressure.
Multiply the squared positive directional cosine by the overlap divided by
85% of the subject radius, and by remaining height above the tip divided
by the neighbour's crown depth (minimum 1 m) times 1.8. Clamp each ratio
to 0–1 after scaling. Below the neighbouring crown base, multiply by 0.72.
See [growth maths](systems/generation-math.md) for the displacement. The
model is a geometric approximation. Trees do not sense actual occlusion,
compete for water, or grow over simulated years.

Order-three and finer shoots above 0.63 pressure die back with their
descendants. Their wood remains. Recompute bud directions, drop dead buds,
then populate foliage. A singleton retains the isolated output. Contextual
geometry needs a cache key covering the local inputs and algorithm revision.
A seed alone cannot identify a competed or edited graph.

In the study, woodland oak 103 grows beside mature redwood 202 at +650 cm X.
The three exports are diagnostic JSON with metre coordinates. The oak's
east extent changes from 6.44 to 4.46 m, its west extent remains 6.61 m.
Leaves fall from 80,034 to 73,665. Then remove the order-one limb with the
most descendant leaves. Limb 2235 and its descendants account for 523
branches and 18,254 leaves. This leaves 2,513 branches and 55,411 leaves.

Save the TOML `BranchCuts` record with the inputs. Regenerate the grouped
asset and call `cuts.replay(&asset)` before constructing a sampler. Replay
validates the source, matches its full geometry digest, rejects duplicate,
unknown or trunk IDs, removes subtrees, renumbers surviving attachments and
validates the result. Combine cuts in original ID space. The digest guards
against stale data and provides no cryptographic authentication. This edits
a copy of the graph. It does not invoke physics, felling or regrowth.

## Shared centimetre world

The [fixture](../crates/lithium-render/examples/arbor_gpu/forest.rs) places
nine oaks and five coast redwoods across a 30.72 × 30.72 m patch. Scaled
young specimens keep leaf dimensions unchanged. The 6 × 5 × 6 region
window spans 25.60 m vertically. Every tree must fit, including buried roots.
The base terrain has 2 cm height increments, a winding trail and tufted grass.
For each region, filter by bounds and sample intersecting 8³ blocks at their
signed tree-local origins. No alignment of stems to world blocks is needed.

Ground wins where occupied. For overlapping tree cells the lowest nonzero
semantic ID wins, in order of wood, bark, oak leaf and redwood spray.
Soil or trail uses 5, moss 6 and grass 7. Overlaps count non-air tree
writes onto existing tree cells. The check samples 8,192 positions per
tree in its bounding box, composing direct point queries separately from
the block sampler. The test is sampled, not exhaustive.

Graph and index vector capacities together have a 256 MiB admission check
after construction. World caps are 180 roots, 240,000 branches, 1.6 million
leaf entries and 120 MiB charged leaf payload. Sampling permits 4.2 billion
work units. Export permits five million child references. Packed device
storage is capped at 33,554,432 words (128 MiB). Graph construction,
interning, snapshot export, readback and verification need extra memory.

## Cache and distance experiments

The [CPU route](../crates/lithium-render/examples/arbor_gpu/forest/route.rs)
keeps two regions and stages one, each limited to 8 MiB charged leaf data,
90,000 entries, 5,000 branches and 350 million sampler work units. The
cache belongs to a single immutable fixture and overlay. Recreate it if
either changes. Each stage builds privately and applies edits last, including
explicit air. Cancelling stops sampling and discards the staged result. The
engine still walks remaining callbacks to finish the private region.
The route checks order after cancellation, two hits, five misses and eight
overlay reads including regeneration. The maximum observed payload at
stage boundaries was 3,988,288 bytes against a 24 MiB ceiling. This is a
synchronous CPU test. It does not measure worker latency or GPU residency.

The LOD trial measures distance from the trail eye to each 8³ block centre.
Use steps of 1, 2, 4 and 8 cm at 0, 6, 12 and 18 m. In each aligned cube,
retain the most common solid material if at least one eighth is occupied.
Break ties by lowest ID. Keep the same world coordinates and snapshot
format. Independently check 512 positions per tree by reconstructing their
entire coarse cubes from point samples. The reduction includes the ground.
The full voxel sampler runs first, so this tests storage and image error
only. No moving transition, temporal stability or generation speedup is
implied. Thin shoots and grass can disappear or thicken across bands.

## Catalogue and individual bakes

```sh
cargo run --release --locked -p lithium-gen --example arbor_export -- --out target/grove/solo --count 10000 --seed 20261214 --validate-only
cargo run --release --locked -p lithium-gen --example arbor_neighbours -- target/grove/neighbours.csv 10000 20261214
cargo run --release --locked -p lithium-gen --example arbor_bake -- woodland_oak target/grove/edited.ltarb --plot plot.toml --cuts target/grove/study/cuts.toml
```

For the last command, save this as `plot.toml` in the repository root.

```toml
[[site]]
name = "woodland_oak"
base_cm = [0, 0, 0]

[[site]]
name = "mature_coast_redwood"
base_cm = [650, 0, 0]
```

The plot names refer to the default recipes or the file supplied with
`--catalogue`. The requested subject must occur exactly once. Only the
subject is voxelised, in its local bake frame with root clearance. Apply
`--cuts` to the resulting graph before sampling. The study cut produces
digest `da74127d8eaae6d3` and 7,860,263 occupied voxels. The LTARB04
container and class mapping remain unchanged. Keep the plot with the
recipe and edits. LTARB04 alone cannot recreate the growth inputs.

The catalogue trial groups consecutive recipes in lots of six. Plant them
on an approximately hexagonal ring with radius 480–960 cm selected from
the first seed. Plot coordinates are local to each group and repeat across
plots. There are 1,666 complete plots and a final group of four. These
dense, mixed-age groups stress crown response. They are separate from
the 14 young trees in the camera test. At most three plots advance in
parallel. Each worker generates one graph at a time, and rows are committed
in recipe order. A failed run can leave a partial report. Check the exit
code and count. Join the two reports on name and seed.

## Export and image comparisons

```sh
target/release/examples/arbor_gpu stand-near target/grove/near 540 trail --software > target/grove/near.log
python3 scripts/arbor_stand_compare.py target/grove --profile near
target/release/examples/arbor_gpu stand target/grove/compact 540 trail --software --compact > target/grove/compact.log
cmp target/grove/full/trail.png target/grove/compact/trail.png
```

The near profile keeps 1 cm cells to 12 m and 2 cm cells to 20 m, then
uses 4 cm cells. The comparison script requires identical tree records,
image shapes and complete primary ray counts for the trail. It reports
absolute channel differences in the final 8-bit image, including shadows.
The error threshold counts pixels with any channel differing by more
than 32. A single view cannot establish temporal stability.

The optional `--compact` flag is independent of voxel size. It selects the
[foundation's branch sharing](1cm-tree.md) after composition and before
the wide upload. Equal subtrees can share records without changing a
single voxel. The comparison uses the same lens and unmodified shader.

## December 2026 reference run

All 10,000 isolated reports matched the R05 fields except elapsed time.
The grouped run produced 10,000 distinct full asset hashes. 9,942 changed
and 58 retained the isolated digest. Median reductions in record count
were 24.69% for 5,001 oaks and 16.89% for 4,999 redwoods. Oak records
represent leaves and redwood records represent sprays. These measurements
describe the generated plots, without biological calibration. The catalogue
stores graph metrics. The audit never voxelises 10,000 trees.

The camera fixture used 61,976,368 bytes of graph vectors and 118,958,224
bytes of sampler indexes. Across 180 roots, the reference had 618,377
unique leaves and 94,962,976 charged payload bytes. The 408 overlapping
tree writes were resolved before compression. The full pass checked
114,688 sample positions and 3,059,229 primary and sunlight segments across
four views on Mesa llvmpipe. The overhead lens crops outer canopy edges.
The 960 × 540 trail view is used for all image comparisons. Timings on
this shared CPU include substantial software and verification overhead.

| Trail detail | Snapshot bytes | Saving | Mean absolute channel error | Pixels above threshold |
|---|---:|---:|---:|---:|
| Full centimetres | 63,586,788 | 0% | 0 | 0 |
| Near, 12 and 20 m | 44,386,532 | 30.2% | 2.78 | 17,285 (3.33%) |
| 6, 12 and 18 m | 19,462,060 | 69.4% | 9.85 | 68,139 (13.14%) |

Both reduced variants passed 7,168 point checks each. Start with the
12 m profile for close walking views. The aggressive setting obscures
more sky, thickens thin branches and changes ground shadows. Future work
should evaluate moving lenses and use separate masks for wood and foliage
before choosing shipping distances.

The integrated foundation at `cba3935` exported 50,378 compact branches
from 50,519 live branches. The compact snapshot occupied 63,581,668 bytes,
a saving of 5,120 bytes over shared leaves. The trail PNG matched the
reference byte for byte (SHA-256
`b9bd372822093e766d3c09a0876d8735456eb8825c76654266c71146fc4a4066`).
Measured peak process RSS for the entire compact run was 1,034,384 KiB,
compared with 534,392 KiB for the shared suite on the earlier base. These
are separate runs under different load, not a controlled allocator profile.
Keep shared leaves as the default for unique trees. Re-evaluate compact
export on repeated instances. As a control the upgraded B03 fixture matched
60,198 records across twelve uploads and reduced 392,840 shared bytes to
284,280 compact bytes.
