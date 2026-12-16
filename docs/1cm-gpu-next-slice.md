# Next centimetre GPU slice — source audit and proposed scope

**Historical design plan.** The bounded export, GPU ABI and restricted
compute-query implementation are now described in
[the implementation contract](1cm-gpu-snapshot.md). The findings and
proposed sequence below record the design before implementation and should
not be used as current validation evidence. This plan follows the
[CPU review checkpoint](1cm-review-checkpoint.md). The smallest useful next
deliverable is a bounded immutable snapshot, GPU material lookup and a
dedicated strict ray comparison test. The active legacy renderer can stay
available while these contracts are proved.

## Source findings that determine the design

| Current source | Consequence |
|---|---|
| `cm_tree::Branch` stores an exception mask and a default material | An absent bit inherits that material; copying the bible's proposed presence-mask semantics would misrepresent carved solid regions. |
| `cm_leaf` has six canonical codecs; binary palettes can contain two non-air IDs | A selector bit is not an occupancy bit. Test decode semantics independently before traversal. |
| `TreeSnapshot` holds roots and revision; `RegistryKey` is currently held by `LeafStore` | Snapshot export must deliberately pin registry metadata. A revision alone is not a global snapshot identity. |
| `cm_ray` preserves arbitrary represented binary64 fractions/displacements | Generic conversion to shader `f32` cannot preserve the existing exact input contract. A separate GPU adapter contract is necessary. |
| `tests/gpu_trace.rs` is coupled to `GpuWorld`, legacy test records and `trace.wgsl`; it accepts selected edge-tie differences | Reuse the dispatch/readback pattern, not its world layout or comparison policy. |
| Shader embedding discovers new top-level WGSL files, while parser tests use an explicit entry list | Embedding a shader does not establish that its complete generated source validates. |

## Proposed implementation order

### 1. Bounded core export

Add `crates/lithium-core/src/cm_tree/export.rs`, with a small public surface
re-exported by `cm_tree.rs`. A child module can read the private tree
representation without exposing mutable storage nodes to the renderer.

Export one pinned snapshot and an explicit finite region window. Traverse
region keys and child indices deterministically; preserve unknown roots,
canonical leaf data and nonzero branch defaults. Carry an integer world
anchor, checked local offsets, registry identity and full revision. Associate
the result with the exact source snapshot; do not create a shared cache keyed
only by registry and revision, since separate worlds can have the same pair.

Apply explicit node, child-reference and leaf-byte caps before returning a
complete export. Reject overflow or exhausted caps without publishing a
partial GPU snapshot. Initial complete immutable uploads postpone virtual
pages, slot reuse, incremental publication and fence-based reclamation.

### 2. Declare the GPU ABI

Use a dedicated owner such as `lithium-render/src/cm_gpu.rs`. Keep it
independent of `GpuWorld`, whose pools, indices, clipmap levels, objects and
dirty uploads describe the legacy engine.

A 16-byte branch record remains a candidate, but its metadata must include
the default material and explicitly define the mask as **exceptions**.
Define checked tagged references, root states and payload bounds together.
Keep missing data distinct from uniform air, and retain the complete host
revision with each immutable batch or split it into two words if GPU-visible.
This GPU format is not automatically a save-file format.

For canonical leaves, pack bytes into little-endian `u32` storage words and
check record tags, lengths, palette indices, sparse entries and reference
offsets. Include fixtures for all codecs, two-non-air binary palettes and
solid defaults with air exceptions. Verify split-mask ranks at indices
0, 31, 32 and 63. Mirror layouts with `repr(C)`, `Pod`, size/offset assertions
and explicit Rust/WGSL twin comments. Respect actual device binding limits.

### 3. Add shader composition and headless validation

Proposed shaders: `cm_world.wgsl`, `cm_trace.wgsl`, `cm_trace_test.wgsl`.
Compose them through one shared function with `cm_scale::wgsl_constants()`.
Do not include legacy `common.wgsl`, which carries legacy density, chunk,
level and reference assumptions.

Existing infrastructure to adapt includes:

- `tests/gpu_trace.rs::run_test_rays`: storage buffers, dispatch and readback.
- `src/context.rs::GpuContext::new_headless`: headless device setup.
- `src/passes/mod.rs::storage_entry`: binding-layout pattern.
- `src/shader.rs::{validated, wgsl_module}`: validation scopes and modules.
- `tests/cm_scale_wgsl.rs`: adapter-free Naga validation.

Add an always-on test of the exact composed source with Naga's baseline
capabilities. Update the Metal-check composition path as well:
`scripts/metal_check.py` currently resolves literal shader includes, which
does not supply the generated centimetre prelude by itself.

### 4. Establish a strict bounded GPU ray contract

Start with a separately named test adapter: integer local cells,
quarter-centimetre origin fractions and integer centimetre displacements,
with the same half-open segment and all-axis tie rules as the CPU.
Construct the CPU `ExactRay` from those exact input values.

A candidate test domain is a region-aligned window of at most two 512 cm
roots on each local axis, with segments contained in that window and
displacement components bounded to 1,024 cm. Every candidate crossing plane
must remain within the window; otherwise clip it before using this bound.
Quarter-unit plane-distance numerators and displacement denominators then
fit within 4,096, and their cross-products fit in `u32`. The implementation
must prove and validate the precise bounds, signs, endpoint and window
ownership before relying on that limit. Parallel axes remain explicit.

This restricted adapter can establish exact decoding and traversal parity
without shader-side wide integers. Reject unsupported binary64 inputs;
do not silently round them into this contract. General camera rays need a
later declared floating-input and ambiguity/fallback policy. Passing the
restricted test is not proof of arbitrary camera-ray parity.

### 5. Run GPU comparison, then produce a visible scene

An ignored GPU test such as `tests/gpu_cm_trace.rs` should first read back
material lookups, then compare cell/material/status/entry faces with the CPU.
Cover known air and uniform solid, inside hits, exact ties, negative planes,
exclusive endpoints, region seams, unknown before farther geometry,
bounded-work failure, invalid references and far-world anchor translation.
Only reported distance should use a declared tolerance.

Run GPU work on an exclusive device with adapter/backend/driver/limits
recorded. After the lookup and restricted-ray gates pass, add a visible
centimetre image and then a general camera-ray policy. Persistence, an
interactive world migration and measured production performance remain
separate gates.
