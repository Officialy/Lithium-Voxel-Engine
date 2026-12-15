# Reusable wide Q12 rendering

The [B01/B09 fixture](1cm-b01.md) needs windows of up to 24 roots per
axis. The V1 batch, surface and camera types remain limited to two
roots. Three separately typed wrappers reuse their machinery for the
[native wide V2 query](1cm-b01.md#native-wide-v2-query). None accepts
a V1 snapshot or packet, and no V1 type accepts a wide one.

| Wide type | Reuses | Adds |
|---|---|---|
| [`WideQ12Batch`](../crates/lithium-render/src/cm_gpu/wide_batch.rs) | `Q12Batch` buffers, bindings and recording | Binds only a `WideSnapshotGpu`, records `WideRayQ12` packets |
| `WideTraceReceipt` | `Q12TraceReceipt` | `belongs_to(&WideSnapshotGpu)` |
| [`WideSurfacePass`](../crates/lithium-render/src/cm_gpu/wide_surface.rs) | `CmSurfacePass` layout, rounding and point ABI | 12,288 cm extent override, native Int64 only |
| `wide_surface_point` | `surface_point` | CPU reference with the wide bounds |
| [`WidePerspectiveQ12`](../crates/lithium-render/src/cm_camera.rs) | `PerspectiveQ12` quantization | 1–24 roots, range up to 12,288 cm, `WideRayQ12` samples |

`WideSnapshotGpu::with_snapshot` uploads another export on the same
device with the existing layout and compiled pipeline. Batches compile
nothing while recording. `WideRayQ12` exposes read-only accessors; a
packet can only be built through the checked encoder or the camera.

## Resources and ordering

A batch owns two `48 × capacity` byte buffers and binds exactly the
active count. `write_and_record` uploads the active packets and records
the trace into the caller's encoder. `record_uploaded` retraces the
retained packets, for example after rebinding a same-window geometry
update. Rebinding to an upload with a different window clears the
uploaded count, so the next record needs fresh packets. B09 uses this
to send identical local packets to the translated upload.

`WideSurfacePass::new` allocates one 32-byte point per slot and compiles
one pipeline with `CM_SURFACE_EXTENT = 12288`. It rejects a device
without `SHADER_INT64`. Count changes and growth require an explicit
`rebind`; until then recording returns `SurfaceBinding`. Growth discards
uploaded packets. Submit each recorded encoder before writing the same
batch again, as for V1. Recording performs no readback or wait.

## Numerical contract

Surface reconstruction keeps the [V1 rounding rule](1cm-surface.md):
each axis rounds `d × t_num / t_den` to the nearest tick, ties away
from zero, then adds the integer start. With wide bounds `|d|` and
`t_den` reach 3 × 2²⁴, so the product reaches 9 × 2⁴⁸. The WGSL travel
helper widens to u64 before multiplying. The CPU reference uses i64.
Points stay window-local i32 ticks, at most 50,331,648 per axis. Signed
faces and cells come from the trace unchanged. Non-hits keep their
status with zero position, normal and material.

The wide camera validates its window first, then applies the V1 checks
in the same order: image size, orientation, field of view, range,
origin, carry and endpoint. Displacement components may reach
12,288 cm. A pixel whose rounded endpoint leaves the window is rejected,
never clipped. Inside V1 limits it produces exactly V1's packets and
CPU segments.

## Verification

All commands run from the repository root with Cargo output on D:.
Commands marked WSL run under the Mesa lavapipe ICD with
`LITHIUM_CM_TEST_INT64=1`.

| Check | Command | Result |
|---|---|---|
| Unit tests | `cargo test --locked -p lithium-render --lib cm_` | Camera equivalence and refusal, wide point bounds, 2⁵¹ products, V1 refusal of wide records |
| Camera against oracle | `cargo test --locked -p lithium-render --example cm_b01` | At 33 × 19 the wide camera reproduces all 15,048 orbit packets at both anchors |
| Reuse on CPU Vulkan | `cargo test --release --locked -p lithium-render --lib cm_gpu::gpu_tests::wide_frame -- --ignored` | WSL: seven records, translation, retrace after edit, prefix of 3, growth to 64. SwiftShader: `Int64Required` |
| Full preview | `cargo run --release --locked -p lithium-render --example cm_b01 -- --preview DIR` | WSL: 24 views, 541,728 pixels |

The reuse test traces a 24-root row near the origin and at the world
edge. Records cover a 20-root air skip to a solid root, a mixed palette
leaf, a miss, a zero-probe budget, an unknown root, an initial hit and
negative ownership from an exact plane. Each frame must equal the
synchronous query and the CPU point reference. A same-window edit must
change only the edited material.

`--preview` renders all prescribed orbit views at 198 × 114, six times
the verification grid in each dimension. Two retained lanes, one per
anchor, receive the same packets in one submission per view. Each lane
keeps its batch, surface pass and capture buffers across all views.
Every pixel must agree at both anchors, match the CPU tree with the
same minimal probe count and equal `wide_surface_point`. The plane
oracle must give the same cell and rational parameter.

On llvmpipe (LLVM 20.1.2, Mesa 25.2.8) with `SHADER_INT64` enabled:

| Radius | Rays | Hits | Misses | Oracle checks | Probes | Maximum |
|---|---:|---:|---:|---:|---:|---:|
| 2 m | 180,576 | 109,152 | 71,424 | 180,576 | 675,892 | 6 |
| 10 m | 180,576 | 109,152 | 71,424 | 180,576 | 1,084,094 | 9 |
| 50 m | 180,576 | 109,152 | 71,424 | 180,576 | 3,284,560 | 25 |

The run took 88 s of wall time, mostly CPU verification. This is a
correctness run, not a timing. The example writes a shaded and a signed
face sheet per radius. The view geometry and range scale with the
radius and every segment ends inside the footprint, so all three sheets
show the same top face and range-limited horizon. Images stay outside
Git.

## Limits

- No wide diagnostic, material or indexed image pass exists. The
  preview shades readback records on the host for inspection only.
- The preview reads back every view to verify it. Ordinary rendering
  would keep records on the GPU.
- Results come from software Vulkan. No physical GPU run or frame
  timing has been recorded.
- The prescribed B01 views never see a side face. Thin and side
  geometry need other fixtures, such as B03.
