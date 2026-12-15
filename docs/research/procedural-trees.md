# Realistic procedural oak and redwood trees at 1 cm

Status: research and proposed implementation, 14 December 2026. No botanical
generator, specimen renders or performance results are implemented by this
document. Source audit: `1c59567eab2bd7c73543dc3803f297533180d55a` on
`hard-fork/1cm-foundation`. Research branch: `research/procedural-trees`.

Implementation follow-up: [the standalone arbor checkpoint](../arbor-generator.md)
records the first working graph generator, physical specimens, bounded detail
voxelizer and actual verification. The research comparisons below remain the
design rationale; proposed growth and runtime features are not implied complete.

The [R03 crown study](../arbor-crowns.md) uses seeded directional growth.
The space colonization and light simulation proposals remain open.

## 1. Recommended direction

Build a deterministic, species-aware **branch graph in local physical units**,
then convert that graph to exact centimetre geometry in bounded spatial
batches. Use architectural rules for the trunk and main branches, constrained
space colonization for secondary crown structure, and a separate thickness
pass. Start with explicit oak and coast-redwood profiles. Add light-driven
branch survival once the basic shapes are convincing.

This is an engineering recommendation, not a claim that a published algorithm
has already met Lithium's quality or performance requirements. Keep the
current inexpensive tree generator as a comparison baseline during the
prototype; compare structural and voxel results before selecting complexity.

The initial interpretation of the requested species is:

- Pedunculate/English oak, *Quercus robur*.
- Coast redwood, *Sequoia sempervirens*.

Giant sequoia, *Sequoiadendron giganteum*, should receive a distinct profile if
requested. The first deliverable should generate static specimens. Simulating
real years, photosynthesis and resource transport is a later product decision.
The collection target is 10,000 reproducible variants; this does not imply that
10,000 trees must all occupy GPU memory at full centimetre detail simultaneously.

### Architectural separation

```mermaid
flowchart TD
    A["Species, seed and growth setting"] --> B["Branch and bud graph"]
    B --> C["Woody shape and bark"]
    B --> D["Attached leaves and sprays"]
    C --> E["Bounded spatial voxelizer"]
    D --> E
    E --> F["Exact 1 cm regions"]
    F --> G["Derived render detail"]
    F --> H["Queries and persistent edits"]
```

The authoring graph is continuous or finely quantized local geometry. The
engine's authoritative result remains discrete centimetre cells. The graph
does not introduce triangle-based authority or replace the existing storage
architecture. Growth steps and light sampling need not use a 1 cm spacing.

## 2. What Lithium already provides

These are source observations at the revision above, not new implementations.

| Existing code | What it does | Consequence for this work |
|---|---|---|
| [Tree construction](../../crates/lithium-gen/src/terrain/trees/build.rs) and [Tree data](../../crates/lithium-gen/src/terrain/trees/mod.rs) | Generates metre-space tapered limbs, twigs and foliage before rasterization | Reuse the separation of shape generation and voxel output |
| [Species configuration](../../crates/lithium-gen/src/terrain/trees/species.rs) | Content-driven shapes, dimensions, size classes and material names | Extend physical species data without silently changing old field meanings |
| [Existing leaf masks](../../crates/lithium-gen/src/terrain/trees/leaves.rs) | Oak and needle-pattern outlines and their rasterization | Reuse outline ideas; correct the scale and attachment model |
| [Tree cache](../../crates/lithium-gen/src/terrain/trees/cache.rs) | Shares generated trees through `Arc<Tree>` in ordered map shards | Preserve deterministic reuse; replace entry-only budgeting for large assets |
| [Generation maths](../../crates/lithium-gen/src/math/mod.rs) | Pinned pure-Rust transcendental functions | Retain the reproducibility discipline in new growth code |
| [Centimetre coordinates](../../crates/lithium-core/src/centimetres.rs) | Checked global integer cell addresses | Place tree-local geometry using checked integer roots |
| [Centimetre tree](../../crates/lithium-core/src/cm_tree.rs) and [leaf codecs](../../crates/lithium-core/src/cm_leaf.rs) | Uniform subtrees, compressed 8³ leaves, immutable snapshots and revision checks | A useful target for bounded import; no new VDB dependency is required |
| [Centimetre GPU consumer](../../crates/lithium-render/src/cm_gpu.rs) | Isolated exact queries in windows of at most two 5.12 m regions per axis | Full-size trees need a different preview or a later larger-window integration |

### Existing limitations to address explicitly

The existing `Tree` uses a flat list of limbs rather than a parent/child graph.
It lacks stable branch IDs, branch order, bud state and historical growth.
Broadleaf construction has a small fixed hierarchy, while conifers use a
straight trunk and whorls. These are useful baselines but insufficient on their
own for the requested botanical variety.

`Species::resolve` limits base species height to 16 m and crown radius to 5 m.
Size classes can multiply dimensions up to 4×, and placement bounds account for
those classes. Thus these are not universal final-tree limits, but simply
raising the limits would not produce credible mature redwoods.

The [built-in oak](../../crates/lithium-content/pack/generator.toml) has
`leaf_size_vox = [10, 20]`. Species resolution multiplies these values by
`1.0 / 16.0`, producing plates 0.625–1.25 m across. They currently function as
coarse foliage shapes. Introduce explicit leaf length/width in millimetres or
centimetres and separately identify a foliage unit as a leaf, shoot or spray.
Do not reinterpret the old voxel-sized field in place.

Legacy rasterization writes to a dense 64³-byte scratch chunk. Its coarse-LOD
inflation and omission of small features are display choices, not a suitable
definition of the new exact centimetre asset. The current centimetre backend
has `fill_region`, `fill_box` and `edit`, but no public bulk compressed-subtree
importer, attached procedural evaluator, paging or integrated application
world. Its material values are u8 IDs, not per-cell opacity or attribute records.

The [project charter](../project-bible/architecture/00-charter.md) and
[hierarchical generation proposal](../project-bible/architecture/06-generation.md)
already require exact reconstructible geometry, pinned generation, bounded
leaf scratch, explicit unknown data and conservative classification. This
proposal follows those requirements. The application remains at 16 cells/m;
the separate centimetre prototype does not close the migration gates.

## 3. Approaches researched

### Comparison

| Approach | Useful properties | Cost or weakness | Recommended role |
|---|---|---|---|
| Stochastic parametric rules / L-systems | Explicit topology, branch order, shoot placement and species controls | Simple rules repeat; environment response needs additional logic | Main architecture and shoot rules |
| Weber–Penn-style geometric generation | Direct silhouette, taper and branching controls; compact recipes | Plausible appearance does not imply physiological calibration | Fast baseline and first species scaffolds |
| Space colonization | Irregular branching guided by a crown volume | Unrestricted growth can lose species-specific bud and branch rules | Secondary crown structure, especially oak |
| Self-organizing bud growth | Light/space competition, leader control and branch survival | Iterative work and more difficult calibration | Incremental improvement after the first specimens |
| Functional–structural simulation | Organ growth tied to physiological resource production and use | Many species parameters and substantially larger scope | Later ecological growth, if needed |
| Inverse procedural fitting | Derives generator parameters from reference tree models | Needs reference data and an optimization pipeline | Calibration of species presets |
| Environmental deformation of skeletons | Adapts existing trees to obstacles and neighbours | Needs an explicit policy for when an asset changes | Optional placement-aware forest variants |

### What the papers contribute

**L-systems.** Prusinkiewicz and Lindenmayer distinguish random geometry from
random production rules: changing angles alone retains topology; stochastic
rewriting can change the branch structure itself [R01]. A Rust implementation
can use typed bud and shoot rules without first implementing a grammar language.

**Geometric models.** Weber and Penn target convincing tree geometry using
parameterized branching and form [R02]. This is a useful baseline for a fast
asset generator and a reminder that static visual realism need not begin with
a full biological simulator.

**Space colonization.** Runions and colleagues grow a skeleton toward points
distributed in crown space. Influence distance, point removal distance and
point distribution control the resulting structure [R03]. For this project,
restrict candidate growth sites to species-appropriate buds and reserve the
main leader/scaffold. Use a spatial index instead of all-to-all searches.

**Self-organization.** Pałubicki and colleagues combine local branching
geometry, competition for light or space, and internal signalling [R04]. This
is the closest research model for the proposed hybrid. Introduce its ideas
incrementally: bud eligibility, directional opportunity, then branch survival.

**Functional–structural models.** LIGNUM represents segments, branching points
and buds, with annual growth tied to photosynthetic resources after respiration
[R05]. Implementing that scope would require biological calibration that the
initial static-asset task does not need.

**Reference fitting and adaptation.** Inverse Procedural Modelling of Trees
fits a stochastic generator to input tree models [R06]. Plastic Trees adapts
skeletal trees in response to surrounding light and obstacles [R07]. Both are
useful later, when a few approved specimens and a forest placement system exist.

### Practical choice

Start with the geometric scaffold plus explicit topology. Add constrained
colonization to one oak crown and compare it against the baseline with foliage
hidden. Keep it only if it improves branch distribution at an acceptable cost.
For redwood, keep trunk/leader control explicit and use local growth primarily
on lateral branch systems. Add coarse environmental competition after isolated
specimens are recognizably different and reproducible.

Noise is useful for correlated curvature and surface detail. It is not a
substitute for branch architecture. A voxel cellular automaton would tie the
growth problem to the largest data representation; it is not the preferred
first implementation. Learned synthesis is also unnecessary for the first
two species without a validated training/reference pipeline.

## 4. Species design and first specimens

### Pedunculate oak

Forest Research describes open-grown oak as bushy with weak overall leader
control, and the European tree atlas describes broad isolated crowns with
horizontal principal limbs [R08, R09]. Use several competing scaffold axes,
irregular fork heights and wide lateral reach. Preserve different forms for
open-grown and crowded woodland trees.

The botanical terms apical dominance and apical control should not be treated
as identical: current-shoot bud suppression differs from long-term control of
lateral axes. The oak monograph explicitly distinguishes them [R10]. In the
generator, expose these as separate behaviours if both are simulated.

Oak leaves have rounded lobes and are approximately 10 cm long in the UCC
description [R11]. That supports recognizable close-range footprints at 1 cm,
while physical thickness and small buds remain below the grid. Use attached
leaves along short shoots, not isolated leaves scattered through a crown solid.

Proposed visual controls are correlated limb curvature, sagging main branches
with rising tips, asymmetric crown lobes, internal gaps and age-related bark
relief. These are authoring choices to validate against references. Veteran
features such as dead axes, cavities and reduced crown should be explicit
history options rather than mandatory consequences of a large size.

### Coast redwood

HortFlora describes a tapering buttressed trunk, an often bare lower third to
half in older trees, drooping branches and fibrous bark. Lateral leaves are
1–2.5 cm long and two-ranked; leaders carry a different, smaller foliage form
[R12]. Model a strong main axis, height-dependent lateral reach and distinct
needle-bearing shoots. Avoid a scaled-up generic pine with identical rings.

Redwood crown research connects damage and broken leader control with
reiterated vertical trunks on limbs [R13]. Add broken tops and replacement axes
as a later structural feature. Large or old redwoods need not all have highly
reiterated crowns; preserve simpler forms too.

Redwood needles can be only one to three cells long and narrower than a cell.
Use a sparse, feather-like shoot pattern as the initial voxel representation.
Separate the individual needle dimensions from the larger spray envelope.
Do not assign every needle a fully opaque thick cuboid and describe the result
as physically exact. Subcell coverage would require additional rendering/data
work; it is not present in the centimetre material format today.

### Proposed specimen matrix

The following are **art-directed test targets**, not measurements of real
specimens, fitted allometric equations, or age estimates. DBH denotes diameter
at breast height (use a documented 1.3 m reference in this asset schema), not
basal diameter. Seed IDs below are reserved fixture choices, not generated data.

| Fixture | Seed | Height | DBH | Crown width | Purpose |
|---|---:|---:|---:|---:|---|
| Young oak | 101 | 8 m | 0.25 m | 6 m | Branching, taper and individual leaves |
| Open-grown oak | 102 | 22 m | 1.1 m | 24 m | Low forks and spreading scaffold |
| Woodland oak | 103 | 30 m | 0.8 m | 13 m | Competition and elevated crown |
| Young coast redwood | 201 | 18 m | 0.5 m | 6 m | Central leader and narrow crown |
| Mature coast redwood | 202 | 60 m | 2.0 m | 12 m | Tall clear bole and lateral sprays |
| Irregular old coast redwood | 203 | 90 m | 4.0 m | 18 m | Buttress, broken top and reiteration |

The last specimen is a stretch topology fixture. A simple older redwood can
precede damage/reiteration support. For each fixture produce a leafless view,
a foliated view, a trunk junction close-up and a native-centimetre crop. Use
consistent lighting and camera settings when comparing algorithms. A coarse
whole-tree preview must clearly report its spacing and cannot serve as proof
of native 1 cm detail.

## 5. Proposed generator stages

### 5.1 Recipe and reproducible identity

Persist species/profile revision, generator revision, master seed, sampled
physical parameters, growth setting, damage events and material bindings.
Pin the voxelization policy separately. A seed without the generator and
profile versions is not an enduring asset identifier.

Use independent keyed random streams for architecture, foliage, bark and
damage. Key local choices by stable branch/bud IDs. Changing bark detail must
not consume random values that change the entire skeleton. Keep generation
independent of thread count, cache misses and spatial request order. Combine
parallel outputs in a stable key order and pin transcendental implementations.
Cross-platform determinism still needs executable tests; a seeded PRNG alone
does not prove it.

### 5.2 Species scaffold

Construct the main axis, root flare and principal branch attachment sites.
Store parent ID, attachment parameter, branch order, local curve, radii, tissue
age class and live/dead status. An explicit graph enables thickness propagation,
attachment checks, damage and later wind without inferring a tree from voxels.

Use tree-local coordinates around a checked global centimetre root. Avoid
putting a distant world location into an f32 and then adding a small leaf.
Lengths, radii and curve errors should be physical quantities. The graph's
definition must stay fixed when requesting a different preview spacing.

### 5.3 Crown development

Sample opportunities in a non-spherical crown envelope. Subtract obstacle
regions and reserve intended gaps. Give eligible buds a restricted perception
region, directional persistence and species-specific branching constraints.
Local opportunities guide extension; branch order and leader control determine
which buds may respond. Use a spatial hash/grid or bounded nearest-neighbour
index; a 1 cm light or opportunity grid is unnecessary.

Bound iteration count, active buds, graph nodes, spatial-index memory and total
work. Stop when no buds can grow, opportunities are exhausted or a budget is
reached. Report exhaustion instead of silently accepting a half-grown tree as
a normal completed specimen. A preview may explicitly show partial progress.

For environmental effects, initially use a coarse directional opportunity
field. A later light solver can drive bud survival and suppression. Give
forest-edge and open-grown settings different opportunities while preserving
the individual's identity. Define whether placement adjustments are baked or
regenerated before allowing neighbouring trees to change an existing asset.

### 5.4 Thickness and junctions

A useful initial graphics heuristic is

\[
r_{parent}^{p}=\sum_i r_{child,i}^{p}.
\]

At `p = 2` this preserves cross-sectional area at a fork. It is an authoring
heuristic, not a universal law for total trunk diameter. The original pipe
model relates supported foliage to conducting area and includes retained
disused wood [R14]. Use descendant demand to allocate thickness, then constrain
the overall stem to target DBH and a taper profile. Preserve older wood when
foliage dies; otherwise pruning would incorrectly make a huge trunk shrink.

Add root flare and branch collars separately. Blend intersecting woody
volumes locally so limbs meet without disconnected seams or spherical blobs.
Do not apply unbounded smoothing across neighbouring unrelated branches.
Species-specific buttress and junction features should survive voxelization.

### 5.5 Foliage and bark

Attach oak leaves to identified shoots and redwood sprays to identified
branchlets. Store compact shoot recipes where possible instead of expanding
every needle in all 10,000 trees. Expand only the spatial subset needed for a
preview or voxel region. Preserve stable IDs so regeneration yields the same
foliage at region boundaries.

Model silhouette-changing bark ridges at centimetre scale with directional
fields aligned to the trunk/branch axis. Keep smaller surface colour and
roughness detail in shading where appropriate. Randomly assigning a different
material to every interior wood voxel damages compression without improving
the visible trunk. Bark, wood and cavities are separate semantic regions; a
surface-only model must not accidentally make every trunk hollow when cut.

## 6. Voxelization and storage

### 6.1 Define the sampling contract

The same recipe must answer the same occupancy/material query everywhere.
Choose a versioned sampling rule for each primitive family. Centre-inside
sampling is a useful closed-wood reference; thin twigs and leaves may need
explicit conservative intersection or minimum-footprint rules to remain
visible. Those choices thicken subcell features and must be documented.
Neither centre sampling nor conservative occupancy can represent true
subcentimetre leaf thickness on a binary centimetre grid.

Test attachment under a declared cell-adjacency rule and retain botanical
ownership in the graph. Wood must have explicit precedence over overlapping
foliage. Cavity operations must be scoped to their intended woody volumes.
Use the same coordinate origin, half-open boundaries and material tie-breaks
across all region requests.

The existing foliage support search measures reach in voxel steps; at a finer
grid its physical meaning changes. Sparse individually attached leaves also
have different connectivity from the current coarse plates. Treat attachment,
detachment and wind integration as separate work, not an automatic benefit of
changing generation density.

The implemented [R02 coverage checkpoint](../arbor-coverage.md) now uses
closed-cell intersection for wood, with a separate foliage support audit.
Laine's topological treatment [R17] explains why point sampling thin volumes
can lose connectivity and why boundary inclusion must be an explicit choice.
The prototype's conservative rule preserves physical graph radii while
allowing multiple centimetre cells to cover a thinner twig.

### 6.2 Traverse geometry hierarchically

1. Query only branch, bark and foliage primitives overlapping the requested box.
2. Prove empty regions and skip them.
3. Prove homogeneous solid interior regions and emit uniform materials.
4. Split uncertain regions; evaluate dense 8³ scratch leaves only where the
   region cannot be proven empty or homogeneous.
5. Compress each mixed leaf with the existing canonical codec.
6. Publish bounded batches with explicit revision and admission handling.

Do not allocate a complete dense tree bounding box. Do not enumerate a whole
redwood into a huge `Vec<(WorldVoxel, u8)>`. Existing edit APIs are adequate for
small correctness fixtures; a public bounded construction/import path is a
later implementation slice.

Classification must be conservative. Testing only box corners misses enclosed
branches. A centre value plus a **proven** Lipschitz bound can classify a field;
an approximate tapered-cylinder distance with bark noise is not automatically
a unit-Lipschitz signed distance. Include every displacement and material
boundary in the bounds; classify as mixed when no proof is available.

OpenVDB's uniform tiles and mixed leaves demonstrate the storage principle
[R15]. GigaVoxels demonstrates demand-driven production and caching of visible
detail [R16]. These are relevant precedents, not a recommendation to replace
Lithium with their libraries or a performance guarantee for mutable trees.

### 6.3 Memory arithmetic

At 1 cm, one cubic metre contains 1,000,000 cells. The examples below use
decimal GB and one uncompressed material byte per cell, including air. They
are dense bounding-box calculations, not predictions of sparse file sizes.

| Illustrative bounding box | Logical cells | One-byte dense storage |
|---|---:|---:|
| Oak, 20 m × 25 m × 20 m | 10,000,000,000 | 10 GB |
| Tall redwood, 20 m × 100 m × 20 m | 40,000,000,000 | 40 GB |

Ten thousand such dense assets would be 100–400 TB. Sparse storage removes
air, but solid wood itself can still be large: an illustrative untapered
cylinder 2 m in diameter and 50 m long is about 157 m³, or 157 million 1 cm
cells. Uniform interiors and boundary-only refinement matter even after empty
space is removed. This cylinder is a dimensional example, not a redwood model.

Moving from Lithium's legacy 6.25 cm cells to 1 cm increases dense sampling
by `6.25³ = 244.140625` for the same physical box. Smooth boundary cell counts
scale approximately with the square of resolution, but foliage has many thin
surfaces and does not have a universal compression ratio.

### 6.4 Keep four different budgets

| Layer | Stored data | Policy |
|---|---|---|
| Catalogue | Seed, profile/version, physical parameters and history | Keep all 10,000 descriptions |
| Graph cache | Expanded branches, shoot recipes and spatial index | Bound bytes and rebuild work |
| Exact voxel cache | Compressed regions plus persistent edit overlays | Materialize requested space; retain exact logical truth |
| Render cache | Derived coarser geometry and resident GPU pages | Budget by screen-space need and device limits |

Do not regenerate growth every frame. Cache reusable graphs and voxel regions,
define invalidation keys, and persist overrides including explicit air edits.
A missing region is unknown, not air. GPU residency is not evidence that a
tree exists or has been destroyed. Arbitrary rotations generally change a
world-aligned voxelization; sharing complete baked assets requires compatible
transforms or an explicit object-local representation. Fractional translations
also require a defined resampling policy.

No per-tree memory or runtime benchmark has been measured. Conditional
arithmetic is useful for planning: if a baked variant averages 100 MB, 10,000
variants occupy 1 TB; at 1 GB each, they occupy 10 TB. Measure representative
oak and redwood samples before committing to baking the entire catalogue.

## 7. Creating 10,000 useful variants

Sample coherent sets of variables: species, growth habit, life stage, height,
DBH, live crown ratio, crown width, lean, branch survival and damage history.
Height and DBH should not be independent uniform draws over arbitrary ranges.
A woodland oak and open-grown oak can share a species while differing in crown
allocation. Structural age is not a precise prediction of calendar years.

Begin with a balanced two-species evaluation catalogue if no mix is specified,
then move to world-appropriate weights. This is a test allocation, not an
ecological population estimate. Stratify meaningful habits and sizes, sample
within those bins, and retain unusual but plausible specimens deliberately.

Use shape measurements to detect accidental sameness: height, DBH, crown
width, clear-bole height, fork count, branch-order distribution, curvature,
asymmetry, deadwood fraction and multi-view silhouette similarity. Different
seeds do not automatically imply visibly distinct trees. Review contact sheets
before expensive full-detail output.

Parallelize independent specimens using Lithium's existing work-pool and
Rayon conventions. Limit simultaneous voxel jobs by measured memory rather
than by hardware-thread count alone. Keep architecture, foliage, voxelization,
compression and upload timings separate. For an average serial bake time `t`
and effective concurrency `p`, `10,000 * t / p` is only an ideal throughput
estimate; memory pressure, I/O and scheduling lower achieved concurrency.

Record mean, median and p95/p99 generation time, peak process memory, retained
graph bytes, compressed leaf bytes, branch-node bytes, scratch peaks and output
size. Keep voxel counts distinct from allocated bytes. Include cache-hit and
cache-miss runs. A seed-only catalogue and a fully baked voxel library are
different deliverables and should have separate completion criteria.

## 8. Proposed Rust organization

Prefer an isolated module in `lithium-gen` initially. Graph construction should
not depend on renderer state or a live `World`. A separate crate can follow if
reuse outside Lithium warrants it. All names in this table are proposed.

| Proposed module | Responsibility |
|---|---|
| `arbor/model.rs` | Stable branch/bud IDs, parent links, local curves, bounds and recipe identity |
| `arbor/species.rs` | Validated physical profiles, correlated specimen parameters and habitat controls |
| `arbor/scaffold.rs` | Oak and coast-redwood main architecture |
| `arbor/growth.rs` | Bud-constrained crown development and its spatial index |
| `arbor/thickness.rs` | Supporting area, historical wood, DBH normalization, taper and collars |
| `arbor/foliage.rs` | Leaf and spray recipes, physical dimensions and attachment |
| `arbor/voxelize.rs` | Canonical material queries, conservative box classification and leaf batches |
| `arbor/catalogue.rs` | Deterministic variant manifests, metadata and work budgets |

Reuse existing `glam`, serde/TOML, pinned maths and ordered output conventions
where they meet the contract. Use compact vectors and stable indices for
graphs. A small spatial grid can be implemented directly before adding a
nearest-neighbour dependency. Avoid promising deterministic canonical output
from platform float functions or GPU shader evaluation without tests.

Expose a versioned logical recipe and a `TreeAsset`-style graph separately
from storage adapters. A sampling interface should distinguish exact cell
material queries from coarse preview samples. A classification interface can
return empty, uniform or mixed with an explicit work budget; an output sink
must support bounded publication. These are design shapes, not current APIs.

## 9. Implementation sequence and acceptance gates

| Slice | Deliverable | Required evidence |
|---|---|---|
| A: graph and specimen profiles | Metre-space graph, six fixture recipes, stable seeds, physical foliage units | Valid bounds, parent links, reproducible graph hashes, sensible taper and dimensions |
| B: visual structure | Oak/redwood scaffolds, foliage-hidden and foliage-visible previews; colonization comparison | Recognizable species and habits; attached foliage; no repeated crown template across seeds |
| C: exact small crops | Bounded 1 cm trunk, junction and leaf/spray samples | Dense-reference parity; negative coordinates; region seams; byte-identical output across job orders |
| D: sparse large assets | Conservative classifier and bounded compressed import | Uniform interior correctness, leaf/branch/scratch accounting, explicit budget failure, representative full-tree export |
| E: richer growth | Light/space competition, damage and redwood reiteration | Coherent topology changes; growth termination; stable identity; measured cost versus baseline |
| F: catalogue | 10,000 manifests/graphs, selection metrics and representative bakes | Reproducible batches, distribution audit, contact-sheet review and measured storage/time |
| G: engine integration | Region ownership, material binding, edit overlay and later rendering/foliage support | Exact regenerated geometry after unload/reload, preserved edits, bounded residency and no unknown-as-air behaviour |

Slices A–C can progress before the runtime centimetre conversion. Full-size
redwood display requires more than the current two-root-per-axis GPU preview.
Use an explicitly labelled external graph/coarse preview for the full tree
and native-centimetre crops for detail until the larger renderer exists. Do
not shrink the specimen or relabel coarse samples as 1 cm to fit the window.

Core correctness tests should cover graph connectivity, material precedence,
cross-region seams, float/quantization boundaries, deterministic threading,
serialization versioning and budget exhaustion. Visual tests should inspect
leafless branch structure and leafy canopy porosity separately. Performance
claims must identify source revision, fixture, settings, hardware and timing.
Generated renders and benchmark outputs remain outside tracked repository files.

## 10. Research checkpoint and next steps

The original research checkpoint was documentation only. The existing tree and centimetre code
were inspected; no runtime code, content dimensions or shaders were changed.
`scripts/check.sh` was attempted in the research environment and stopped at
its first Cargo invocation because Cargo is not installed. No Rust checks or
GPU validation are claimed for this research commit. Separate documentation
checks passed for 52 local links across the three changed documents, balanced
code fences, whitespace and dimensional arithmetic; `git diff --check` passed.

Its proposed next implementation work was Slice A followed by a minimal Slice B comparison:
introduce the stable graph and physically sized profiles, generate the six
fixtures, and compare oak/redwood leafless silhouettes. Then add one exact
1 cm junction and one foliage crop through a bounded adapter. Benchmark those
before committing to any full-catalogue voxel bake.

The [arbor generator](../arbor-generator.md) records the subsequent graph,
six-specimen and 10,000-variant implementation. The
[coverage checkpoint](../arbor-coverage.md) records the later versioned voxel
policy and measured support checks. Their execution evidence supersedes the
research environment's missing-toolchain limitation without turning the
remaining proposed growth models into implemented features.

## References

Primary papers, botanical/forestry institutions and original technical
documentation were consulted. Recommendations and fixture dimensions above
are proposed engineering choices unless explicitly attributed.

- **R01:** Prusinkiewicz and Lindenmayer (1990), [The Algorithmic Beauty of Plants](https://www.algorithmicbotany.org/papers/abop/abop.pdf), especially stochastic L-systems.
- **R02:** Weber and Penn (1995), [Creation and Rendering of Realistic Trees](https://courses.cs.duke.edu/cps124/fall02/resources/p119-weber.pdf).
- **R03:** Runions, Lane and Prusinkiewicz (2007), [Modeling Trees with a Space Colonization Algorithm](https://www.algorithmicbotany.org/papers/colonization.egwnp2007.html).
- **R04:** Pałubicki et al. (2009), [Self-organizing tree models for image synthesis](https://www.algorithmicbotany.org/papers/selforg.sig2009.html).
- **R05:** Perttunen et al. (1996), [LIGNUM: A Tree Model Based on Simple Structural Units](https://academic.oup.com/aob/article-abstract/77/1/87/2587396).
- **R06:** Stava et al. (2014), [Inverse Procedural Modelling of Trees](https://graphics.uni-konstanz.de/publikationen/Stava2014InverseProceduralModelling/index.html).
- **R07:** Pirk et al. (2012), [Plastic Trees](https://graphics.uni-konstanz.de/publikationen/Pirk2012PlasticTreesInteractive/index.html).
- **R08:** Forest Research, [Pedunculate oak](https://www.forestresearch.gov.uk/tools-and-resources/tree-species-database/131559-pedunculate-oak-pok-2/).
- **R09:** European Commission Joint Research Centre, [Pedunculate oak](https://forest.jrc.ec.europa.eu/en/european-atlas/qr-trees/pedunculate-oak/).
- **R10:** Future Trees Trust, [Best practice prescriptions for propagating and establishing pedunculate oak for timber production](https://www.futuretrees.org/wp-content/uploads/2024/11/ftt-monograph-oak.pdf).
- **R11:** University College Cork, [Quercus robur](https://www.ucc.ie/en/tree-explorers/trees/a-z/quercusrobur/).
- **R12:** Royal Botanic Gardens Victoria, [Sequoia sempervirens](https://hortflora.rbg.vic.gov.au/taxon/ad8bd51a-5340-11e7-b82b-005056b0018f).
- **R13:** Sillett et al. (2018), [Manipulating tree crown structure to promote old-growth characteristics in second-growth redwood forest canopies](https://www.sciencedirect.com/science/article/abs/pii/S0378112718301798).
- **R14:** Shinozaki et al. (1964), [A quantitative analysis of plant form: the pipe model theory, I](https://www.jstage.jst.go.jp/article/seitai/14/3/14_KJ00001775191/_article/-char/en).
- **R15:** OpenVDB, [Overview: tile, voxel and background values](https://www.openvdb.org/documentation/doxygen/overview.html).
- **R16:** INRIA, [GigaVoxels / GigaSpace](https://gigavoxels.inria.fr/WhatIsGigaVoxels.html).
- **R17:** Laine (2013), [A Topological Approach to Voxelization](https://research.nvidia.com/sites/default/files/pubs/2013-06_A-Topological-Approach/laine2013egsr_paper.pdf), especially effective dimension and degenerate intersections in sections 3.1–3.2.
