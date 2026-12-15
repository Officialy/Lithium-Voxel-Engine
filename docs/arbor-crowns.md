# Woodland oak crown correction

R03 · 15 December 2026 · [Generator guide](arbor-generator.md) · [Handoff](1cm-next-steps.md)

## Why the oval appeared

The former oak growth rule intersected descendant growth rays with the same
ellipsoid centred halfway between crown base and tree height. It limited
normalized radius to 0.985 and then multiplied the allowed length by 0.86–1.
Several thousand unrelated endpoints respected one smooth outline, visible
even with all leaves hidden.

English oak can have a broadly [oval or round crown](https://ask.ifas.ufl.edu/publication/ST558/pdf).
[Forest Research](https://www.forestresearch.gov.uk/tools-and-resources/tree-species-database/131559-pedunculate-oak-pok-2/)
describes how light demand and growing conditions influence its form.
The design goal is to allow the branching structure to determine that outline.
Balanced crowns and a central leader remain possible.

## Growth decisions

A separate random stream selects a horizontal direction $r$ with reduced growing
space. A unit direction $d$ receives opportunity

$$o(d)=1-a\max(0,d\cdot r)^2.$$

The restriction $a$ ranges from 0.22 to 0.52 in woodland, 0.08 to 0.26 in
young trees and 0.08 to 0.34 in open-grown and old-growth oak. These are
artistic controls. A small offset away from the restricted direction increases
with height. The principal limbs vary in reach, attachment height, angle and
vigour. Descendants inherit part of that vigour, affecting length, count and
radius. They still fork around the parent's local tangent and retain exact
parent attachments. The separate foliage stream leaves wood reproducible.

A proposed descendant shoot must fit as a whole. Its four cubic Bézier controls
must be inside an offset cylinder of radius 0.61 times the requested width.
For crown height H, the vertical limits are the greater of 0.25 m and base
minus 0.10 H, and target height plus 0.035 H. Convexity keeps the admitted
centreline within the guard. A failed proposal is omitted. No intersection
shortens the branch to the limit. The guard applies to descendant centrelines
and excludes the primary scaffold, woody radii and foliage envelopes.

This approximates uneven space with a seeded direction. Real neighbours,
light interception, branch collisions, shedding and resource distribution
remain open work. See the [growth model comparison](research/procedural-trees.md).

## Reproduce the comparison

From R02 commit `2267610cc33ac6085a0ef37e9a50ffe95f786305` in another checkout,
export its six specimens into a fresh directory. Here it is called ../baseline.
Run these commands from R03. Use Python 3.11+, Pillow and NumPy.

```sh
cargo run --release --locked -p lithium-gen --example arbor_export -- --out target/r03
python3 scripts/arbor_crown_preview.py ../baseline target/r03 --out target/plates
```

The review pack includes woodland_seeds/recipes.toml. To reproduce its six
variants from the default recipe, duplicate the woodland entry with distinct
names and seeds 103, 104, 105, 731, 1609 and 20261215, keeping all physical
fields equal. Keep seed 103 first for the paired viewer.

```sh
cargo run --release --locked -p lithium-gen --example arbor_export -- \
  --catalogue woodland_seeds/recipes.toml --out target/seeds --crop-edge 16
python3 scripts/arbor_crown_preview.py ../baseline target/r03 --out target/plates --variants target/seeds
python3 scripts/arbor_viewer.py ../baseline target/seeds target/woodland.html
```

The offline HTML viewer quantizes endpoints to signed 16-bit millimetres.
It approximates each segment by a stroke of mean diameter, and each leaf by
an axial stroke. Depth bins and minimum screen widths aid inspection. The
viewer is limited to these woodland fixtures. The PNG detail sheet instead
draws the native 1 cm cell samples.

## Results and limits

With the same seed 103, physical targets and camera, the leafy and bare
comparisons show a wider left group, a separate upper continuation and a
gap above the right limb. Across all live order-two and higher branch ends,
0 of 2,519 in R02 and 293 of 1,906 in R03 exceed the old unit ellipsoid.
The median normalized distance changed from 0.774 to 0.770. This comparison
describes how the boundary changed. It cannot measure botanical realism.

The regression specifically examines terminal tips beyond 1.02 and inside
0.75 on the leafless fixture. It fails on R02 with 0 of 2,108 outside.
A second regression exercises very narrow and wide crowns. The comparison
uses three side views and a plan view as well as the six-seed sheet. Seeds
103 and 104 still have a conspicuous high shoot. Many large limbs still rise
at similar angles. Reference calibration of these patterns remains useful.

The R03 expanded support run sampled 4,096 leaves or sprays per specimen
with their own supporting segments. All 1,330,709 foliage cells in the
24,576 isolated samples had a 26-neighbour path to wood. No sample was
empty or boundary-unresolved. This test covers local support only.
The three redwood fixtures have identical exported branches, foliage and
bounds to R02, and all six redwood detail files match byte for byte.

Graph version 2 changes the meaning of an oak seed. The reader rejects old
catalogues. Keep R02 to reproduce old geometry, or explicitly set version 2
to regenerate. Both geometry hashes include the version even for redwoods.
The voxelizer remains at version 2. The live terrain pipeline remains separate.
