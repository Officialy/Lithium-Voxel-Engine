# Bounded storm transport contract

`cm_lightning::CmLightningPass::new` retains the R07 image policy. The opt-in
`new_with_transport` constructor adds flash-driven cloud scattering and voxel
visibility for surface flash. Neither constructor changes the active legacy
renderer, the physical discharge graph, or thunder synthesis.

## Conservative plasma acceleration

Preparation stores one 48-byte `LightningEdgeBounds` per physical edge. Each
bound encloses every refined segment, expanded by the complete four-radius
plasma support and a 1/1024 cm arithmetic guard. The canonical segment order
and per-edge maximum remain unchanged. An edge bound that misses the truncated
camera ray skips its closest-point calculations. If the pixel has no surface
term, the shader skips the edge's entire contiguous segment range.

The R07 surface term has infinite inverse-square support. Its segment terms
remain evaluated in canonical order; the plasma bounds never truncate them.
`lightning_pixel_accelerated` reports actual oracle bound, closest-point, and
surface-term counts. Its image must equal `lightning_pixel` byte for byte.
The constructor still admits the uncullable worst case, pixels times segments.

## Explicit approximation in the transport tier

Transport partitions all physical edges into at most 32 consecutive canonical
bins. Each bin uses the mean of its physical edge endpoint midpoints, rounded
once to local Q12 coordinates. Visual refinement cannot change these centers.
All of the bin's per-edge frame exposures are summed; no edge or distance tail
is silently dropped. This point-emitter approximation can move the apparent
lighting origin within a wide bin. Increase `emitter_bins` within the admitted
budget to reduce that error. It is not the full channel integral.

The finite authored cloud has an ellipsoidal density
`max(0, 1 - length_squared((p-center)/radii))²`. Centers and semiaxes use the
same window-local centimetres as the prepared channel. It is a visual density
field, not a weather-fluid simulation. A bounded grid caches incoming
irradiance. Camera integration uses center-aligned trilinear irradiance, fixed
midpoint steps, Beer–Lambert attenuation and an isotropic single-scattering phase.
Incoming extinction also uses fixed midpoint steps. Surface visibility is
evaluated at the paired surface point; cloud visibility is evaluated at grid
cell centers, so cloud shadows interpolate that grid's spatial approximation;
they are not exact voxel-visibility queries at each camera sample. Trilinear
sampling reads at most eight cache cells per integration step. It clamps to
the nearest center in the outer half-cell and conservatively ORs uncertainty
bits from every corner with nonzero weight. Zero-weight corners cannot add
unrelated uncertainty.

The cloud contributes pulse-driven scattered light to the depth-clipped plasma
image. It does not provide an independently visible unlit cloud, attenuate the
existing background/plasma image, solve multiple scattering, or claim calibrated
radiometry. The exposure scale and cloud gain are authored presentation units.
The same physical per-edge I² pulse exposure drives plasma, surface flash, and
cloud irradiance.

## Exact voxel visibility and uncertainty

Transport composes the production immutable snapshot decoder and exact Q12
traversal. It binds the same immutable `SnapshotGpu` buffer as the primary
material image. It does not float-step voxel occupancy.

A single-face surface query starts one outward signed Q12 tick from its paired
point. The source endpoint is excluded, following the normal half-open segment
contract. A source/start coincidence or an outside start is invalid, not clear.
Known non-air voxels block the emitter. Unknown, exhausted, or invalid queries
add no guessed light. Other known emitters may still contribute.

`transport_status_buffer()` contains one u32 per pixel in row-major order:

| Bit | Meaning |
| --- | --- |
| 1 | A contributing query entered unknown snapshot data. |
| 2 | A contributing query exhausted its bounded trace work. |
| 4 | A contributing query or paired input was invalid. |
| 0 | All contributing queries were resolved, including known blockers. |

Primary status and surface-point outputs remain unchanged. A primary unknown
or exhausted pixel retains its original color. A zero-exposure frame copies
the material bytes exactly and clears transport uncertainty because it asks no
transport queries.

## Retention, invalidation and admission

Construction validates all quality settings before creating GPU resources.
It retains one 16-byte coefficient/status record per possible secondary ray,
one 16-byte resolved record per cloud cell, an RGBA8 result, a u32 status per
pixel, 32 bytes per emitter, 16 bytes per cached bin power, and a 112-byte uniform.
The private R07 owner and
immutable snapshot have their own separately reported allocations.

For `P` pixels, `C` cloud cells, `E` emitters and `W` probes per ray:

```text
secondary rays <= (P + C) * E
trace probes   <= (P + C) * E * W
transport GPU bytes = 16 * ((P + C) * E + C) + 8 * P + 48 * E + 112
```

The configured hard ceilings are 32³ cloud cells, 32 emitters, 128 camera
steps, 32 incoming-extinction steps, 65,536 probes per ray, 2³⁰ total admitted
probes and 256 MiB retained additional transport storage. Actual device storage
and dispatch limits are checked too. Eight trilinear reads per camera step
bound irradiance sampling at 1,024 retained-cell reads per pixel. These are worst-case resource allowances,
not a claim of a particular frame time.

Visibility is retained across exposure-only frames. Those frames reduce all
edge exposures into cached bin powers once, reweight the cloud grid, and
composite the image; they do not retrace shadows. An explicit
camera upload conservatively invalidates both visibility caches. This also
honors the existing recovery contract after a discarded encoder: the next
`write_and_record` regenerates everything. Snapshot, geometry, resize or quality
changes create a new owner. Queue uploads must be submitted before recording
another frame in the same owner. Recording paths perform no application-owned
allocation, CPU visibility tracing, graph solve, readback or wait.

`StormReference` provides the matching CPU image oracle with a caller-supplied
authoritative Q12 trace callback. Fixtures cover real open/blocked voxel paths,
unknown and exhausted statuses, off-channel in-cloud emission, zero identity,
cache replay, baseline culling equality and GPU/CPU parity. The GPU tests are
ignored in ordinary headless runs and require exclusive software Vulkan access.

## Native ray-query acceptance

The separate `cm_rtx_check` example inventories Vulkan adapters or runs a small
procedural-AABB acceptance fixture on an explicitly named discrete GPU:

```sh
cargo run --release --locked -p lithium-render --example cm_rtx_check -- --list
cargo run --release --locked -p lithium-render --example cm_rtx_check -- --adapter "EXACT DISCRETE VULKAN ADAPTER NAME"
```

The execution command requires `EXPERIMENTAL_RAY_QUERY`, builds a two-AABB BLAS
and identity TLAS, executes eight bounded queries, and compares primitive
identity and distance against a CPU binary64 slab oracle. It exercises ordinary
hits, misses, an inside origin, a reversed ray and a shortened segment. Every
ray has a 64-candidate bound; exhausted work fails acceptance. A successful
JSON report has `executed: true`. Inventory uses `executed: false`. Missing,
ambiguous, non-discrete, unsupported, unresolved, or mismatching execution
returns a nonzero exit status. Standard output can be redirected to a report.

This explicitly selected executable is the only new code enabling wgpu's
experimental ray-query token. The regular storm renderer remains the validated
compute implementation. Acceptance proves this small native fixture, not a
production lightning RTX backend, a target frame rate, or hardware parity that
has not actually run. The pinned API's packed AABB layout and experimental
requirements are documented by
[wgpu 30.0.1 BlasAabbGeometry](https://docs.rs/wgpu/30.0.1/wgpu/struct.BlasAabbGeometry.html)
and [ExperimentalFeatures](https://docs.rs/wgpu/30.0.1/wgpu/struct.ExperimentalFeatures.html).
