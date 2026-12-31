# Reusable wide Q12 rendering

The [B01/B09 fixture](1cm-b01.md) needs windows of up to 24 roots per
axis. The V1 batch, surface, material and camera types remain limited
to two roots. Separately typed wrappers reuse their machinery for the
[native wide V2 query](1cm-b01.md#native-wide-v2-query). None accepts
a V1 snapshot or packet, and no V1 type accepts a wide one.

| Wide type | Reuses | Adds |
|---|---|---|
| [`WideQ12Batch`](../crates/lithium-render/src/cm_gpu/wide_batch.rs) | `Q12Batch` buffers, bindings and recording | Binds only a `WideSnapshotGpu`, records `WideRayQ12` packets |
| `WideTraceReceipt` | `Q12TraceReceipt` | `belongs_to(&WideSnapshotGpu)` |
| [`WideSurfacePass`](../crates/lithium-render/src/cm_gpu/wide_surface.rs) | `CmSurfacePass` layout, rounding and point ABI | 12,288 cm extent override, native Int64 only |
| `wide_surface_point` | `surface_point` | CPU reference with the wide bounds |
| [`WideMaterialPass`](../crates/lithium-render/src/cm_gpu/wide_material.rs) | `CmMaterialPass` image trace, table binding and RGBA8/R32Uint targets | Wide batch and surface, 12,288 cm material bounds, native Int64 only |
| `wide_material_pixel` | `material_pixel` | CPU reference with the wide bounds |
| [`WidePerspectiveQ12`](../crates/lithium-render/src/cm_camera.rs) | `PerspectiveQ12` quantization | 1–24 roots, range up to 12,288 cm, `WideRayQ12` samples |

`WideSnapshotGpu::with_snapshot` uploads another export on the same
device with the existing layout and compiled pipeline. Batches compile
nothing while recording. `WideRayQ12` exposes read-only accessors; a
packet can only be built through the checked encoder or the camera.

## Resources and ordering

For direct consumption, create a `WideMaterialPass::new_direct` image.
Call `write_direct(queue, template, deltas)` with one checked template
and exactly one `[dx, dy, dz, 0]` in signed Q12 ticks per pixel.
Only the first 32 template bytes are uploaded. Both the query and
point pipelines read the same active range of this input. They ignore
the fourth displacement lane. No expansion dispatch or full ray
buffer is allocated. Record `record_uploaded`, or split it into
`trace_uploaded` and `record_materials` for timestamps. Submit before
reusing the owner. Use `copy_direct_input` for an explicit capture.
For same-window geometry edits retain this input and retrace. A
window or image shape change requires a fresh upload. Mixing the
camera formats returns `CameraFormat` before any queue writes.

For a camera with a common origin and work cap,
[`WideCameraUpload`](../crates/lithium-render/src/cm_gpu/wide_camera.rs)
keeps a 48-byte template uniform and an array of signed Q12
displacements with one unused lane. Call `write_and_expand`,
`trace_uploaded` and `record_materials` on one encoder. The first
call invalidates the previous trace. Submit before reusing either
owner. Rebind the camera upload after resizing. An edit in the same
window reuses the expanded packets without a second expansion.
`copy_camera_packets` copies the active prefix for explicit checks.

To measure traversal separately, use `WideMaterialPass::write_and_trace`,
insert the encoder timestamp, then call `record_materials` on that
encoder before consuming points or image targets. This is the same
sequence as `write_and_record`. Queue writes run before encoded
commands. The trace timestamp interval excludes staging and cannot
measure host-to-device transfer time.

A full packet batch owns two `48 × capacity` byte buffers and binds exactly the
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

## Material and diagnostic images

`WideMaterialPass` owns one image's wide batch, surface points and
material targets with the [V1 material contract](1cm-materials.md):
128 bytes per full packet slot, eight bytes per pixel and a 1,024-byte
table. The direct version uses 96 bytes per slot and 32 shared bytes
instead, with the same textures and table. It
compiles the surface and material shaders with
`CM_SURFACE_EXTENT = CM_MATERIAL_EXTENT = 12288`. The table must match
the upload's registry. `update_table` resolves the retained hits and
points again without tracing. `rebind_snapshot` takes an upload and
table together; a changed window needs a fresh packet upload.
`record_uploaded` retraces after a same-window edit.

The material checks need no 64-bit arithmetic: cells and tick
positions stay below 12,288 × 4,096 = 50,331,648, well inside i32.
The pass still requires `SHADER_INT64`, because its traces and points
do. `CmDiagnostic` reads only hit statuses, normals and materials and
has no window bound, so it binds `WideMaterialPass::hits_buffer`
unchanged.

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
| Images on CPU Vulkan | `cargo test --release --locked -p lithium-render --lib cm_gpu::gpu_tests::wide_material -- --ignored` | WSL: seven pixels, table change, translation, retrace after edit, resize to three. SwiftShader: `Int64Required` |
| Full preview | `cargo run --release --locked -p lithium-render --example cm_b01 -- --preview DIR` | WSL: 24 views, 541,728 pixels |

The reuse test traces a 24-root row near the origin and at the world
edge. Records cover a 20-root air skip to a solid root, a mixed palette
leaf, a miss, a zero-probe budget, an unknown root, an initial hit and
negative ownership from an exact plane. Each frame must equal the
synchronous query and the CPU point reference. A same-window edit must
change only the edited material. The image test runs the same records
through `WideMaterialPass` and a `CmDiagnostic` of its hits. Every
material and diagnostic pixel must equal its CPU reference. A table
change must leave hits and points untouched. The translated image must
be byte-identical. A resize to three pixels must keep the wide
pipelines, refuse a retrace until a fresh upload and match the edited
image's first three pixels.

`--preview` renders all prescribed orbit views at 198 × 114, six times
the verification grid in each dimension. It uploads only the
[compact plane](1cm-b01.md#compact-plane-storage), checking 26,604
bytes per buffer on a shared trace pipeline. Two retained lanes, one per
anchor, receive the same packets in one submission per view. Each lane
keeps its `WideMaterialPass`, `CmDiagnostic` and capture buffers across
all views. Hits, points and both images must be byte-identical at both
anchors. Every record must match the CPU tree with the same minimal
probe count, every point `wide_surface_point`, and every pixel
`wide_material_pixel` and `diagnostic_pixel`. The plane oracle must
give the same cell and rational parameter.

On llvmpipe (LLVM 20.1.2, Mesa 25.2.8) with `SHADER_INT64` enabled:

| Radius | Rays | Hits | Misses | Oracle checks | Probes | Maximum |
|---|---:|---:|---:|---:|---:|---:|
| 2 m | 180,576 | 109,152 | 71,424 | 180,576 | 675,888 | 6 |
| 10 m | 180,576 | 109,152 | 71,424 | 180,576 | 1,084,104 | 9 |
| 50 m | 180,576 | 109,152 | 71,424 | 180,576 | 3,284,535 | 25 |

The software Vulkan workflow checks the 50 m counts above and the
SHA-256 hashes of all six PNGs against the per-occurrence reference.
The example writes the GPU material and
diagnostic images of all eight views as one sheet each per radius. The
view geometry and range scale with the radius and every segment ends
inside the footprint, so all three sheets show the same top face and
range-limited horizon. Images stay outside Git.

## Limits

- No wide indexed material output or lighting pass exists.
- The preview reads back every view to verify it. Ordinary rendering
  would keep records on the GPU.
- `--hardware NAME` selects only the single discrete Vulkan adapter
  with that exact name and requires `SHADER_INT64`. On the RTX 3070 Ti
  the parity and preview passed with the results above. See the
  [RTX checkpoint](1cm-rtx-checkpoint.md). No frame timing has been
  recorded.
- `WidePerspectiveQ12::with_lens` gives platform-independent packets
  only for an exact [`RationalLens`](../crates/lithium-render/src/cm_camera/lens.rs).
  The B01 orbit uses one, and its six images are byte-identical on
  lavapipe under Linux and the RTX under Windows. `new` with an angle
  `Camera` still evaluates `tan`, `sin` and `cos`, whose last bit can
  differ between platform math libraries and even between call sites
  that the compiler folds differently. Do not compare its packets
  across platforms.
- The prescribed B01 views never see a side face. Thin and side
  geometry need other fixtures, such as B03.
