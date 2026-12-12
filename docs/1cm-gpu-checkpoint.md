# Centimetre GPU checkpoint — 11 December 2026

Implementation commit:
[`e1e10da3eebe1adc78619c05b60da7d7fc45a008`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e1e10da3eebe1adc78619c05b60da7d7fc45a008).
Source tree: `f6123d09ad53ef3458830a3d0faf58bebc0bcf63`.

This continues the [CPU checkpoint](1cm-review-checkpoint.md) from branch
head `a7e7a507eb422735e5f54fb40cd1d82ffc712a40`. The implemented result is
a bounded snapshot exporter, an independent GPU format, exact restricted
compute queries and a visible centimetre fixture. The active application's
legacy renderer remains at 16 cells per metre.

Subsequent work adds [explicit perspective/Q12 rays](1cm-perspective.md).
The results below remain pinned to this earlier implementation commit.

## What the slice establishes

The CPU tree exports immutable, budgeted region windows with pinned
registry/revision/anchor metadata. Roots, default-material exception
branches and canonical leaf bytes survive deterministic packing. The
compute path distinguishes missing data, known air, exhausted work,
malformed storage and malformed rays.

The exact GPU input subset has quarter-centimetre starting fractions,
integer-centimetre displacements and contained segments in at most two
512 cm roots per axis. Integer-rational crossing comparisons establish
cell ownership, all-axis ties and half-open endpoints. Unsupported general
binary64 rays are rejected. The [implementation contract](1cm-gpu-snapshot.md)
contains the ABI, bounds proof, budgets, API and reproduction commands.

The original plan is retained as a
[historical source audit](1cm-gpu-next-slice.md). Architecture, code-map,
traversal high-level/mathematical documentation and extension guidance now
describe the implemented consumer.

## Final local validation

All results below are from the published implementation tree. Rust and
Cargo were 1.100.1 on Linux x86-64. Builds used six Cargo jobs with debug
symbols and incremental data omitted; the repository's optimization and
assertion settings and test selection were retained. These are validation
builds, not performance measurements.

| Gate | Result |
|---|---|
| `scripts/check.sh` | Passed: formatting, workspace/all-target Clippy with warnings denied, workspace tests and separate default-pack load |
| Workspace test step | **1,676 passed, 0 failed, 81 ignored**, across 83 result summaries |
| Separate default-pack check | **1 passed**; repeats a workspace test rather than adding a unique case |
| Standalone foundation and standalone-script formatting | **61 passed**, formatting clean |
| Always-on new host tests, included in the workspace total | **5 passed**: packing, exact-input rejection, generated WGSL validation and reflected I/O layout |
| Explicit software-Vulkan suites | **3 passed, 0 failed**; the three new tests ignored by the ordinary workspace step were executed here |
| Metal generation and existing source-pattern checks | **53 modules/variants passed** |
| Fresh final-source preview | Generated successfully; identical SHA-256 to the delivered image |

No compiler warnings remained. The software adapter was explicitly
Vulkan **DeviceType::Cpu**, llvmpipe with Mesa `25.0.7-2+deb13u1` and
LLVM `19.1.7`. Both Vulkan driver variables selected only the isolated
lavapipe manifest. The device was requested only after checking its CPU
type. A hardware graphics adapter was not used.

### Strict query coverage

| Suite | Material queries | Ray queries |
|---|---:|---:|
| Translated scenes, branch defaults, work limits, unknown roots and retained uploads | 1,580 | 6,233 |
| Seven patterns covering all six codecs | 3,584 | 448 |
| Total | **5,164** | **6,681** |

Scene rays produced 1,419 hits, 4,792 misses, five pending results and
17 exhausted-work results. The codec rays added 448 hits. All outcomes
matched the CPU reference. Cell, material, status and entry faces are
compared exactly. The reported hit parameter is checked by integer
cross-multiplication against the entry planes; a tolerance is used only
when reconstructing the approximate metre distance.

Fixtures include negative and far-world anchors, exact/near ties,
exclusive endpoints, region corners with unknown tangent neighbors,
nonzero branch defaults, explicit air carves, mask indices 0/31/32/63,
work allowances 0–4 and retention of upload A after editing and uploading
B. Codec coverage includes a directly encoded valid Uniform leaf, since
ordinary tree export collapses uniform leaves to inline references, and
binary palettes containing two non-air materials.

Malformed-data tests check 37 corrupted snapshots through both entries
(74 `InvalidSnapshot` outcomes), 11 malformed rays through both entries
(22 `InvalidRay` outcomes), and the distinct lookup/trace treatment of a
zero displacement. Validation is structural and covers addressed paths;
it does not prove canonical minimal encoding or globally scan unreachable
references. See the contract for the exact boundary.

### Visible result

`cm_snapshot_preview` rendered a 480 × 360 orthographic fixture through
the actual compute tracer. It contains a 160 cm frame, a 200 cm square
base and 1/2/4 cm wide spindles. CPU checks establish the spindle volumes
and adjacent air before the adapter is requested.

The final source produced 172,800 pixel queries with no pending, budget or
invalid results. The snapshot contains eight roots, 120 branches, 1,668
child references and 756 copied leaf occurrences in **69,552 packed bytes**.
Maximum consumed work was **247 of 8,192 probes**. Yellow/red/green spindle
materials appeared in 360/482/602 pixels respectively.

PNG SHA-256:
`9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7`.
The PNG is delivered separately; generated images/build outputs are not
committed. The example source and reproduction command are in the
[implementation document](1cm-gpu-snapshot.md#visible-compute-query-example).

## Hosted gate

[Run 48813172779](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48813172779)
**completed successfully in both jobs** on the implementation commit
linked above:

- `standalone` (job `150081707184`): the 61-test foundation suite and both
  existing synthetic leaf/store microbenchmarks passed.
- `integrated` (job `150081706601`): the full repository gate, explicit
  software-Vulkan tests and all Metal translation checks passed.

Published hosted logs independently report the same **1,676 / 0 / 81**
workspace pass/fail/ignore totals, the separate default-pack pass, all three
software suites and all **53** Metal checks. Query and rejection counts
match the local figures above. Hosted shader execution used CPU llvmpipe
with Mesa `26.2.4-1ubuntu1~26.04.1` and LLVM `22.1.2`, providing a second
software-driver/compiler stack alongside the local Mesa 25 / LLVM 19 run.

The run's head SHA is exactly
`e1e10da3eebe1adc78619c05b60da7d7fc45a008`. Subsequent checkpoint/audit
documentation commits do not change the validated implementation. The
workflow's path filters do not rerun code checks for those
evidence-only commits. Hosted checkout emitted its existing Node 20
deprecation annotation; no implementation check failed.

## Remaining work

The restricted compute path now has execution evidence and a visible
fixture. General perspective-camera inputs still need a declared numerical
and ambiguity policy. Interactive renderer integration needs reusable
asynchronous query/upload buffers and measured costs on the target
Windows/RTX machine. No target frame-rate, VRAM or Apple runtime result is
claimed from CPU software Vulkan or MSL generation.

A [read-only camera integration audit](1cm-camera-next-slice.md) identifies
the existing camera/primary-pass APIs and proposes a bounded perspective
reference capture. It is planning for the next slice, not additional
implemented camera behavior.

Persistence/journal/eviction, procedural base and edit overlays, material
collision/opacity policy and transformed objects remain separate stages.
The broader runtime migration gates are still open. No external
VoxelFluids checkout, existing save format or default content pack was
changed by this slice.
