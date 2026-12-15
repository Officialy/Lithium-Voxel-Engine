# Native centimetre tree coverage and support

R02, 14 December 2026. This checkpoint changes `VOXELIZER_VERSION` from 1 to 2
while retaining `ARBOR_VERSION = 1`, the six physical recipes and graph
generation. It is independent of the current 16-cell-per-metre runtime.
The [arbor guide](arbor-generator.md) describes species architecture, export
formats and current measurements. These R02 results precede the
[R03 crown changes](arbor-crowns.md).

## Coverage decision

R01 asked whether a voxel's centre was inside wood. A physically connected
thin twig could miss every centre, while its leaf's minimum sampling slab
still produced cells. Translating the twig could leave isolated diagonal
cells instead of a face-connected branch.

R02 asks whether the closed voxel box touches the woody volume. Each segment
sweeps a ball whose radius varies linearly between the original endpoints.
An overlap on a face, edge or corner counts. This is a deliberate conservative
coverage rule: a twig smaller than one centimetre can occupy several cells,
especially on a grid boundary. Physical radii in the graph are unchanged.
The new volume definition also refines the old nearest-axis taper rule.

Cells newly covered by the woody boundary receive bark. The existing centre
rule continues to choose inner wood versus bark, and wood takes precedence
over foliage. The scalar overlap predicate evaluates piecewise quadratic
point-to-box distance in `f64` with a fixed eight-element stack array.
BVH bounds round outwards and queries use cell-box overlap. Foliage candidate
bounds also include an `f32` roundoff allowance for sequential endpoint sums;
that padding does not change occupied geometry. Neither queries
nor crop seams depend on a per-crop sampling offset. See
[generation maths](systems/generation-math.md#9b-standalone-arbor-sampling)
for the derivation and numerical guard.

The first wood-only change resolved the isolated oak samples but left small
gaps in some rotated redwood sprays. Version 2 therefore also covers the
closed cells touched by the spray's rib and selected feather axes. Each
feather is rooted on the rib and clipped to the minimum sampling envelope;
rows with anchors outside the envelope are discarded from the mask. The
existing minimum-thickness mask remains around those axes and retains holes
between rows. Physical foliage records and their hashes are unchanged.
Row candidates come from the query-cell projection, with no additional BVH
primitives, stored per-needle data or scan of the full row list per query.

This choice follows the distinction between geometric inclusion and desired
voxel topology discussed by Samuli Laine,
[A Topological Approach to Voxelization](https://research.nvidia.com/sites/default/files/pubs/2013-06_A-Topological-Approach/laine2013egsr_paper.pdf),
EGSR 2013, especially sections 3.1 and 3.2. The paper motivates the coverage
contract; the segment/box quadratic implementation here is a direct analytic
derivation, not an implementation of all algorithms in that paper.

## Connectivity is measured explicitly

The engine's current structural wood checks use six face neighbours
(`lithium-core/src/destruct/connect.rs`). Its detached-foliage search uses
26 neighbours and a material-specific maximum reach
(`lithium-core/src/foliage/search.rs`). The standalone diagnostic separates
these relations:

- A **wood component** is connected by shared faces within the crop. A crop
  can cut through a branch that reconnects outside, so several local
  components do not by themselves prove a broken complete tree.
- **Supported foliage cells** belong to a 26-connected foliage component
  touching observed wood in that crop. This reports a path, without imposing
  a runtime reach limit or claiming that the observed wood reaches the root.
- **Unsupported foliage cells** belong to a component with no observed wood
  path and no contact with a crop face.
- **Boundary foliage cells** belong to such a component that touches the crop
  boundary; continuation outside the crop is unresolved.

The isolated foliage audit selects evenly spaced record indices, including
the first and last, from each specimen. It retains only that leaf or spray
and its actual supporting branch segment, preserving the attachment fraction
and dimensions. Two centimetres of padding enclose the foliage sampling
envelope. This prevents neighbouring canopy leaves from hiding a missing
connection to the record's own support. A leaf completely hidden by wood is
reported separately as having no foliage cells.

The diagnostic is bounded to 12 specimen templates, 1–4,096 sampled records
per specimen, and 128³ cells per requested crop. It processes one isolated
record at a time. Its BFS queues and visitation buffers are diagnostic memory;
they are not retained by `VoxelSampler` or used during individual queries.

## Reproduce the diagnostics

Use a fresh output directory because both examples refuse to replace existing
files. Run from the repository root:

```sh
cargo run --release --locked -p lithium-gen --example arbor_support -- \
  --out target/arbor-support-r02 --leaf-samples 256
cargo run --release --locked -p lithium-gen --example arbor_export -- \
  --out target/arbor-r02
python3 scripts/arbor_preview.py target/arbor-r02 --revision R02
python3 scripts/arbor_coverage_preview.py \
  ../lithium-arbor-r01/target/arbor-support-r01 \
  target/arbor-support-r02 --out target/arbor-r02
```

Before running the comparison command, prepare its controlled R01 baseline
from the R02 repository root:

```sh
git worktree add --detach ../lithium-arbor-r01 \
  85aaf4e335966038bb22c76f9b056e980b40bdea
cp -R crates/lithium-gen/examples/arbor_support \
  ../lithium-arbor-r01/crates/lithium-gen/examples/
(
  cd ../lithium-arbor-r01
  cargo run --release --locked -p lithium-gen --example arbor_support -- \
    --out target/arbor-support-r01 --leaf-samples 256
)
```

The harness is new in R02 but uses only public APIs available on R01. Its
baseline output stays inside the detached worktree, and the comparison path
above points there explicitly. The baseline sampler is not retained as a
selectable production mode in R02.

`fixtures.csv` contains the four synthetic twig cases, semantic cell counts,
wood components, foliage support categories, hashes and crop timing.
`leaves.csv` contains every sampled isolated record; `leaf_summary.csv`
aggregates by specimen. First-record crops and the first unsupported crop,
when present, are retained for visual inspection. The comparison image draws
actual class bytes projected from above, with a one-centimetre grid.

## Measured support results

The paired audit uses the same 256 record indices per specimen and the same
diagnostic harness against R01 and R02. A separate R02 run increases the
sample to 4,096 records per specimen. Counts below are records with at least
one unsupported foliage cell, rather than the number of unsupported cells.

| Specimen | R01 failures / 256 | R02 failures / 256 | R02 failures / 4,096 |
|---|---:|---:|---:|
| Young oak | 225 | 0 | 0 |
| Open-grown oak | 187 | 0 | 0 |
| Woodland oak | 211 | 0 | 0 |
| Young coast redwood | 239 | 0 | 0 |
| Mature coast redwood | 224 | 0 | 0 |
| Old coast redwood | 190 | 0 | 0 |
| **Total** | **1,276 / 1,536** | **0 / 1,536** | **0 / 24,576** |

The larger R02 audit contains 1,331,600 foliage cells, all connected through
foliage to the record's own supporting wood. No sampled record lost all of
its foliage cells, and no boundary-unresolved foliage was reported.
This is evidence for those selected records, not a universal proof for every
possible recipe or a full-tree voxel bake. The previously observed 14 failing
redwood records also form a committed regression test.

The paired synthetic fixtures keep the same 4 mm-diameter twig and physical
foliage. Between sample planes, R01 retains only the trunk and loses the twig;
after a 5 mm vertical translation, it has 29 face-disconnected wood components
within the crop. R02 has one wood component in both placements. All retained
foliage in the R02 oak and redwood fixtures has a 26-neighbour path to that wood.

| Fixture | R01 supported / total foliage cells | R02 supported / total foliage cells |
|---|---:|---:|
| Oak, between sample planes | 0 / 112 | 108 / 108 |
| Oak, shifted up 5 mm | 56 / 56 | 54 / 54 |
| Redwood, between sample planes | 0 / 108 | 154 / 154 |
| Redwood, shifted up 5 mm | 54 / 54 | 77 / 77 |

The shifted R01 leaf can touch an isolated piece of twig: foliage-to-wood
support alone does not imply root connectivity. That is why the wood component
measurement is reported separately. Different foliage totals also reflect
wood taking precedence and the new conservative redwood axes, not changes to
physical leaf dimensions. Whole occupied cells overstate subcell twig and
needle volume; these bytes are not a calibrated mass or optical coverage field.

The twelve 96³-cell detail crops from the full generated specimens were also
checked with an independent `scipy.ndimage.label` component analysis. None
contains an enclosed unsupported foliage component. Some components reach
the crop boundary without observed wood: for example, 114 cells in seven
components in the open-grown oak foliage crop, and 99 cells in ten components
in the old-redwood foliage crop. Their continuation is unresolved outside
the crop; separated groups in those previews must not be presented as proof
of a broken complete tree. The isolated-record audit avoids that ambiguity.

## Export cost and retained storage

All six graph hashes match R01. Graph vector capacity remains 1.58–21.15 MiB
per specimen and BVH vector capacity 3.86–28.83 MiB. No per-needle records or
extra BVH primitives were introduced. Each native detail crop has 884,736
class bytes; all twelve sample 10,616,832 positions in total. Conservative
coverage changes occupied-cell counts:

| Specimen | R01 junction | R02 junction | R01 foliage crop | R02 foliage crop |
|---|---:|---:|---:|---:|
| Young oak | 51,886 | 61,166 | 5,904 | 7,522 |
| Open-grown oak | 19,689 | 25,092 | 5,200 | 7,615 |
| Woodland oak | 28,422 | 35,746 | 6,575 | 8,598 |
| Young coast redwood | 18,273 | 22,857 | 6,419 | 10,073 |
| Mature coast redwood | 9,118 | 12,092 | 4,973 | 7,906 |
| Old coast redwood | 3,465 | 6,016 | 3,521 | 5,793 |

The final release export completed the six graph/index builds, JSON files and
twelve crops in 5.654 s. Individual pairs of crops took 373–586 ms in that
run. The paired 1,536-record support audit took 1.099 s; the expanded
24,576-record audit took 10.934 s. Peak process RSS measured by the parent
process was respectively 50,116 KiB for the specimen exporter, 24,308 KiB for
the paired support diagnostic, and 24,024 KiB for the expanded diagnostic.
RSS and reserved vector capacity measure different things.

Environment: Linux x86-64, Rust 1.95 release profile, shared host with
concurrent workspace checks and diagnostic runs. These are single execution
measurements, not mean/p99 benchmark samples, client hardware measurements or
engine frame-time targets. The authoring API still has zero live-runtime
per-frame CPU/GPU cost because the application does not invoke it.

## Repository verification

The final Rust 1.95 gate used
`RUST_TEST_THREADS=1 CARGO_BUILD_JOBS=4 bash scripts/check.sh` and exited 0.
Formatting and strict workspace/all-target Clippy passed. The workspace
reported **1,781 passed, 0 failed and 98 existing ignores**; the separate
built-in default-pack recheck passed one repeated test. The total includes
all 44 arbor tests: 24 unit tests, 12 existing integration tests and eight
new coverage integration tests.

`cargo test --locked --workspace --example arbor_support` separately passed
both diagnostic connectivity tests on the final source. The Rust source
manifest (1,105 files), `Cargo.lock` and release executable hashes were
unchanged across the final gate and example checks.

The coverage cases include 3,000 minimum-radius twig placements over 1,000
integer-millimetre phases and three directions, closed face/edge/corner
contacts, accepted attachment tolerance, segment reversal/subdivision,
negative and large coordinates, unpruned candidate comparisons, crop seams,
two/four-worker equality and the 14 observed redwood support regressions.
Independent geometric oracles and the bounded diagnostics complement the
public tests. They retain the support scope described above.

The first parallel workspace test run stopped on an existing core real-time
assertion: 32 simulation steps were observed after a nominal 250 ms sleep,
where the test allows at most 31. The same built test passed in isolation,
then passed inside the complete serial gate without a source change or a
weakened assertion. Serializing independent tests does not remove the explicit
multi-worker checks inside individual tests. The raw failed and final logs
are retained in the R02 asset pack.

All six geometry JSON exports and their recipe manifest remain byte-for-byte
identical to R01. Header, payload, class, count and support-total checks passed
for the final exported data. Documentation links and whitespace checks passed.
No GPU acceptance test was run for this CPU authoring checkpoint.

## Limits and next acceptance

This remains a CPU authoring sampler. It does not bind semantic classes to
materials, create centimetre world regions, simulate felling or stream a full
redwood. Its graph and index budgets remain separate from crop allocation.
The bounded tests and sampled leaf audit do not materialize every voxel of
all 10,000 trees, or establish a runtime support reach suitable for 1 cm cells.

For arbitrary manually supplied kilometre-scale segments, the graph
validator's `f32` interpolation can differ from the promoted endpoint line.
The admitted attachment tolerance is therefore not a universal proof that
every pair of swept volumes intersects. Generated specimens use much shorter
segments; their measured evidence is kept separate from that broader claim.

Before live integration, resolve material names, express foliage reach in
physical units, enforce region and upload budgets, and test cross-region
support and edit behaviour. Whole-tree export needs hierarchical empty/full
classification and paging; dense bounding-box allocation remains unsuitable.
