# Reusable Q12 tracing and GPU diagnostic images

This isolated centimetre path records **Q12 trace → diagnostic image → GPU
consumer/copy** into a caller-owned command encoder. It keeps the existing
exact traversal and `CmHit` record unchanged. Ordinary recording does not
submit, map results, wait for completion, or construct a host result vector.
The active legacy renderer and its 16-cells/metre world are separate.

This implements the bounded ownership/output portion of the
[frame source audit](1cm-frame-next-slice.md). Requirements addressed are
the charter's G-04 (unknown is distinct from air), G-07 (CPU reference
authority), R-01 (software compute baseline), and the bounded stale-data
cases of R-02. It is not a residency system or a passed runtime migration
gate. The [executed checkpoint](1cm-frame-checkpoint.md) records what has
actually been run; the [next-steps handoff](1cm-next-steps.md) is the resume
point for subsequent sessions.

## Ownership and public API

`lithium_render::cm_gpu::Q12Batch` owns two capacity-sized buffers, an exact
active-range bind group, and cloned handles to one immutable snapshot's
buffer, layout and Q12 pipeline. Dropping the caller's `SnapshotGpu` or CPU
world cannot change that association. `Q12TraceReceipt` retains the exact
snapshot buffer, window, registry, revision and active count at recording
time. `same_snapshot` and `belongs_to` compare buffer identity rather than
assuming that registry/revision/window metadata is globally unique.

| Operation | Effect and invalidation |
|---|---|
| `Q12Batch::new(device, snapshot, capacity, active_count)` | Checks nonzero counts, u32 record indexing, checked byte product, storage/buffer limits and dispatch/workgroup limits; reserves two buffers |
| `set_count(device, count)` | Checks first, then changes both binding ranges to exactly `48 * count` bytes; unchanged count is a no-op; buffers are retained |
| `grow(device, capacity)` | Explicitly replaces both buffers only when larger; invalidates uploaded packets; downstream hit bindings must be rebound |
| `rebind_snapshot(device, snapshot)` | Replaces snapshot binding and metadata; same-window packets remain reusable, changed-window packets are invalidated |
| `write_and_record(queue, encoder, packets)` | Requires exactly the active count before any queue write; uploads the packets and records the unchanged Q12 trace pipeline |
| `record_uploaded(encoder)` | Reuses the last uploaded active prefix; rejects an uninitialized or too-short upload |
| `hits_buffer()` | Exposes storage results for a later GPU pass or explicit capture; only a preceding recorded trace establishes current results in queue order |

Capacity is an explicit caller reservation, bounded by actual device
limits. A caller that needs a smaller application-wide memory allowance
must limit its reservations. The shader still bounds invocations using
`arrayLength`; exact binding ranges make this the **active count**, even
when the last 64-lane workgroup extends into unused capacity. No extra
count uniform or modified traversal entry is needed.

Rejection during count/size admission preserves the existing state.
Growth deliberately does not copy packets or results. A smaller active
count may reuse the valid prefix of a longer upload; a later short upload
replaces that validity bound, so increasing the active count beyond it
requires fresh packets.

All resources and methods must use the same creating device. These are
wgpu resource owners, not cross-device adapters or an allocation-failure
recovery layer for driver out-of-memory conditions.

## Submission order is part of the contract

`Queue::write_buffer` schedules uploads before the next submission. It
does not put an upload at the current position inside a command encoder.
For one batch, use **upload/record → submit → next upload/record**. A CPU
completion wait is unnecessary; queue ordering separates those frames.
Two uploads into one batch before either recorded frame is submitted can
make both frames consume the later packets. The API documents this
precondition and does not claim to enforce a caller-owned submission.

For two views in one submission, use two distinct batches:

```rust,ignore
let mut encoder = device.create_command_encoder(&Default::default());
let left_receipt = left.write_and_record(&queue, &mut encoder, &left_packets)?;
left_image.record(&mut encoder, left.active_count())?;
let right_receipt = right.write_and_record(&queue, &mut encoder, &right_packets)?;
right_image.record(&mut encoder, right.active_count())?;
// GPU presentation or copies can follow the two conversion passes.
let submission = queue.submit([encoder.finish()]);
// Keep receipts with this submission if a capture needs source association.
```

Receipts describe recorded work, not GPU completion. They do not retain a
historical copy of mutable ray/hit buffers or image pixels. To preserve a
particular frame for later CPU readback, append its capture copies before
those resources are reused, or capture after submission before overwriting
them. Retained receipts and queued commands keep referenced snapshot
allocations alive, which must be included in a consumer's retention budget.

## Diagnostic output

`CmDiagnostic::new(device, hits, capacity, size, palette, max_pixels)`
binds the result allocation and creates a standalone compute pipeline,
an immutable 256-entry RGBA8 palette, and two output textures:

| Output | Format | Meaning |
|---|---|---|
| Color | `Rgba8Unorm` | Integer-defined diagnostic colors; no sRGB transfer or physical lighting claim |
| Status/flags | `R32Uint` | Known status class, all signed hit-face flags, initial/multiple-face and malformed-hit markers |

Both support storage writes, texture reads and explicit copies. A GPU
consumer can use their views without any readback. `record(encoder,
active_count)` requires `active_count == width * height <= capacity`
before opening the pass. Every active pixel is written, including failure
statuses. Texture dimensions supply the pixel bounds; there is no mutable
size uniform that can change an earlier recorded conversion.

Creation and explicit resize check the logical pixel allowance, checked
products, u32 indexing, signed texture coordinates, hit-buffer usage and
size, storage/texture/device limits, two storage textures, and the 8×8
workgroup. `resize` with unchanged dimensions reuses resources. A successful
resize replaces textures and bindings. `rebind_hits` is required after
batch growth; keeping the old binding intentionally retains the old buffer.

`update_palette` replaces an immutable palette buffer and binding. An
earlier recorded conversion therefore keeps its earlier palette even if
both conversions are submitted together. A palette-only change can run
conversion against existing hits without uploading rays or retracing.

### Status encoding and colors

The low eight bits contain status 0–5, or 255 for an unknown raw status.
Bits 8–13 are `-X,+X,-Y,+Y,-Z,+Z`; bit 14 marks a zero-face hit, bit 15
marks multiple entry faces, and bit 16 marks malformed hit metadata.
Other bits are zero. The original `CmHit` retains the full raw status,
material, exact cell, rational time, probe count and signed face vector.

| Result | Color policy |
|---|---|
| Miss | Fixed dark blue-grey for an empty **finite segment** |
| Pending | Yellow 8×8 checker |
| Budget exhausted | Orange four-pixel vertical bands |
| Invalid snapshot | Red 4×4 checker |
| Invalid ray | Blue 2×2 checker |
| Unknown status / malformed hit | Magenta 1×1 checker |
| One-face hit | Explicit palette RGB with integer axis/sign shading |
| Initial, no-face hit | Palette with a 2×2 marker pattern; no zero normal normalization |
| Multiple-face hit | Palette with a 1×1 marker pattern; all entry-face signs retained |

Single-face RGB factors out of 256 are `-X:208`, `+X:160`, `-Y:128`,
`+Y:256`, `-Z:224`, `+Z:176`. Initial-hit factors are 128/192 and
multiple-face factors are 96/256. Each channel uses
`(channel * factor + 128) >> 8`; valid-hit alpha is preserved. Only the
final UNORM texture store converts the resulting bytes to float.
`diagnostic_pixel` is the independent host mapping used by image tests.

The conversion does not invent a unique normal for an edge/corner,
reinterpret an unresolved result as sky, or change exact traversal data.
Malformed hit metadata is shown explicitly before any palette indexing.

## Work reuse and invalidation

The consumer owns a bounded cache of its current packets and completed
image. There is no automatic process-global snapshot cache or camera
comparison hidden in these low-level passes.

| Changed input | Work due |
|---|---|
| Split origin, orientation/FOV, dimensions, finite range, query allowance, integer window | Regenerate packets, upload and trace; convert output |
| Geometry-only immutable upload with unchanged window | Rebind exact snapshot, trace existing packets, convert output |
| Palette only | Replace palette and convert existing hits |
| Output dimensions | Check counts/budgets, explicitly resize/rebind as needed, regenerate camera packets |
| Nothing relevant | Retain the completed image and record no new trace/conversion |

No `MAP_READ`, channel receive, polling wait or result-vector construction
occurs in batch or diagnostic recording. Explicit capture helpers may use
all of those operations after commands have been submitted.

## Resource and execution budget

For capacity `C` and image pixels `N`, one view owns `96C + 8N + 1024`
logical GPU bytes in query buffers, output texels and palette, plus its
shared immutable snapshot and pipeline/driver overhead. No ordinary frame
needs the synchronous helper's additional `48N` GPU readback buffer.
The optional [surface pass](1cm-surface.md) adds `32C` bytes per view
and consumes the same packets and hits. The viewer adds this storage on
first use of [unlit materials](1cm-materials.md).
The hit buffer has `COPY_SRC` usage so an explicit capture can append a
copy. Queue upload staging, alignment, old resources retained by queued
commands, host packets and capture allocations are additional.

A changed ray image uploads `48N` bytes and records `ceil(N/64)` tracing
workgroups. Conversion uses `ceil(width/8) * ceil(height/8)` workgroups.
Actual trace cost depends on geometry and the per-ray probe budget; these
are logical counts, not measured frame-time or memory-residency claims.
The example retains two host packet vectors and reuses their allocations.

## Reproduction and boundaries

`cm_frame_preview` builds the same verified 160 cm frame, 1/2/4 cm bars
and base as the earlier captures. It records three changing pairs of
320×240 perspective views into reused buffers/textures, composes the
two images with a GPU texture copy, and waits only for explicit final
capture. It compares every captured hit to the exact CPU ray, every
surface record to the signed integer reference and each color/status
pixel to the host mapping, then writes the GPU-produced PNG.

```sh
cargo test --locked -p lithium-render cm_gpu::
# Explicit, isolated CPU Vulkan ICD environment required for the following:
cargo test --locked -p lithium-render cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1
cargo run --locked -p lithium-render --example cm_frame_preview -- /tmp/cm-frame.png
cargo run --locked -p lithium-render --example cm_perspective_preview -- /tmp/cm-perspective.png
cargo run --locked -p lithium-render --example cm_snapshot_preview -- /tmp/cm-orthographic.png
python3 scripts/metal_check.py
scripts/check.sh
```

The tests/examples restrict the instance to Vulkan and require a CPU
adapter before requesting the device. That validates real shader execution
without using a hardware GPU. It does not establish RTX/Metal performance.
The Metal check validates translation and known generated-source hazards;
it does not execute an Apple GPU driver.

The [interactive viewer](1cm-viewer.md) now consumes this image in a
separate example. The query and image passes remain independent of the
window. Open integration work includes a legacy G-buffer adapter,
lighting, temporal history, streaming, an implicit metre-camera origin
conversion, or the main application's centimetre migration. Lighting
consumers would need to use the emitted points and a material mapping
validated against the retained registry.
