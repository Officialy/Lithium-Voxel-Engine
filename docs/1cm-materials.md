# Registry-checked centimetre materials

The optional `lithium_render::cm_gpu::CmMaterialPass` pairs the actual
[Q12 surface](1cm-surface.md) and exact hit with an immutable appearance
table. It produces an unlit RGBA8 image and an independent R32Uint
status image. Press V in the [viewer](1cm-viewer.md) to present these
materials. L applies directional light during presentation. The raw
unlit RGBA8 and status images stay intact. The active game still uses
the legacy renderer.

## Try two appearances on one trace

With an isolated [CPU Vulkan driver](1cm-gpu-snapshot.md) run

```sh
cargo run --locked --release -p lithium-render --example cm_material_preview -- target/cm-material.png
```

The left side shows the checked frame and bars. The right side uses
different RGBA entries for the same five material IDs. The second
submission reuses the first submission's exact hit and point buffers.
The example checks both images, each status word, the original rays,
geometry and buffer identity before saving the 640×240 PNG. It requests
`SHADER_INT64` when supported. The material shader itself uses baseline
WGSL and accepts the same records from either surface variant.

## Add materials to an existing image

For viewers with an optional material mode, create a `CmImageBatch`
and bind its hits to `CmDiagnostic`. Its `write_and_record` and
`record_uploaded` methods trace only. On first use or a table change,
call `prepare_material(device, &table)` with the fixture's registry.
After tracing, call `record_materials(encoder)` before sampling the
`CmMaterialOutput` from `material()`. This can happen later in the
same encoder or in a subsequent submission. It reconstructs points
once per consumed trace and resolves color only for new points or a
changed table. A hidden output can be stale until recorded again.

Submit each encoder before reusing the owner. Rebind downstream views
after a resize and the diagnostic hit buffer after growth. An attached
table must match each replacement snapshot. For a simultaneous registry
and table change use `CmMaterialPass::rebind_snapshot` or a new owner.
A rejected table leaves the current output and trace usable.

## Indexed presentation

For a consumer that needs only presentation, `CmImageBatch` can
produce a single `CmIndexedOutput` instead of the raw pair. The
[viewer](1cm-viewer.md#indexed-materials) selects this with `--indexed`.
The standalone `CmMaterialPass` and the material preview always keep
their independent raw RGBA and status outputs.

1. Call `prepare_indexed_material(device, queue, &table)` on first
   use and table changes. A mismatched registry fails before any
   palette write or change of output.
2. After tracing, call `record_materials` as for raw images. Each
   fresh trace reconstructs points and dispatches `cm_indexed_main`
   over the active rectangle. Table changes alone queue one write
   to the retained palette and leave the index texture unchanged.
3. Read `indexed_material()` and bind `index_view()` as an unsigned
   texture plus `palette_buffer()` as 256 read-only RGBA words.
   Submit before the next table or packet update. Bindings survive
   palette changes. Rebuild them after resizing or switching outputs.

| R32Uint bits | Meaning |
|---|---|
| 0–16 | Original status, signed face, initial, tied and malformed flags |
| 17–24 | ID 1–255 for a validated hit, zero otherwise |
| 25–31 | Zero |

Mask off the ID before applying lighting. Invalid and unavailable
records use the same display overlays at the source pixel coordinate.
When the output kind changes, a new surface pass needs reconstruction
even if a previous output consumed the same trace. An unchanged batch
and upload can reuse hits. Only one output is active at a time.
The viewer holds its diagnostic targets independently.

## Registry and source identity

Supply a complete `[[u8; 4]; 256]` table with the world's full 32-byte
`RegistryKey`. The world owner controls the mapping. The key identifies
the meaning of each ID, so changing display colors alone can retain the
key. A different ID namespace needs its own key. A matching key cannot
detect an incorrectly labelled table. No legacy ID translation occurs.

```rust,ignore
let table = CmMaterialTable::new(content_registry, rgba);
let mut image = CmMaterialPass::new(device, &upload, &table, size, pixel_budget)?;
let mut encoder = device.create_command_encoder(&Default::default());
let receipt = image.write_and_record(queue, &mut encoder, &packets)?;
let submission = queue.submit([encoder.finish()]);
// Retain receipt, submission and the applied table together for capture.
```

The pass privately owns the query batch and point pass. It never accepts
a caller's old receipt as permission to recolor mutable storage. A source
change compares immutable upload identity even if registry, revision,
window and every ID match. An incoming table must match the registry of
the proposed upload. Rejection precedes any queue write, encoder change
or replacement of the previous usable state.

| Change | Operation |
|---|---|
| First image, camera, FOV, range or work allowance | Generate checked packets and call `write_and_record` |
| Same-window edit or different registry | `rebind_snapshot(device, &upload, &table)` then `record_uploaded` to retrace retained packets |
| New window | Rebind the upload and table, then supply new packets |
| New dimensions, including equal-area reshapes | `resize` then supply new packets and rebind downstream image views |
| Appearance only | `update_table(device, &table)` then `record_materials` |
| No change | Retain the image. Repeating `record_materials` on a clean pair records no dispatch |

Submit each recorded encoder before reusing the owner. A discarded
encoder invalidates the caller's ordering guarantee. Keep separate owners
for simultaneous views. Read exposed buffers and textures in queue order
and never write them externally. A `Q12TraceReceipt` identifies geometry
only. It cannot prove completion, identify the appearance version or
preserve an old image. Copy before reuse when historical bytes matter.
The previous texture contents stay in place until a new resolve writes
them or a successful resize replaces the targets.

## Output contract

The color is the table's unmodified RGBA8 value, without lighting or
automatic sRGB conversion. Alpha can be zero on a hit. Use the
[status word](1cm-gpu-frame.md#status-encoding-and-colors) for classification.

- Miss, pending, exhausted budget, invalid snapshot and invalid ray use
  transparent black and retain classes 0, 2, 3, 4 and 5. Unknown status
  maps to 255. These branches skip the material lookup.
- A valid hit has ID 1–255. Hit and point status, material and signed
  faces must agree. For each axis with cell index `c`, the point lies in
  the closed tick interval `[4096*c, 4096*(c+1)]`. A negative face
  requires the lower endpoint, a positive face the upper. A secondary
  axis can round to either boundary. Only the trace determines ownership.
- Hit class 1 retains the six direction bits in positions 8–13. Bit 14
  marks the initial interval, bit 15 multiple entry faces. An inconsistent
  hit writes transparent black and class 1 with bit 16 set. Check that
  bit before using hit data. Raw records remain available separately.

Each image of N pixels and C reserved slots uses `128*C + 8*N + 1024`
logical GPU bytes, excluding the shared snapshot, driver overhead,
in-flight resources and capture copies. The owner also retains a host
copy of the table. At 320×240 with no spare capacity this is 10,445,824
GPU bytes. Growth replaces storage, shrink preserves it and binds only
active records. New targets and bindings are staged before swapping.
Fixed-size recording has no application-owned allocations or readbacks.

`WideMaterialPass` applies this contract to native wide traces with
cell indices below 12,288 and `t_den` up to 12,288 × 4,096. See
[wide rendering](1cm-wide-render.md#material-and-diagnostic-images).

## Verification boundary

This slice addresses G-04, G-07 and R-01 of the [charter](project-bible/architecture/00-charter.md)
and follows the CPU authority boundary in [proposed ADR 004](project-bible/planning/17-decisions.md).
The [ray catalog](project-bible/validation/test-catalog.csv) includes
RAY-002, 006, 007, 010 and 013. The tests compare each active hit with
the CPU tree, points with signed integer reconstruction and both textures
with the host mapping. They cover equal IDs in different registries,
rejections, queued recoloring, an edit, growth, shrink and a shifted window.

```sh
cargo test --locked -p lithium-render --lib cm_gpu::material
# Isolate a CPU Vulkan ICD for both runs. The second requires native Int64.
cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::material -- --ignored --nocapture --test-threads=1
LITHIUM_CM_TEST_INT64=1 cargo test --locked -p lithium-render --lib cm_gpu::gpu_tests::material -- --ignored --nocapture --test-threads=1
```

For a separate hardware parity check, first reserve exclusive graphics
access. Use a fresh session without software ICD overrides. Pass the
exact name of one discrete Vulkan adapter.

```powershell
cargo run --locked --release -p lithium-render --example cm_hardware_check -- "NVIDIA GeForce RTX 3070 Ti"
```

This blocking check requires native Int64 and products exceeding 32
bits. It reports adapter, driver and limits, compares all 4,941 rays and
points against the CPU and verifies 9,882 color/status pairs over two
tables. Both tables must retain the same hit and point buffers and
bytes. The check measures correctness only.

To exercise the same fixture on an isolated CPU Vulkan driver with
`SHADER_INT64`, run the ignored example test. This test requires a CPU
adapter. The command-line executable always requires the named discrete
adapter. Keep the two results separate in the [handoff](1cm-next-steps.md).

```sh
cargo test --locked -p lithium-render --example cm_hardware_check native_fixture_on_software_vulkan -- --ignored --nocapture --test-threads=1
```
