# R07 · Reproducible woodland at centimetre scale

The offline Rust examples separate placement, growth and voxel residency.
An atlas row costs one recipe. Growing a tree reconstructs the competitive
neighbourhood from signed world coordinates. Baking it creates a private
LTARB04 diagnostic snapshot. All three use the same catalogue and master
seed. This work leaves the live terrain generator, game saves and shader
unchanged. The mixed oak and redwood forest is a stress fixture with
artist-chosen dimensions and densities, without ecological calibration.

## Reproduce a site

Run from the repository root with fresh output paths. The projection and
comparison scripts use Python with NumPy and Pillow.

```sh
cargo build --locked --release -p lithium-gen --example arbor_woodland --example arbor_atlas --example arbor_bake
target/release/examples/arbor_atlas target/layout.csv 20261215
target/release/examples/arbor_atlas target/grown.csv 20261215 --grow
target/release/examples/arbor_woodland target/grove7 20261215
target/release/examples/arbor_bake 078 target/oak.ltarb --woodland 20261215
target/release/examples/arbor_bake -798,-2804 target/again.ltarb --woodland 20261215
cmp target/oak.ltarb target/again.ltarb
python3 scripts/arbor_bake_preview.py target/oak.ltarb target/oak.png
```

Use the **master** seed after `--woodland`. The per-site seed is an output.
Pass an exact `x_cm,z_cm` pair from the atlas to address any planting,
including sites outside the centre plot. ID 078 is the zero-based CSV ID
in the 128 m plot for this seed. IDs can move when the generator, seed or
catalogue changes. `--catalogue` supplies a different template pack.
`--cuts` checks the pre-edit graph hash as in [R06](arbor-r06.md).
`--plot` and `--woodland` select mutually exclusive placement sources.

## Placement and competition

`Woodland::new(&catalogue, seed)` copies the first template of each required
species and habit. Pedunculate oak uses young, woodland and open-grown.
Coast redwood uses young, woodland and old-growth. The generator jitters
height, trunk diameter, crown base and crown width. Crown width is limited
to 24 m for the neighbour search.

1. `sites(min, max)` accepts half-open XZ ranges with sides of 1 to 12,800 cm.
   Hash a signed 4 m cell for a jittered candidate and a priority. Integer
   smooth noise drives soil, trail, planting density and species patches.
   Exclude bases within 175 cm in X of the trail at that Z.
2. Compare eligible raw candidates in a 5 × 5 cell window. A lower
   (priority, cell X, cell Z) tuple wins inside the mean of the two
   spacing values. These range from 390 to 630 cm. This local rule avoids
   dependence on which neighbouring tiles have already loaded.
3. `neighbours(site)` returns the subject first and up to 255 possible
   competitors. Query beyond the tile by the sum of the subject radius and
   maximum neighbour radius with rounding margin. Filter again by the pair
   of target radii. Overflow fails explicitly.
4. `grow(site, limits)` applies [directional competition](systems/generation-math.md)
   before foliage emission. A tree at a tile edge still sees competitors
   from the adjacent tile. The influence model uses target crowns, so it
   needs no previously generated graph and does no recursive growth.

### Atlas and plot

The atlas covers [−512, 512) m on both axes. It checks all bases and full
recipes from 64 tiles of 128 m against 256 tiles of 64 m traversed in
reverse. Duplicate positions or seeds fail the run. The optional
`--grow` path keeps up to six workers, drops each graph after measurement,
checks distinct asset digests and writes results in site order. The hash
covers the graph and foliage, including IDs. A distinct digest alone
cannot establish perceptually different silhouettes.

Seed 20261215 produced **16,386 distinct graph hashes**. The 10,361 oaks
and 6,025 redwoods together had 56,347,062 branches and 726,180,859
foliage records. The tallest reached 87.28 m. All 260 central plot entries
matched the full atlas, including graph hash and dimensions. The release
run with growth and CSV output took 51.14 s on this shared CPU host.
This timing excludes voxelisation.

The 128 m plot covers [−64, 64) m. It also checks 16 uneven tiles with
reversed iteration. For seed 20261215 it contains 179 oaks and 81 redwoods,
869,285 branches and 11,071,849 foliage records. There were 57 directed
competitor pairs crossing the plot edge. The largest single graph used
22,813,696 bytes of geometry vector capacity. The tallest tip reached
72.75 m above the base. An oak foliage record describes a leaf and a
redwood record describes a spray.

| Output | Interpretation |
|---|---|
| Atlas CSV | X, Y, Z in signed cm, recipe, target dimensions, trail X. Growth adds measured dimensions, counts, nearby competitors and hexadecimal hash. Read 64-bit seeds as strings in spreadsheets. |
| sites.csv | Zero-based ID, recipe metadata, position, measured height, X and Z spans, diameter at breast height, counts, competitors and hash |
| ground.bin | 512 × 512 little-endian signed 16-bit soil heights in cm, X fastest, then increasing Z. Sample from −6,388 cm in steps of 25 cm on both axes. |
| trail.csv | Trail centre X at each ground row Z in cm |
| branches.bin and foliage.bin | Eight little-endian signed 16-bit words per record. Tree ID, two absolute world XYZ endpoints in cm and average width in mm. |

Preview axes retain up to 4,096 of the thickest wood segments per tree
with mean diameter at least 2 cm, and up to 8,192 foliage axes. Use the
baker for complete voxel data. The six plot examples are oaks 078, 085,
106 and redwoods 067, 121, 068. Each graph hash matched its CSV row.

## Offline streaming and capture

```sh
cargo build --locked --release -p lithium-render --example arbor_gpu
target/release/examples/arbor_gpu woodland-walk
target/release/examples/arbor_gpu woodland-plot target/section 432 steps --software
target/release/examples/arbor_gpu stand target/full 540 trail --software > target/full.log
target/release/examples/arbor_gpu stand-canopy target/canopy 540 trail --software > target/canopy.log
python3 scripts/arbor_stand_compare.py target --profile canopy
```

The route exercises CPU generation. The three capture modes require an
explicit Vulkan choice. Measurements here used Mesa llvmpipe 25.0.7 with
64-bit shader integers. Use a named discrete adapter only with exclusive
access. These are correctness experiments. Hardware throughput is unmeasured.

### Ground route

Each of 26 successive region rows samples one 5.12 m cube touching the
trail at the row midpoint, at region Y = 0. The route can leave gaps
between neighbouring cubes. A cold prepass grows each plot graph once
to index its lower bounds, then discards it. Only relevant recipes are
stored. A miss rebuilds local graphs and indexes. Each decision requests
a current sector and at most one lookahead. Up to two scoped jobs join
before ordered publication into four least-recently-used entries. Reversal
invalidates the batch using a generation counter. The check evicts a page
and compares the reloaded export, including two voxel edits, with its
saved export.

The measured 36 decisions included 39 hits and 32 misses counting
lookahead. All 65,548 sample checks passed. Peak charged resident plus
staged leaf bytes were 4,508,640 against 12 MiB per slot. The largest
accepted batch used 153,364,704 bytes of graph and index vector capacity.
The 384 MiB per-job vector check applies after construction. These numbers
exclude scratch, the saved comparison export, allocator costs and other
process memory. Jobs presently block at the join. One shared-host run
averaged 359 ms per decision and reached 1,492 ms at the nearest-rank
99th percentile. It provides no interactive frame-rate evidence.

### Native 1 cm crop

The three 768 × 432 frames look down the same trail 4 m apart, with
eye height 1.64 m above soil. The window has 125 roots. Its half-open
bounds in centimetres are X [−1536, 1024), Y [0, 2560), Z [−2560, 0).
This clips tall crowns and distant terrain. A bounds query retained
20 candidate trees. The composition matched 65,536 direct samples.
The packed upload used 73,362,168 bytes. Charged leaf bytes were
108,500,032 and graph plus index capacity was 322,299,264 bytes.

The three frames checked 1,664,961 primary and shadow segments. For
each reported probe count, the CPU must reproduce the result at that
budget and exhaust at one less. The GPU must also exhaust at one less
with all budget-result fields correct. Short replays are excluded from
the count. This extends the [foundation scene checks](1cm-b03.md) to
the botanical example.

### Canopy reduction

The separate fixed 14-tree R06 trail makes the static comparison repeatable.
It has 518,400 pixels. The new profile uses the 6, 12 and 18 m boundaries
for 1, 2, 4 and 8 cm blocks. It keeps bark on supported exterior wood,
relaxes the 8 cm wood threshold and prioritises soil cover on ties.
A signed world-space hash keeps roughly a quarter of isolated 2 cm oak
tips and varies the 4 cm threshold from seven to ten cells. Redwood sprays
retain a one-eighth support threshold.

| Capture | Packed bytes | Checked segments | Mean absolute channel error | Pixels above 32 in any channel |
|---|---:|---:|---:|---:|
| Full reference | 63,586,788 | 975,765 | 0 | 0 |
| Canopy | 18,871,604 | 983,468 | 9.58 / 255 | 66,674 (12.86%) |

The full reference PNG matched R06 byte for byte. Canopy saved 70.32%
of the packed upload, with a small improvement from the previous aggressive
profile's 9.85 mean error and 13.14% above threshold. The R06 near profile
still gives lower error for close cameras. Temporal stability across moving
distance bands and real graphics hardware both remain to be tested.
