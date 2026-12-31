# Next bounded centimetre frame slice — source audit

**Historical proposal and source audit.** This followed the
[executed Q12 perspective path](1cm-perspective.md). The bounded query and
diagnostic-image portion now has an
[implementation contract](1cm-gpu-frame.md) and
[execution checkpoint](1cm-frame-checkpoint.md). The audit below preserves
the rationale and acceptance criteria; it is not the current session
handoff, which is [next steps](1cm-next-steps.md).

## Recommendation

Add an isolated, reusable **Q12 trace → GPU diagnostic image** path. Keep
the host's emitted `CmRayQ12` packets as the ray authority. Record tracing
and image conversion into a caller-owned command encoder, then consume the
image on the GPU. Read back only explicit captures or validation results.

This establishes useful frame ownership and repeated-frame behavior
without introducing metre-camera conversion, temporal history, secondary
lighting rays, streaming, or an alternate geometry contract.

## Concrete source seams

| Source and symbol | Existing behavior | Next use |
|---|---|---|
| `src/cm_gpu/dispatch.rs`: `SnapshotGpu::query`, `trace_q12` | Allocates ray/hit/readback buffers and a bind group per call; submits, polls indefinitely, maps, returns `Vec<CmHit>` | Factor an encoder-only path using a persistent bounded query batch; preserve the current blocking helper for validation |
| `src/cm_camera.rs`: `PerspectiveQ12::sample` | Emits one checked packet plus its CPU exact ray and diagnostics | Fill a reused host packet vector; retain full `PerspectiveSample` arrays only in oracle tests/captures |
| `src/passes/primary.rs`: `PrimaryPass::record`, `resize` | Pass owns pipelines/bindings; records into a supplied encoder; rebinds on target replacement | Follow the ownership/recording pattern in a separate small centimetre pass |
| `src/renderer/frame.rs`: `Renderer::draw` | Prepares uploads, creates one encoder, records primary and later passes, submits at frame end | Future integration seam is recording plus the final texture view; the existing world preparation is tied to `World`/`GpuWorld` |
| `src/gbuffer.rs`: `Target`, format constants | Storage/sampled textures; `Target::new` has no `COPY_SRC`, and `with_usage` is private | A small centimetre target can use the same formats without constructing the full legacy G-buffer |
| `src/readback.rs`: `OffscreenTarget::new` | `Rgba8Unorm`, `RENDER_ATTACHMENT | COPY_SRC`; no storage usage | Cannot bind this target directly as a compute output; use a storage image and plain fullscreen copy, or a dedicated storage-capable diagnostic target |
| `src/passes/composite.rs`: `CompositePass::record` | Fullscreen render pass binds world, frame, sky, and legacy G-buffer state | Reuse the fullscreen-triangle pattern, not its world-dependent bind group |
| `src/renderer/access.rs`: `wait_for_frame`, `read_back_rgba` | Frame pacing and explicit blocking capture are separate operations | Keep waiting/capture outside the new pass's ordinary record path |

All paths above are relative to `crates/lithium-render/`.

## Bounded ownership and recording

Introduce a private or narrowly exposed `Q12Batch` associated with one
exact immutable `SnapshotGpu` upload. It owns a reusable input buffer
(`STORAGE | COPY_DST`), hit buffer (`STORAGE`, optionally `COPY_SRC` for
tests), and their bind group. Each buffer needs `48 * capacity` bytes;
ordinary frames do not need the third `48 * N` readback buffer.

A small frame/pass owner additionally holds the diagnostic pipeline,
palette binding, output texture, dimensions, and reused CPU packet vector.
The palette is explicit fixture/display configuration rather than an
implicit interpretation of material IDs through `GpuWorld`.

Suggested internal seam:

```rust
// Names illustrative; ownership and ordering are the acceptance contract.
batch.write_q12(queue, packets)?;
snapshot.record_q12(encoder, &batch, count)?;
diagnostic.record(encoder, &batch, size, &output_view)?;
// Caller submits. Optional present/capture commands can follow conversion.
```

Admission checks happen before a partial update: nonzero size, checked
pixel product and byte product, device storage/texture/dispatch limits,
logical maximum pixels, and `count == width * height <= capacity`.
Creation or explicit growth allocates; equal/smaller accepted sizes reuse
buffers. Texture resize is explicit. Exact active binding sizes, or an
explicit shader count, must prevent stale capacity-tail records from
being interpreted as current queries. The current trace shader bounds by
`arrayLength`, so capacity is not automatically the active count.

Invalidate packets on split-origin, orientation/FOV, dimensions, range,
work allowance, or window changes. A geometry-only snapshot change can
reuse packets but requires tracing again. A palette/display-mode change
requires only image conversion. When all inputs are unchanged, retain the
previous completed GPU image rather than rebuilding identical work; these
are bounded owner-local states, not a process-global snapshot cache.

Record trace and conversion in distinct compute passes in the same
encoder. The hit buffer is storage-write in tracing and storage-read in
conversion; wgpu tracks the transition. Conversion writes every active
pixel, including all failure statuses, so no previous frame survives.

**Submission ordering matters.** With `Queue::write_buffer`, two different
uploads to the same input buffer before submitting either recorded frame
can make both frames see the later upload. For the smallest implementation,
require one prepare/record/submit sequence before the next update, as the
current `Renderer::draw` already does. This still permits queued GPU frames
without a CPU completion wait. Two views recorded before one submission
need distinct owned batches. A broader recorder can instead use bounded
frame slots or encoder-ordered staging copies; that is an explicit later
extension, not a reason to add a blocking poll now.

Keep the exact snapshot upload and its window/registry/revision associated
with the batch. Registry plus revision alone is not a global snapshot ID.
New immutable uploads require a new/rebound query group. Commands must
retain their original bound resources; do not reuse mutable metadata to
describe an older queued capture. A frame receipt can carry the window,
registry, revision, dimensions, packet count, and submission association.

No `MAP_READ`, channel receive, `poll(Wait)`, or result-vector construction
belongs in ordinary recording. A caller requesting PNG or CPU parity can
append an explicit copy and wait after submission, as a separate operation.

## Diagnostic mapping

Keep `CmHit` intact on the GPU. A small `R32Uint` status/flags texture is
useful alongside the color target so machine-readable state is independent
of palette choice. Preserve every entry-face sign in the hit buffer; a
presentation normal must not overwrite those exact flags.

| Result | First image policy | Information preserved |
|---|---|---|
| Hit, exactly one face | Material palette with simple face shading | Exact material/cell, rational time and the unit axis normal |
| Hit, two or three faces | Distinct edge/corner diagnostic marker; if a shaded mode needs one face, use documented X→Y→Z priority | Full multi-face signs remain in `CmHit`; a normalized sum would be a chosen bevel-like display normal, not a unique geometry normal |
| Hit at origin, no face | Unlit material with an initial-hit marker; never normalize zero | Time zero, material/cell, and the absence of an entry face |
| Miss | Fixed background representing an empty finite segment | Does not establish that everything beyond the segment is sky |
| Pending | Amber hatch, distinct from miss | Unknown region through current local cell plus retained integer window anchor |
| Budget | Magenta hatch or an explicit probe-budget diagnostic | Consumed probes and unresolved status; no fabricated hit or background |
| Invalid snapshot / invalid ray | Separate conspicuous error patterns | Their distinct raw status words |

For a distance diagnostic, convert **the quantized displacement** to
metres and use `length(d_q12 / (4096 * 100)) * (t_num / t_den)` in display
float arithmetic. Rational time and exact cell ownership remain in
`CmHit`; the depth is explicitly approximate. Prefer integer palette and
pattern decisions for byte-stable diagnostic tests. Do not introduce a
physical lighting or material-model claim for this image.

## Why directly filling the legacy G-buffer is a larger step

`gbuffer.rs` requires metre distance (`R32Float`), an octahedrally encoded
unit normal plus material/LOD (`Rgba16Uint`), motion, and albedo. Its sky
convention uses `SKY_LEVEL = 0xffff` and a large depth sentinel. There is no
equivalent pending/budget status channel.

More significantly, `lighting.wgsl` (`load_surface`), `shade.wgsl`,
`denoise.wgsl`, and `ao.wgsl` reconstruct positions using
`frame.wgsl::camera_ray_dir * depth`. That direction is generated again
from inverse projection and is not the host Q12 packet's exact direction.
Simply writing a centimetre hit's distance into the existing texture does
not make the reconstructed point authoritative. The consumers also use
legacy `GpuWorld` material/LOD and secondary-trace bindings.

The smallest frame slice should therefore stop at a diagnostic image and
explicit status texture. A later G-buffer adapter needs a shared direction
or surface-position contract, a registry/material bridge, and a declared
policy for multi-face/initial/unavailable data before enabling temporal or
lighting consumers.

## Acceptance tests for this slice

1. **Semantic preservation:** existing packet/CPU exact parity and all
   Q12 boundary fixtures remain unchanged; check the hit buffer before
   presentation conversion in the explicit test readback path.
2. **GPU image coverage:** a tiny fixture produces each status plus single,
   multi-face, and initial hits. Compare every diagnostic pixel/status to a
   host mapping of the same `CmHit` records. Check odd image dimensions and
   sizes not divisible by 64 to catch tail/row mistakes.
3. **No stale frames:** render two distinct camera packet batches and two
   immutable revisions through reused capacity; verify images and receipts
   match the intended source. A larger frame followed by a smaller one must
   not process or display capacity-tail records.
4. **Resource reuse:** after creation, repeated fixed-size frames preserve
   application-owned buffer/pipeline allocations. Test explicit growth,
   rejected limits, and recovery without substituting partial output.
5. **Queue ordering:** encode trace → image → optional fullscreen present in
   one submission. Test two views in one submission with separate batches;
   keep the single-batch one-update-per-submit rule explicit. No ordinary
   method blocks for readback.
6. **Snapshot lifetime:** replace/drop the caller's CPU world and prepare a
   later upload while an earlier frame is queued; each retained frame uses
   its original immutable upload and metadata.
7. **Compatibility:** default capability WGSL validation, Metal translation,
   forced software-Vulkan execution with CPU adapter verification, existing
   perspective/orthographic captures, and the usual workspace gate. No
   hardware performance claim follows from those checks.

This design audit alone is not execution evidence. Use the linked current
contract and checkpoint for the implemented ownership APIs, image pass
and actual acceptance results. Main-loop integration and target-device
performance remain separate work.
