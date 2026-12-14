# Texel Atlas research for the centimetre renderer

These are experiments suggested by [Texel Atlas](https://texelatlas.wrong.systems/).
The original two-scene replay used Lithium
[`b7f0eeb`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/b7f0eeb6403893b63676595fc677d307a1022ed9).
No external shader, asset or dependency was imported. The [Atlas index](https://texelatlas.wrong.systems/llms.txt)
credits its own text and data under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
The linked authors describe the original techniques. All memory figures
below are logical byte counts. The replay counts lookup opportunities.
The [B05 comparison](1cm-b05-bench.md#compare-last-leaf-reuse) measures
the cost of exploiting them separately.

## First experiment · reuse the previous leaf within a ray

[Texel on NanoVDB](https://texelatlas.wrong.systems/t/nanovdb/) points to
Ken Museth's [NanoVDB work](https://doi.org/10.1145/3450623.3464653).
The [ReadAccessor example](https://developer.nvidia.com/blog/accelerating-openvdb-on-gpus-with-nanovdb/)
retains part of the previous tree descent along a ray. Lithium already
has a linear, immutable upload. Its default [Q12 traversal](../crates/lithium-render/shaders/cm_trace_q12.wgsl)
begins [each lookup](../crates/lithium-render/shaders/cm_snapshot.wgsl)
at the root. Uniform air already skips to the block exit.
Inside a mixed leaf, air advances only one cell interval.

An independent integer replay of [B05](1cm-b05.md) gave these results.
Each row covers 5,120 rays, excluding the separate seam suite.

| Scene | Mixed-leaf visits | Same leaf as previous visit | Rays with reuse | Checksum of the 12-word results |
|---|---:|---:|---:|---|
| Checkerboard | 39,608 | 27,576 (69.62%) | 2,488 | `ed74fd3a1f2e0140` |
| Seeded Raw8 | 4,884 | 20 (0.41%) | 20 | `bca1ae4e6f0754f6` |
| Sparse band | 82,309 | 69,698 (84.68%) | 1,568 | `951b9148387fb51c` |

To reproduce the count, iterate [the packets](../crates/lithium-render/examples/cm_b05/rays.rs)
in layer order and evaluate [the material function](../crates/lithium-render/examples/cm_b05/fixture.rs)
at each visited cell. Skip the uniform air root in a single step and
exclude it from the counts. In the additional sparse workload, count
only the first 64 cm of the generated root as mixed. Skip 32 cm uniform
blocks from 64 to 128 cm and 128 cm blocks beyond that.
Start each ray with no previous key. Before the first-hit test, count
one visit and compare the three window-local cell components shifted
right by three with the previous key. Count equality once, then retain
the new key. Stop at the first occupied cell or before the excluded
endpoint. Use exact cross products, all tied axes and negative-side
plane ownership. Charge one probe for the air root, two for 128 cm
blocks, three for 32 cm blocks and four per mixed lookup. Fold the
records as in [`Capture::check`](../crates/lithium-render/examples/cm_b05/main.rs).

**Interpretation.** Checkerboard misses account for 25,600 of the
27,576 repeats. Edge ties can preserve air parity over a long diagonal.
Most seeded rays stop immediately. The sparse band adds a case with
long mixed-leaf runs. These counts do not predict elapsed time.

- The optional [last-leaf traversal](1cm-perspective.md#optional-last-leaf-reuse)
  retains one validated reference. It reconstructs the aligned origin
  from the current cell and keeps the existing codec checks. No state
  survives leaving that leaf or finishing the ray.
- Preserve the logical probe cost and exact exhaustion behavior even
  when a memory read is avoided. Require identical hit bytes, corrupt
  snapshot handling, one-probe-short failures and all 1,152 seam hits
  on capable devices. Test both Q12 comparison variants.
- Measure release GPU time and register pressure where available.
  Additional live variables and branches could cost more than the
  saved loads. Follow the [R4 protocol](project-bible/validation/15-benchmark.md)
  and keep the counting pass outside timed runs.

### How often could an entire group skip the root?

[Aila and Laine](https://research.nvidia.com/publication/2009-08_understanding-efficiency-ray-traversal-gpus)
discuss how work distribution affects GPU traversal. As a simple model,
divide each layer into consecutive groups of 32 packets. At each interval
index, drop finished rays, include uniform steps as root descents and
classify each nonempty group once. A ray with no previous leaf descends.

| Scene | All active rays reuse | Mixed choices | All descend |
|---|---:|---:|---:|
| Checkerboard | 5,856 | 1,152 | 1,408 |
| Seeded Raw8 | 18 | 0 | 192 |
| Sparse band | 2,540 | 1,682 | 561 |

Only 53.1% of the sparse group's steps allow every active ray to skip
the root. This model uses packet order and logical intervals. It cannot
show how the compiler schedules branches or how many lanes execute an
instruction. During exclusive RTX access, use separate
[shader profiler](https://docs.nvidia.com/nsight-graphics/UserGuide/shader-profiler.html)
captures to compare active threads per warp, registers per thread and
spills where available. Keep profiling outside the timed suite.

## Second experiment · defer viewer palette lookup

[Texel on visibility buffers](https://texelatlas.wrong.systems/t/visibility-buffer/)
and [Burns and Hunt](https://jcgt.org/published/0002/02/04/paper.pdf)
describe retaining compact identities and looking up attributes later.
A viewer-only variant could preserve the exact [material contract](1cm-materials.md)
as a reference and use a separate packed presentation path.

The [material shader](../crates/lithium-render/shaders/cm_material.wgsl)
uses bits 0 through 16 for status, signed faces, initial hits, ties and
malformed data. After the same registry, hit and surface validation, put
the 8-bit material ID of a valid hit in bits 17 through 24 of an R32Uint
texel. Clear it otherwise. In [presentation](../crates/lithium-render/shaders/cm_present.wgsl)
mask out all ID bits before calling `face_gain`, which switches on all
upper flag bits. Fetch the same checked 256-entry palette only for a
valid hit. Use the packed texture dimensions for nearest sampling.

Dropping one RGBA8 texture saves four bytes per **internal** sample.
At the [viewer's](1cm-viewer.md#limits-and-recovery) initial 320 × 240
that is 300 KiB. The 480 × 360 cap limits savings to 675 KiB, even on a
larger desktop. Keeping both paths allocated would erase the saving.
A palette swap could update the table alone, at the price of lookup
work per presented pixel. Compare static, moving and palette-changing
views including upscale. Require unchanged diagnostics, invalid registry
rejection, error patterns, initial and tied hits, alpha and color transfer
on UNORM and sRGB surfaces. Keep the public raw capture outputs intact.

## Later experiments · lighting and coverage

- [Six-direction sky visibility](https://texelatlas.wrong.systems/t/directional-voxel-sky-ao-volumes/)
  could darken sheltered spaces using a coarse ambient term. The
  [Athenaion bake](https://github.com/Leonxlnx/athenaion/blob/9b8bd23b39c458a50fb1201037360047781c45b5/src/arch/ao.js#L71-L153)
  stores six directions in two RGBA8 volumes. A 512 cm region costs
  256 KiB at 16 cm spacing or 1 GiB at 1 cm before staging or mipmaps.
  Sample in a pass with surface positions. Bound invalidation after
  edits across region edges, use neutral light for missing data and
  test leaks through thin roofs before considering dynamic use.
- [Binary morphology](https://texelatlas.wrong.systems/t/bit-packed-3d-morphological-voxels/)
  and [Dantas and Leal](https://doi.org/10.1109/HPCS48598.2019.9188210)
  suggest testing exposed-face masks for directional coverage. A temporary
  8³ occupancy mask takes 64 bytes. Compare occupied cells with empty
  neighbors in each direction, handling X row boundaries every eight
  bits and carrying neighbor data across leaves. Unknown neighbors stay
  unresolved. A Tree64 branch bit denotes an exception to the default
  material, so it cannot serve as occupancy.

## What still exceeds the default binding

Full B05 Raw8 has 512³ distinct cell positions at one byte each. That
alone fills 128 MiB. The packed snapshot needs another 4,277,592 bytes.
An occupancy mask would add 16 MiB if retained alongside the IDs.
Sharing identical payloads could help the repeated checkerboard, but
all 262,144 seeded Raw8 leaves are unique. Neither viewer packing nor
lookup caching reduces these snapshot bytes. For larger scenes, evaluate
[page residency and request feedback](https://texelatlas.wrong.systems/t/virtual-texturing/)
separately. Preserve exact `Pending` results for absent data and test
cross-page rays against a fully resident reference.
