# Centimetre perspective rays and exact Q12 traversal

The experimental centimetre renderer accepts a second bounded ray format,
`CmRayQ12`, and a host perspective producer, `cm_camera::PerspectiveQ12`.
The producer explicitly rounds its rays to 1/4096 cm ticks. CPU and GPU
then trace those same represented segments exactly. The world still has
one-centimetre cells; finer ray ticks do not create smaller voxels.

See [the executed checkpoint](1cm-perspective-checkpoint.md) for pinned
implementation identity, query counts, image checksums and validation.

This is an offscreen query path using the existing immutable V1 snapshot.
It does not replace the application's legacy primary pass. The earlier
quarter-origin/integer-displacement API and orthographic fixture remain
supported, with a separately named shader entry and adapter. Keeping that
contract avoids silently changing existing query meaning or wire inputs.

## Scope and acceptance

This slice continues [the camera source audit](1cm-camera-next-slice.md)
and the bounded GPU work. It addresses the charter's exact geometry,
explicit unavailable-data and software-traversal requirements G-01,
G-04, G-07 and R-01. Acceptance requires adapter-free layout/validation
tests, independent rational boundary fixtures, actual software-Vulkan
parity, all-pixel CPU comparisons for two perspective images, preserved
orthographic bytes, the full workspace gate and Metal translation.
It is not a target-hardware performance gate or a completed R4 migration.

## Host camera contract

Construct `PerspectiveQ12::new(window, origin, camera, size, range_cm)`, then
call `sample(pixel, work)` for each pixel. The consumer supplies:

- A canonical split `cm_ray::RayOrigin`: integer world cell plus binary64
  fractional centimetres. `Camera.position` is not a position adapter.
- The existing `Camera` orientation and lens conventions. `pixel_dir`
  generates one normalized f32 direction through the pixel centre, without
  temporal jitter. The represented f32 components are widened to f64;
  there is no second normalization.
- A finite positive range of at most 1,024 cm. Multiplying the widened
  direction by that range defines the source displacement. `Camera.near`
  is not a traversal start, and the segment interval is `0 <= u < 1`.
- Nonzero image dimensions, an in-range pixel and a per-ray probe budget.

Yaw, pitch, roll, horizontal FOV and presentation scale must be finite.
The unused `Camera.position` and `Camera.near` do not undergo that check.
FOV and presentation scale
must be positive with a finite product. The producer retains
`Camera::view_fov_x`'s existing effective horizontal-FOV clamp to
`[0.1, 3.0]` radians. The split origin, rather than a global float position,
is used before any subtraction or narrowing.

Origin fractions and displacement components are scaled by 4,096 and
rounded once to nearest, ties to even. A rounded fraction of 4,096 carries
one into the integer cell and leaves fraction zero. There is no component
clamping, endpoint clipping or silent range shortening. An origin carried
outside the window, zero displacement after rounding, or an out-of-window
rounded endpoint returns an error.

The emitted `PerspectiveSample` contains the checked GPU packet, the
`ExactRay` reconstructed from that packet, the original represented
direction and signed origin/displacement rounding differences. A source
endpoint just outside the window can round onto its boundary; containment
is promised for the emitted segment. Each coordinate changes by at most
half a tick at the origin or displacement, and by at most one tick at the
endpoint, relative to the represented source values. One tick is about
2.4414 micrometres. These bounds do not imply that a grazing ray keeps the
same hit after quantization.

CPU/GPU parity refers to the identical emitted ticks. It does not claim
bitwise equality with independently generated WGSL inverse-projection
rays or cross-platform f32 trigonometric regeneration near a rounding tie.
Integer translation of the world and supplied origin does not change the
window-local packet, because the world anchor remains integer throughout.

## Separate 48-byte ray ABI

`CmRayQ12` has three rows, with the same 48-byte stride as `CmHit`:

| Byte offset | Field | Meaning |
|---|---|---|
| 0 / 12 | `cell: [i32; 3]`, `work: u32` | Window-local centimetre cell and root/child probe allowance |
| 16 / 28 | `fraction_q12: [u32; 3]`, `pad0: u32` | Fractional ticks, each below 4,096; reserved zero |
| 32 / 44 | `displacement_q12: [i32; 3]`, `pad1: u32` | Signed tick displacement; reserved zero |

`CmRayQ12::from_exact` is a lossless adapter: it rejects off-lattice inputs
instead of rounding them. `to_exact` reconstructs and checks the packet.
Only the separately named camera producer performs rounding.

`SnapshotGpu::trace_q12` uses `cm_trace_q12_main`, composed from generated
centimetre constants, `cm_snapshot.wgsl`, one exact comparison helper and
`cm_trace_q12.wgsl`. The older
module is composed independently because its input binding has a different
meaning. Both modules use the same snapshot buffer, three-binding layout,
status codes and `CmHit` result. Snapshot format version remains one.

## Optional last-leaf reuse

`SnapshotGpu::new` uses `Q12Traversal::Root`. Calling
`with_q12_traversal(device, Q12Traversal::LastLeaf)` compiles a Q12
pipeline on the same device and retains the immutable upload. Both
arithmetic paths support this choice. Integer queries, the viewer
and the main application's renderer keep their existing defaults.

Only consecutive cells inside one aligned 8³ mixed leaf can reuse its
tagged reference. Each cell still passes through the original material
decoder and pays four logical probes. A shorter allowance exhausts
before decoding the next cell. There are no new bindings or packet
fields. See the [B05 comparison](1cm-b05-bench.md) for the workloads.

## Exact arithmetic and bounds

Let `Q = 4096`, origin cell `c`, fractional ticks `f`, displacement ticks
`d`, and integer plane `p`. For positive travel, the crossing parameter is

```text
N = Q * (p - c) - f
D = abs(d)
u = N / D
```

For negative travel, `N = Q * (c - p) + f`. Parallel axes have no event.
Cells and fractions are validated before multiplication; displacement
components lie in `[-4194304, 4194304]`. The origin lies in the half-open
`[0, extent)` window, 512 or 1,024 cm per axis, and the excluded endpoint may be on its
boundary. These terms and their signed endpoint sums fit i32.

All candidate planes lie inside the window, so valid event numerators and
denominators are at most `2^22`. Ordering `N1/D1` against `N2/D2` requires
products up to `2^44`. `SnapshotGpu` selects the comparison helper once,
using the features enabled on its device. With `SHADER_INT64`,
`cm_q12_compare_int64.wgsl` widens both factors before multiplication
and directly compares u64 results. Without the feature,
`cm_q12_compare_fallback.wgsl` splits each factor into two 16-bit limbs
and compares the high and low u32 words lexicographically. Both preserve
ordering and exact ties. The baseline module contains no 64-bit types.
If the native shader fails to compile, creation fails. A replacement
upload on the same device reuses the selected pipelines.

Uniform-air skips use integer binary searches to find interval ownership
after the chosen exit event. Every exactly tied axis advances. Near ties
remain distinct, even when comparison products differ by one. Negative
travel from an exact initial plane owns the negative-side cell; a solid
initial cell has time zero and no entry face. Stationary axes retain
ordinary half-open ownership. Events at the excluded endpoint are misses.

The independent visit guard is
`4 + sum(ceil(abs(d_axis) / 4096))`, at most 3,076 visits. Rounding upward
is necessary for motion of less than one centimetre; zero axes add zero.
The separate caller's probe budget still counts root and child accesses,
including implicit default children. Pending, budget exhaustion and
malformed data remain explicit outcomes rather than becoming sky.

## Reproduction and cost

With the software-Vulkan environment described in
[the snapshot contract](1cm-gpu-snapshot.md#validation-and-reproduction):

```sh
scripts/check.sh
cargo test --locked -p lithium-render cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1
LITHIUM_CM_TEST_INT64=1 cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::q12 -- --ignored --nocapture --test-threads=1
python3 scripts/metal_check.py
cargo run --locked -p lithium-render --example cm_perspective_preview -- /absolute/path/cm_perspective_preview.png
cargo run --locked -p lithium-render --example cm_snapshot_preview -- /absolute/path/cm_snapshot_preview.png
```

The second test command requires a CPU driver supporting native Int64.
It also compares 66 adversarial records against a separate baseline
device, including cross-products differing by one near 2^32 and 2^44.

The perspective example requests native Int64 when supported.
It uses the same frame, base and exact-width spindles
as the orthographic example. Each view has a single camera origin and
pixel-dependent perspective directions. It compares every GPU result to
the CPU ray before writing the image: status, cell, material, all entry
faces and rational plane time. The output colors come from GPU hits.
The example rejects incomplete or invalid queries and reports material
counts, maximum consumed probes and measured rounding differences.

Snapshot bytes and query-buffer costs remain those of the existing
consumer. A nonempty batch of N inputs needs three 48N-byte GPU buffers,
plus host inputs/results. Camera sampling itself constructs one small
value without allocation; examples allocate their image and batch vectors.
The owner compiles one additional compute pipeline. Query submission and
readback are synchronous and are not used by the interactive frame loop.
No frame-time or hardware-memory claim follows from the software run.

## Remaining integration boundaries

The next frame integration needs reusable buffers, asynchronous retirement,
an explicit conversion to G-buffer depth/normal/material, pending-data
presentation and a snapshot lifetime contract. Multiple entry faces are
not automatically a unit shading normal. Infinite rays, jitter, metre
camera positions, wider export windows and world streaming need separately
defined adapters. Target Windows/RTX execution and Apple runtime checks
remain distinct from software Vulkan and Naga's Metal translation.
`WidePerspectiveQ12` applies the same quantization to native wide
windows of up to 24 roots and ranges of up to 12,288 cm. See
[reusable wide rendering](1cm-wide-render.md).

`WidePerspectiveQ12::with_lens` takes a
[`RationalLens`](../crates/lithium-render/src/cm_camera/lens.rs) in
place of an angle `Camera`. The lens has an integer right, up and
forward basis, checked to be nonzero, orthogonal and right-handed in
`i128`, and a rational tangent of half the horizontal FOV. Its pixel
convention matches `Camera::pixel_dir`. Each direction uses only
correctly rounded binary64 arithmetic in a fixed order, then one
rounding to `f32`, so its packets are identical on every IEEE-754
platform. `RationalLens::from_triples` builds the yaw-then-pitch basis
of `Camera::rotation` from two Pythagorean triples `[sin, cos, hyp]`.
A malformed basis or triple returns `CameraRayError::Basis`, and a
zero tangent term returns `FieldOfView`. The V1 producer keeps only the
angle camera.
The [next frame source audit](1cm-frame-next-slice.md) identifies concrete
recording, texture and queue-ordering seams for that work.
