# Centimetre perspective checkpoint — 11 December 2026

Implementation commit:
[`4fbd2b1d66dbf2ea830b0c98b5ce2533d4293b66`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/4fbd2b1d66dbf2ea830b0c98b5ce2533d4293b66).
Source tree: `cc27277c2523a03db1cd52341583d41567424a20`.

This continues the [bounded snapshot checkpoint](1cm-gpu-checkpoint.md).
The new result is an explicitly quantized perspective producer and exact
Q12 compute traversal of the same ray packets used by the CPU reference.
The active application's legacy renderer remains at 16 cells per metre.

## What this slice establishes

`cm_camera::PerspectiveQ12` takes a canonical split centimetre origin,
existing camera orientation/FOV, image dimensions and a finite range. It
rounds once to 1/4096 cm ticks, nearest ties to even, with explicit carry,
zero-length and containment handling. Each sample retains signed rounding
differences and the identical CPU `ExactRay` reconstructed from its packet.

The separate `CmRayQ12` adapter rejects off-lattice values without
rounding. The shader compares crossing products up to 2^44 using two u32
words, without optional native 64-bit features. Exact negative-plane
ownership, simultaneous faces, uniform-air skipping, half-open endpoints
and status distinctions are preserved. Snapshot format V1 and the earlier
quarter/integer input contract are unchanged.

The [numerical contract](1cm-perspective.md) describes the source direction,
rounding bounds, ABI, arithmetic proof and reproduction commands. Parity
applies to emitted ticks; it does not promise the same grazing hits as an
unrounded camera ray, independently generated shader camera rays, or
identical floating camera regeneration on every platform.

## Final local validation

Rust and Cargo were 1.100.1 on Linux x86-64. Builds used six Cargo jobs,
with debug symbols and incremental data omitted while retaining the
repository's optimization/assertion settings. These are correctness
validation builds, not hardware-performance measurements.

| Gate | Observed result |
|---|---|
| `scripts/check.sh` | Passed: formatting, workspace/all-target Clippy with warnings denied, workspace tests and default-pack loading |
| Workspace test step | **1,693 passed, 0 failed, 84 ignored**, across 83 result summaries |
| Separate default-pack check | **1 passed**; repeats a workspace case |
| New always-on coverage, included above | **12 camera tests and 5 Q12 host/ABI tests** |
| Standalone foundation and standalone script formatting | **61 passed**, formatting clean |
| Explicit software-Vulkan execution | **6 suites passed, 0 failed**, in 5.27 seconds |
| Metal translation and existing generated-source checks | **54 modules/variants passed** |
| Perspective image | **153,600 pixel queries, zero CPU/GPU mismatches** |
| Orthographic regression | Identical PNG SHA-256 to the previous checkpoint |

The complete local gate had no compiler warnings. The six centimetre
tests ignored by the ordinary workspace command were executed separately.
The remaining ignored legacy hardware/performance tests are not claimed
as executed. Metal generation checks do not establish Apple compiler or
runtime behavior.

Each software execution selected Vulkan only and checked
`DeviceType::Cpu` before requesting a device. The adapter was llvmpipe,
LLVM 19.1.7, Mesa `25.0.7-2+deb13u1`, with both driver variables selecting
the isolated lavapipe manifest. No hardware GPU was selected.

### Strict ray and decoder coverage

| Reported suite | Rays | Hits | Misses | Pending | Budget |
|---|---:|---:|---:|---:|---:|
| Existing quarter/integer scenes | 6,233 | 1,419 | 4,792 | 5 | 17 |
| Existing codec fixtures | 448 | 448 | 0 | 0 | 0 |
| Q12 adversarial and translated scenes | 3,266 | 869 | 2,397 | 0 | 0 |
| Q12 codec fixtures | 896 | 896 | 0 | 0 | 0 |
| Q12 status and budget cases | 30 | 6 | 7 | 5 | 12 |
| **Total** | **10,873** | **3,638** | **7,196** | **10** | **29** |

The Q12 subtotal is **4,192** rays. Existing material lookup coverage adds
**5,164 queries**. These are reported CPU-oracle comparisons, counted once;
128 old-format results used as overlap baselines are not added a second
time. Image queries below are a separate coverage category.

The 3,266-ray Q12 suite includes 66 explicitly expected boundary cases,
1,024 seeded rays repeated at three integer anchors, and 128 comparisons
with the original quarter/integer tracer. Witnesses distinguish products
that differ by exactly one across the 2^32 carry boundary and near 2^44,
in both signs and axis orderings. Other cases include three-axis reducible
ties, one-tick motion, excluded endpoints and maximum displacement.
The translated GPU result buffers match byte for byte at negative and
distant anchors. Camera tests separately exercise negative-cell carry,
rounding ties, invalid configuration and translation invariance.

CPU test rays are built independently from integer ticks. Cell, material,
status and every entry face are compared exactly. Hit parameters are
checked with native u64 cross-products against entry planes. A tolerance
is used only for the CPU API's approximate Euclidean metre distance.
Seven bidirectional leaf fixtures cover all six codecs, including a
directly encoded Uniform leaf that normal tree export would collapse.

Malformed-input validation retains the existing 37 corrupted snapshots
and 11 malformed rays through both old entry points, plus zero-displacement
lookup/trace distinctions. Q12 adds 15 malformed packets and 15 corrupted
snapshots. The first Q12 malformed-data run exposed a test-fixture mistake:
a purported cycle followed an implicit default before reaching an invalid
depth. The corrected fixture addresses an out-of-table branch reference.
No decoder behavior was changed to satisfy that test. Validation remains
structural on addressed paths; it does not globally scan unused graph
records or prove minimal codec canonicality.

## Two-view perspective capture

`cm_perspective_preview` renders two 320 × 240 views into one 640 × 240
PNG. Both use a 60-degree horizontal FOV, a nominal 550 cm range and
non-grid origin fractions. The immutable geometry is the same 160 cm frame
and 200 × 200 × 8 cm base as before. Yellow, red and green spindles are
exactly 1, 2 and 4 cm wide, 136 cm tall and 4 cm deep. Shared CPU fixture
checks verify their volumes and the one-centimetre bar's neighboring air.

| Item | Left view | Right view |
|---|---:|---:|
| Shader pixels checked against identical CPU rays | 76,800 | 76,800 |
| Miss pixels | 49,487 | 46,196 |
| Frame pixels | 17,136 | 19,542 |
| Yellow 1 cm pixels | 624 | 618 |
| Red 2 cm pixels | 660 | 804 |
| Green 4 cm pixels | 719 | 1,228 |
| Base pixels | 8,174 | 8,412 |
| Maximum probes / allowance | 271 / 8,192 | 347 / 8,192 |
| CPU/GPU cell/material/face/status/rational-time mismatches | 0 | 0 |

The upload has revision 16, eight roots, 120 branches, 1,668 child
references, 756 copied leaf occurrences and **69,552 packed bytes**.
Output colors come from actual compute hits. CPU comparison includes every
miss as well as every hit. Unknown, budget or invalid pixels prevent the
example from writing a successful fixture image.

Maximum measured displacement rounding was `0.0001220703125` cm per axis,
exactly half a Q12 tick. The largest origin-component change was
`0.00007836725` cm. These are input rounding measurements, not a bound on
whether a grazing ray changes its hit. The two views were visually inspected.

Delivered PNG: `Lithium_1cm_Perspective_GPU_Preview.png`, **23,791 bytes**.
SHA-256: `4c1199a686c01e7dfb86aed2a6515b2cb0df2c220612650e1e01cbdeff63cfa8`.
Generated images are delivered artifacts rather than committed build output.

The original orthographic example retains all 172,800 pixel outcomes and
PNG SHA-256 `9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7`.
Its camera and output bodies were preserved while fixture/device/shading
helpers were extracted for both examples.

## Hosted validation

[Run 48858770951](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48858770951)
**passed both jobs on the exact implementation commit above**. The
standalone job independently passed 61 tests and both existing synthetic
leaf microbenchmarks. The integrated job confirmed formatting, Clippy,
**1,693 passed / 0 failed / 84 ignored** across the same 83 workspace
summaries, and the separate default-pack repeat. No compiler warnings
were reported.

All six software-Vulkan suites passed on the hosted runner in 10.25
seconds, with the same strict query counters and malformed-input results
reported above. The adapter was CPU llvmpipe, **LLVM 22.1.2 and Mesa
`26.2.4-1ubuntu1~26.04.1`**, using Rust/Cargo 1.100.1. This provides a
second software-driver/compiler stack, not a hardware-GPU measurement.

The hosted two-view capture checked every one of its 153,600 pixels with
zero mismatches and produced the same per-view material histograms and
maximum probe counts as the local run. The orthographic checksum check
passed. CI did not print a checksum for the new perspective PNG, so no
cross-host byte-identity claim is made for that image. All **54 Metal
translation/pattern checks** also passed.

Hosted job IDs are `150243673967` (standalone) and `150243674641`
(integrated). This evidence document is a later documentation-only
follow-up; CI validates the implementation identity pinned at the top.

## Remaining boundary

The synchronous query helper allocates and reads back each batch. It is
not an interactive frame scheduler. The next
[frame integration source audit](1cm-frame-next-slice.md) proposes reusable
bounded ray/hit buffers and a GPU diagnostic image pass, with explicit
status presentation and no ordinary frame readback. Those APIs and tests
are proposed work, not additional implemented behavior.

The primary pass's legacy world/material bindings, camera reconstruction,
G-buffer and temporal lighting still need a deliberate bridge. Target
Windows/RTX execution, memory and frame-time measurements remain open,
as do the broader persistence, streaming, terrain and runtime migration
gates. No external VoxelFluids checkout, active save format or default
content pack was changed.
