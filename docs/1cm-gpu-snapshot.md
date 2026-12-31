# Centimetre snapshot and bounded GPU queries

The experimental backend can export a pinned `TreeSnapshot`, pack it into
an independent GPU format, upload it and query it with compute shaders.
`lithium_render::cm_gpu` is an explicit consumer of the centimetre tree.
It is separate from the application's active legacy `GpuWorld` and frame
loop. This format is not a save format.

See [the dated checkpoint](1cm-gpu-checkpoint.md) for exact implementation
identity, executed query counts and validation evidence.
The additional [perspective/Q12 contract](1cm-perspective.md) describes
the finer ray format and explicit host-camera quantization.

## Export and ownership

`TreeSnapshot::export(ExportWindow, ExportLimits)` makes a complete owned
copy. The first pass counts roots, branches, child references, leaves and
canonical leaf bytes, checking the caller's independent allowances before
output allocation. The second reserves those measured vector capacities
and copies the records. `try_reserve_exact` makes vector reservation
fallible; individual immutable leaf clones retain the standard allocator's
out-of-memory behavior. These limits describe logical records and bytes,
not total process RSS.

The neutral core records are independent of the GPU ABI. Roots use
x-fast order. Both `export` and `export_shared` reserve a parent's whole
child-reference span before recursion. `export` copies
shared occurrences independently. `export_shared` gives identical
canonical leaves one index, assigned in depth-first first-occurrence
order, and its leaf limits count distinct leaves only. Branches are still
copied per occurrence. `export_compact` also gives identical branch
subtrees one index. It interns children first, so branch indices follow
post-order of first occurrence and a parent branch's index exceeds
its child branch indices. Leaf indices have a separate namespace.
Its limits count distinct branches, their child spans and
distinct leaves, each admitted as it is interned; leaf bytes are cloned
only after the whole window is admitted. The packers and the traversal
follow indices and bound depth by `CM_REGION_DEPTH`, assuming no order,
so all three forms pack without any ABI change; [B03](1cm-b03.md) and
[B04](1cm-b04.md) require identical records from all of them, on
llvmpipe and the RTX 3070 Ti. The compact B03 forest upload is 592,296
bytes against 27,348,952 for shared leaves, with no resolved
difference in trace time.
Unknown roots remain distinct from uniform material zero. Missing branch
mask bits inherit the branch's default material, including nonzero defaults.

The snapshot pins the registry fingerprint at creation. Export, packing
and upload retain that fingerprint, full revision and integer window
anchor. The upload owns its immutable buffer. Later tree edits cannot
change it. Registry plus revision is not a global identity: independent
worlds can reuse both values. There is no shared upload cache or mutable
slot-reuse scheme.

`ExportWindow` requires nonzero region extents, checked local widths and
whole regions inside the supported global cell domain. It rejects partially
valid edge regions. The V1 GPU adapter additionally requires one or two roots
per axis, so each local extent is 512 or 1,024 centimetres. The separate
[native wide V2 query](1cm-b01.md#native-wide-v2-query) admits up to 24
roots per axis on devices with `SHADER_INT64` enabled.

## V1 GPU format

`PackedSnapshot::new(&export, max_words)` checks the total serialized word
allowance and all offset/count conversions. One storage buffer contains
these contiguous sections, without gaps:

| Section | Representation |
|---|---|
| Header | 16 u32 words, 64 bytes |
| Roots | One tagged u32 per region, x-fast, at most eight |
| Branches | Four u32 words per branch, 16 bytes |
| Child references | One tagged u32 per exception child |
| Leaf descriptors | Two u32 words per mixed leaf, 8 bytes |
| Leaf payload | Canonical V1 leaf bytes packed little-endian into u32 words |

The header words are:

| Words | Meaning |
|---|---|
| 0–3 | Magic `0x434d3634`, GPU format version 1, total words, root count |
| 4–6 | Region dimensions X, Y, Z |
| 7–8 | Branch word offset, branch count |
| 9–10 | Child-reference word offset, child-reference count |
| 11–12 | Leaf-descriptor word offset, leaf count |
| 13–14 | Payload word offset, payload word count |
| 15 | Reserved zero |

Roots start at word 16. A branch is
`[first_child, exception_mask_lo, exception_mask_hi, default_material]`.
`first_child` indexes the child-reference section, not the whole buffer.
A leaf descriptor is `[payload_word_offset, byte_length]`, with its offset
relative to the payload section.

The high two reference bits select uniform (0), branch (1), leaf (2) or
unknown (3). A uniform reference has an 8-bit material and all other
payload bits zero. Branch/leaf payloads are 30-bit section indices. Unknown
has payload zero and is valid only as a root. Branch depth is less than
three; leaf depth is exactly three. Uniform references work at every depth.

Header validation checks section contiguity and available capacity before
multiplication or addition. Addressed branches, reference tags, depths,
descriptors, codec lengths, padding, palette order and selectors are checked
before use. Sparse leaf lists receive a complete bounded structural scan so
malformed ordering cannot conceal an entry. The shader accepts structurally
valid leaf records; it does not re-encode them to prove shortest-codec
canonicality or scan unreachable references and unaddressed palette
selectors. Public packing accepts the trusted neutral export rather than
arbitrary uploaded words.

## Exact restricted ray contract

`CmRay::from_exact(window, &ExactRay, work)` performs a checked conversion.
It subtracts the integer global anchor before narrowing the local cell.
It accepts only the following subset and returns an error otherwise:

- The starting cell is strictly inside the exported window.
- Each subcell fraction is exactly 0, 1/4, 1/2 or 3/4 centimetre.
- Each displacement component is an integer between −1,024 and +1,024 cm.
- The displacement vector is nonzero.
- The entire segment is contained in the window. Its excluded endpoint may
  lie on the window boundary.

The interval is `0 <= u < 1`, matching the CPU reference. No unsupported
binary64 ray is rounded into this subset. Perspective inputs use the
separately named Q12 producer and tracer described below.

For local integer cell `c`, quarter fraction `q`, integer displacement `d`
and candidate integer plane `p`, a positive-direction crossing has
`numerator = 4*(p-c)-q` and `denominator = 4*abs(d)`; the negative direction
uses `4*(c-p)+q`. Both terms are at most 4,096. All candidate planes belong
to the at-most-1,024 cm window. Cross-products are therefore at most 2^24
and compare exactly in u32. Parallel axes are excluded from event selection.

The tracer skips known uniform-air cubes. After a skip, bounded integer
binary searches reconstruct ownership on every moving axis. Equal crossing
times advance all tied axes and report all entry faces. Nearly equal times
remain distinct. Negative travel from an exact starting plane owns the
negative-side cell; a stationary axis retains ordinary half-open ownership.
The exclusive endpoint is never sampled. Returned `t_num/t_den` is the
exact segment parameter, not a metre distance.

### Q12 perspective extension

`CmRayQ12` uses exact 1/4096 cm fractions and displacement ticks, while
retaining the same half-open contained-segment, cell, face and status
semantics. `from_exact` rejects values outside that lattice. The explicit
`cm_camera::PerspectiveQ12` producer rounds camera samples once and
returns the matching CPU reference segment plus rounding differences.
It does not silently clip rays to the window.

The distinct `cm_trace_q12_main` entry compares exact products up to
`2^44` for crossing terms up to `2^22`. A device with `SHADER_INT64`
enabled uses native u64 products. Other devices use two u32 words.
Both variants share the
snapshot decoder and 48-byte result layout. They read V1 snapshots;
the two ray types have separate entry points and cannot be interchanged.

`WideSnapshotGpu` composes the same decoder and Q12 traversal with a
V2 window module: header version 2 and at most 24 roots per axis. Its
crossing products reach 9 × 2⁴⁸ and always use native u64 arithmetic.
Each pipeline rejects the other version as `InvalidSnapshot`. The
`WideRayQ12` packet has the `CmRayQ12` layout but a separate Rust type.
See the [B01 bounds and refusals](1cm-b01.md#native-wide-v2-query).
See [the numerical proof, input policy and example](1cm-perspective.md).

## Query API and explicit outcomes

`SnapshotGpu::new(device, &packed)` creates the upload and three pipelines on
an existing caller-owned device. It does not choose a graphics adapter.
`lookup(device, queue, inputs)` returns materials, including known air;
`trace(...)` and `trace_q12(...)` find first non-air geometry using their
respective ray formats. All calls require the same
device/queue association used for creation. `CmRay::lookup` makes a checked
zero-displacement lookup input. Both shader entries validate input fields.

The 48-byte `CmRay`, `CmRayQ12` and `CmHit` have `repr(C)`/`Pod` Rust definitions,
compile-time size/offset checks, and an always-on Naga test comparing the
actual WGSL member offsets. Bindings are snapshot words (read-only), rays
(read-only) and hits (read/write), all in group zero.

| Status | Meaning |
|---|---|
| `Miss` | No non-air cell before the excluded endpoint |
| `Hit` | A material; lookup may return zero, trace may not |
| `Pending` | The query reached an unknown root |
| `Budget` | Root/child probe allowance exhausted |
| `InvalidSnapshot` | Header or addressed geometry violates the GPU format |
| `InvalidRay` | The raw query violates the bounded input contract |

Work counts one root probe and one probe per descended child, including an
implicit default child. A mixed-leaf read needs at most four probes.
Each query has an explicit caller-selected allowance. A work limit never
turns pending geometry or an unfinished ray into a miss. Hits report local
cells, material, exact rational parameter, entry-face signs and consumed
probes. The upload's host metadata supplies the full world association.

## Cost and extension limits

Serialized snapshot bytes are exactly
`64 + 4*roots + 16*branches + 4*child_refs + 8*leaves + leaf_payload_bytes`.
Canonical payload bytes are already four-byte aligned. In addition to the
snapshot storage buffer, a nonempty query of N rays allocates three
48N-byte buffers (input, output and readback), plus the host result vector.
Packing checks the caller's word allowance; dispatch checks actual device
storage-buffer limits and workgroup-count limits before allocating buffers.
Pipeline/compiler/driver allocations are outside these logical byte counts.

Queries synchronously submit and read back. They are intended for validation
and the small offscreen example. No per-frame timing or memory target is
claimed, and this owner is not called by the interactive frame loop. A
production integration needs reusable batch buffers, asynchronous retirement,
frame camera/depth/status integration and measured target-device costs before replacing the
legacy path.

## Validation and reproduction

Always-on workspace tests cover export, packing, adapter rejection and
composed WGSL validation without opening an adapter. The standalone core
foundation includes the export regression tests. The Metal checker composes
the same two modules from the actual Rust scale generator, shared snapshot
decoder and their respective ray shaders.

```sh
scripts/check.sh
rustc --edition=2024 --test scripts/cm_foundation.rs -o /tmp/cm_foundation
/tmp/cm_foundation
cargo install naga-cli --version 30.0.1 --locked
python3 scripts/metal_check.py
```

The ignored `cm_gpu::gpu_tests` select Vulkan only, require a fallback
adapter and check `DeviceType::Cpu` before requesting a device. Their
execution backend is Mesa's software Vulkan driver. Use a known lavapipe
manifest and a private runtime directory when reproducing:

```sh
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json
export VK_ICD_FILENAMES="$VK_DRIVER_FILES"
export XDG_RUNTIME_DIR="$(mktemp -d)"
unset DISPLAY WAYLAND_DISPLAY
cargo test -p lithium-render cm_gpu::gpu_tests -- --ignored --nocapture --test-threads=1
```

The installed manifest's name may be `lvp_icd.json`; use the file actually
provided by the system. Software execution validates compiled shader
behavior on that backend. It does not establish target Windows/RTX
performance or Apple compiler/runtime behavior. The full centimetre engine
migration, persistence, procedural overlays and general frame camera integration
remain separate work.

## Visible compute-query example

With the same software-Vulkan environment, run:

```sh
cargo run --locked -p lithium-render --example cm_snapshot_preview -- /absolute/path/cm_snapshot_preview.png
```

The example validates a deterministic fixture before opening an adapter:
eight known-air roots, a 160 cm cubic frame with three through-windows,
1/2/4 cm wide spindles and a 200 × 200 × 8 cm base. Each spindle is 136 cm
tall and 4 cm deep. CPU checks verify the exact spindle volumes, the
one-centimetre bar's neighboring air cells and an exact ray hit.

Every one of the 480 × 360 pixels gets a checked quarter-origin segment.
All geometry comes from the returned compute hits; host coloring uses the
material, entry faces and cell position. Yellow, red and green identify the
1, 2 and 4 cm spindles. The example fails if a query is pending, exhausted,
invalid, or if any spindle material is absent from the resulting image.
It is an orthographic validation fixture, without the interactive engine's
lighting or general camera integration.

The 11 December 2026 local run on llvmpipe, Mesa 25.0.7 / LLVM 19.1.7,
produced these results:

| Item | Observed result |
|---|---:|
| Image pixels / shader ray queries | 172,800 |
| Root / branch / child-reference records | 8 / 120 / 1,668 |
| Copied leaf occurrences | 756 |
| Packed snapshot bytes | 69,552 |
| Yellow 1 cm / red 2 cm / green 4 cm pixels | 360 / 482 / 602 |
| Maximum consumed probes / per-ray allowance | 247 / 8,192 |
| PNG bytes | 58,825 |

PNG SHA-256:
`9e294412dc439dcee14e8922d0775ad92d4817132f56900479465942eb7ae5f7`.
The generated PNG is a delivered artifact rather than a committed build
output. These are correctness and serialized-size observations from an
optimized development build, not frame-rate or production-memory results.
