# Next centimetre camera slice — source audit

**Historical source audit, not an implemented camera migration.** The
[bounded Q12 perspective implementation](1cm-perspective.md) now resolves
the initial host-ray and wider-arithmetic decisions below. This audit
records the options considered before that implementation. It follows the
[executed bounded GPU checkpoint](1cm-gpu-checkpoint.md). The existing
`cm_snapshot_preview` already renders the orthographic fixture through the
exact GPU subset; repeating that fixture is not the next integration gate.

## Source findings

| Existing source | What it provides | Boundary to preserve |
|---|---|---|
| `crates/lithium-render/src/camera.rs`: `Camera::pixel_dir`, `rotation`, `view_proj_centered` | Camera orientation, horizontal FOV and pixel-centre conventions | `pixel_dir` produces a normalized f32 direction and has no jitter argument |
| `src/camera.rs`: `CameraUniform::new`, `position_rel` | f64 metre translation is rebased before narrowing; projection matrices are camera-centred | This is not an exact centimetre `RayOrigin` conversion |
| `src/renderer/frame.rs`, `src/gpu_world.rs::render_origin` | Current/previous camera positions are relative to the current legacy traced-box origin | The new path must retain its integer `ExportWindow` anchor and snapshot association |
| `shaders/frame.wgsl`: `camera_ray_dir`, `view_ray_dir` | Inverse-projection f32 rays, with matrix jitter and optional checker mapping | Arithmetic differs from `Camera::pixel_dir`; existing tests compare directions with a 1e-5 tolerance |
| `src/cm_gpu/layout.rs`: `CmRay::from_exact`, `to_exact` | Checked quarter-origin/integer-displacement conversion | Rejects unsupported inputs; neither rounds nor clips |
| `src/cm_gpu/dispatch.rs`: `SnapshotGpu::trace` | Batch queries on a caller-owned device | Allocates and waits for readback; not yet an asynchronous frame pass |
| `examples/cm_snapshot_preview.rs` | Exact fixture/export/upload/status handling and image output | Preserve the existing orthographic regression while introducing perspective inputs separately |

Paths in the table after the first row are relative to
`crates/lithium-render/` unless explicitly named otherwise.

## Smallest useful next implementation

Add a bounded perspective-camera reference capture with one explicitly
defined host ray producer. Supply a canonical `RayOrigin` independently of
`Camera.position`; reuse the existing orientation/FOV functions. Generate
finite `ExactRay` inputs once, retain those values and render a small CPU
reference image. Report which identical inputs the current GPU adapter
accepts. Ordinary perspective directions will mostly be unsupported;
unsupported inputs must not be relabeled as GPU misses.

Use a declared finite range and a fixture/camera placement that keeps the
first capture inside its exported window. A later clipping policy can be
added deliberately instead of being hidden inside an adapter. This first
reference would establish perspective-ray meaning and reproducibility
before extending the verified GPU arithmetic.

## Numerical decisions

### Origin authority — proposed

Use the existing split `RayOrigin` as the next capture's position. The
application's f64 metre `Camera.position` needs a separately specified
adapter. `WorldPoint::voxel()` floors the exact represented binary64 value
multiplied by 100; ordinary `position * 100 - cell` arithmetic can disagree
with that ownership or yield a residual that does not fit the existing
split representation. There is deliberately no implicit conversion today.

### Direction authority — proposed

Generate a direction once with `Camera::pixel_dir`, widen its represented
f32 components to f64, apply a declared finite range, and retain the
resulting `ExactRay`. That defines exact traversal of those represented
inputs. It does not establish bitwise equivalence with camera rays generated
independently by WGSL inverse projection. Keep jitter disabled for the
initial reference, then introduce it through a defined ray-construction
contract rather than an approximate-equality assumption.

### Range and clipping — unresolved

The active primary pass calls legacy tracing from zero to `INF`; its
projection `near` value does not define a matching traversal start. The
centimetre API uses a half-open finite segment. Specify its range and
outside-window policy. The existing GPU adapter requires the starting cell
inside and the entire segment contained, with the excluded endpoint allowed
on the boundary. Component clamping or moving the origin would alter the
ray; neither is an existing feature.

### Wider GPU arithmetic — unresolved

Represented f32 directions, a new fixed-point format, and a separately
declared approximate visual tracer are different contracts. Each needs its
own numerical proof, bounds, invalid-input policy and differential tests.
They cannot inherit the current at-most-4,096 numerator/denominator and
at-most-2^24 cross-product proof. No universal epsilon or arbitrary-f64
camera-ray guarantee follows from the bounded integer results.

## Why the primary pass comes later

`src/passes/primary.rs` and `shaders/primary.wgsl` combine legacy world
bindings, beam skips, LOD, objects, water, material shading, motion vectors
and G-buffer outputs. `frame.wgsl` imports the legacy `common.wgsl` scale.
Replacing its trace call directly would leave those dependent contracts
unresolved.

The centimetre hit carries rational segment time, potentially several
entry faces, no entry face for an initial solid hit, and explicit pending,
budget and invalid outcomes. The active G-buffer expects metre depth, a
shading normal, material/level, motion and albedo. A bridge needs declared
mappings: pending data cannot silently become sky, and a set of entry-face
signs is not automatically a unit shading normal.

The suggested next acceptance boundary is reproducible perspective inputs
and CPU images, explicit supported/unsupported GPU counts, preserved status
distinctions, and unchanged results after translating the canonical origin
and fixture by an integer world anchor. General GPU camera integration and
target Windows/RTX execution/performance remain subsequent gates.
