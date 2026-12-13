> Frozen R0.2 design baseline. Proposed features and budgets in this document are not an implementation status report. See [the implemented CPU reference](../systems/atmosphere.md) and [the development handoff](../atmosphere-next-steps.md) for current behaviour and executed checks.

# Lithium Atmosphere

## R0.2 - Rust, Vulkan, detailed lightning and voxel-engine integration specification

**Prepared for:** Max\
**Date:** 13 December 2026\
**Status:** Proposed architecture and implementation specification. No new renderer has been implemented or benchmarked in this work.\
**Primary target:** Lithium's native Rust/WGSL/wgpu Vulkan renderer; RTX 3070 Ti 8 GB as the first hardware benchmark target.\
**Reference checkpoints:** Cloud Lab `f248776f42401642afb877dee238faee870b957b`; triggered-discharge `b04e70417bec5c4b629eb5e10832926af8b75baf`; Lithium `hard-fork/1cm-foundation` at `c38ec36b8f32078ee82e1ad33dc029f223a90de4`.
**Revision scope:** R0.2 preserves the R0.1 atmosphere architecture and adds a detailed electrical branching, intracloud illumination and procedural thunder specification, revised storm budgets and audio integration gates.

## 1. Design decision

Build an independently authored atmosphere and weather subsystem that adds continuous volumetric clouds, coherent sky lighting, local fog and weather interactions to Lithium. Use Rust for ownership, scheduling, configuration and engine integration; use WGSL compute on the existing Vulkan backend for density generation, volume integration and reconstruction. Reuse Lithium's existing hardware ray-query infrastructure for selected solid-world visibility queries.

The intended improvement is a world-integrated environment: cloud shadows darken voxel terrain; terrain and buildings shadow fog; weather affects exposed surfaces; flying into a cloud preserves its shape and lighting; local steam, smoke and lightning share the same transport conventions. A standalone laboratory uses the same renderer with a small host. Detailed lightning uses a persistent discharge graph and shared pulse timeline so branching, cloud glow, voxel lighting and spatial thunder remain coherent.

A new ash renderer is not a prerequisite. The inspected engine already uses wgpu 30.0.1 with Vulkan and experimental ray queries. Its automatic trace-backend policy currently selects compute, including on NVIDIA/Vulkan, because earlier source-reported measurements did not justify general RT use. This proposal preserves profiling as the selection criterion. Those historical comments are not measurements of this proposed system or Max's GPU. [S03, S04, S12]

### Non-negotiable requirements

- Original code, assets, cloud recipes, lightning presets and audio kernels; no Cloud Lab or triggered-discharge implementation or data imported.
- One engine-owned device and submission path; direct GPU resources rather than a copied display image.
- Linear HDR radiance and transmittance outputs; exposure and tone mapping remain engine operations.
- Atmosphere resolution is independent of the authoritative 1 cm solid geometry.
- Correct coordinate conversion, resource revisions and explicit unavailable-world states.
- Compute rendering remains complete; optional RT accelerates or improves particular visibility workloads.
- All memory and performance numbers below are engineering targets or allocation arithmetic, not achieved results.

## 2. Reference scope and licensing

Cloud Lab's inspected tree contains no LICENSE file, its package metadata has no license field, and GitHub reports no recognized license. Its documentation contains usage/copy instructions, but no standard license grant was found. This specification therefore treats the project as having no general reuse permission established. GitHub explains that default copyright applies without a license, with limited public viewing/forking rights through GitHub itself. [S01, S02, S11]

The inspection was limited to repository metadata, file listings, package metadata and the two READMEs. Cloud Lab's shader/module implementation and noise data were not used to construct this design. It serves as a documented feature reference. This is an original-design workflow, not a claim that a formal legal clean-room certification has been performed.

Lithium's manifest declares Apache-2.0 and its NOTICE identifies existing attribution obligations. Apache-2.0 is the recommended license for new subsystem code to fit the host project. Preserve existing notices and review the licenses of any separately incorporated libraries, noise assets or datasets. Published research is a source of methods; it is not automatic permission to copy its accompanying implementation or assets. [S03, S10]

## 3. What the new system improves

Cloud Lab documents a browser renderer with seeded forms, wind deformation, cached volumetric lighting, view marching and temporal accumulation. Its integration output is an opaque, already tone-mapped canvas image. It explicitly describes animated density without a fluid solver. These are documented properties, not findings from executing its demo. [S01, S02]

| Area | Cloud Lab's documented integration | Lithium Atmosphere requirement |
| --- | --- | --- |
| Host | WebGL 2 canvas owned by the renderer | Rust library sharing Lithium's device, encoders and resource budget |
| Output | Display image including sky and lens processing | Scene-linear radiance, RGB transmittance and reconstruction metadata |
| World relationship | Background-image integration | Geometry depth, cloud shadows, local-light visibility and weather exposure |
| Spatial scope | Authored formations and extended layers | Weather fields, distant decks and local 3D cloud regions |
| Motion | Animated coordinate deformation | Shared wind, replayable weather events and optional local simulation |
| Debugging | Density/light inspection views | Integration diagnostics, unavailable-data masks, cache age and cost attribution |

The new project should retain both continuous and cubic cloud styles. The existing Lithium cloud renderer deliberately uses cubic cells and already provides multilevel windows and cloud-shadow integration. Continuous density is a new visual mode, not a reason to remove the existing aesthetic. [S05]

## 4. Verified Lithium starting point

The inspected branch is already a substantial renderer. Its active legacy path contains atmospheric lookup tables, cloud fields and shadows, froxel fog, smoke, HDR buffers and optional ray queries. Its frame sequence updates sky/cloud fields before primary visibility and performs fog/cloud/smoke work before exposure and final composition. [S04-S06]

The new centimetre path remains separate. Its current GPU query window accepts one or two complete 512 cm roots per axis, so its maximum span is 10.24 m on each axis. It emits exact bounded query results and diagnostic textures, not the complete production surface interface. [S07-S09]

| Existing component | Reuse or required adaptation |
| --- | --- |
| `GpuContext` and current wgpu device | Reuse ownership, capability negotiation and submission |
| Sky/cloud/fog/smoke pass scheduling | Preserve working integration seams; define one owner for overlapping extinction |
| `accel.rs` and ray-query shader path | Reuse as an optional visibility backend; add centimetre snapshot and revision adapters |
| Existing cubic cloud pass | Retain selectable legacy/cubic mode and comparative fixtures |
| HDR/depth/normal/material/motion buffers | Reuse conventions for the legacy path; add a deliberate centimetre bridge |
| `SnapshotGpu`, `Q12Batch`, `CmHit` | Preserve exact finite-query semantics and source identity |
| `CmDiagnostic` | Keep diagnostic purpose; do not reinterpret its RGBA8 output as production lighting |

### Three integration blockers

**Surface reconstruction:** `CmHit.t_num/t_den` is a dimensionless fraction of the submitted segment. It is not metres. Legacy consumers reconstruct position from a separately generated inverse-projection ray; the centimetre query uses a quantized Q12 ray. A depth write alone cannot make these contracts agree. [S08, S09]

**World reach:** a miss within the current bounded segment says nothing about distant terrain or roofs outside it. Kilometre-range atmosphere visibility needs a broader streaming/multiscale query service. The current exact fixture is useful for correctness tests, not a world-scale occlusion provider.

**Availability and freshness:** Pending, Budget and invalid results require explicit policies. The existing legacy AS permits a rebuild backlog that can miss newly appeared geometry. New weather visibility must use revision-matched geometry, a dirty-region fallback or an explicit unavailable result. [S06-S09]

## 5. Product scope and release levels

### First integrated release

Deliver dynamic sky and aerial perspective, continuous cumulus/stratus/storm shapes, independently authored noise, fly-through support, cloud-to-terrain shadows, terrain-to-fog shadows, temporal reconstruction, quality controls, a laboratory viewer and a working surface/visibility adapter. Include deterministic weather parameters and a small set of replayable transitions.

The first legacy-renderer demonstration may use the existing surface interface. Completion of that demonstration does not count as completion of centimetre integration.

### Subsequent environment release

Add local 3D storm volumes, rain/snow, roof-aware effects, wetness/snow state, localized smoke/steam, cloud-aware reflections and weather-driven ambience. Start with one-way visual coupling to simulation systems.

### Detailed storm release

Detailed electrical branching, intracloud lightning and distributed procedural thunder are required storm features, specified in Section 16. Develop their laboratory slices alongside the first cloud integration. Ship them with measured resource limits and the centimetre/audio adapters; they are a dedicated workstream, not a single cosmetic one-shot effect.

### Research extensions

Bounded moist-fluid simulation, volumetric reservoir sampling, a progressive reference path tracer and specialized native Vulkan extensions remain separate experiments with individual acceptance gates. Full-world meteorology, a complete engine rewrite and guaranteed real-time multi-bounce volumetric path tracing are outside the initial scope.

## 6. Coordinates, units and world origin

Use metres, seconds, metres per second and inverse metres at the environment interface. Preserve authoritative geometry as integer centimetres. Carry an integer world anchor plus a local floating offset; subtract anchors before converting to GPU float coordinates. The transform between geometry centimetres and environment metres is explicit and versioned.

Each frame records camera origin, geometry origin, weather-map origin, clipmap origins and an origin epoch. Either transform valid histories into the new frame or invalidate them when origins change. Do not assume the legacy AS rebase threshold is sufficiently precise for centimetre geometry; determine it from a centimetre error budget and hardware tests.

Stable world-anchored noise uses integer tile identities and bounded local coordinates. Avoid evaluating procedural noise from huge absolute f32 positions. Large-time animation similarly uses integer weather ticks plus a bounded fractional phase, rather than an indefinitely growing f32 time.

A cloud sample need not be 1 cm wide to interact correctly with a 1 cm roof. Geometry determines visibility; the participating medium has its own spatial bandwidth. For scale, a 1 km cube sampled every centimetre contains 10^15 cells and needs 2 petabytes for one two-byte channel. This arithmetic rules out dense centimetre atmosphere storage.

### World-shape contract

Lithium's local voxel coordinates do not establish a spherical planet. The initial mode is a local flat-world environment with a configurable reference altitude and an explicitly visual atmospheric curvature model. Do not silently bend terrain, change gravity or reinterpret world coordinates. A true spherical-world adapter can be added later with its own position/up-vector/weather mapping.

## 7. Density and weather representations

Use three cooperating representations. Their overlap rules are part of the data contract, so a cloud represented in two caches is sampled once.

| Representation | Suggested starting scale | Contents and role |
| --- | --- | --- |
| Weather control fields | Roughly 128-512 m control spacing | Coverage, cloud type, layer altitude, wind, precipitation potential and storm identifiers |
| Distant procedural layers | Tens of kilometres and beyond | Weather-controlled density evaluated during marching, with distance-dependent detail |
| Near cloud density clipmaps | Three 128-cubed levels at 8/32/128 m spacing | 1.024/4.096/16.384 km spans; cached bulk density around the view |
| Local effect volumes | Bounded sparse regions, initially 0.25-4 m samples | Steam, smoke, valley mist and authored localized phenomena |
| Procedural detail | View-dependent, bounded noise bands | Small-scale cloud erosion without a dense fine-resolution volume |

These are proposed starting settings. They must be tuned against actual camera speed, cloud altitude and the engine's visibility range. A cloud high above a ground-level camera may be represented by a coarser clipmap or a distant layer; near levels become useful during approach and flight.

### Field construction

Separate broad shape, density and optical properties. Broad shapes can use analytic fields, authored control curves and sparse density assets. Coverage/type fields choose height profiles, erosion strength, directional structure and wind response. Independent tileable noise provides detail. Stable seeds belong to world weather tiles and storm IDs, not camera location.

Store normalized density or extinction with a documented conversion. Keep temperature, humidity and condensed water separate if physical simulation is enabled. A visual density warp does not imply conservation of water or a meteorological simulation.

### Residency and update rules

- Clipmaps scroll by integer cells and update only newly exposed slabs plus dirty regions.
- Boundary halos include the maximum filter footprint and procedural deformation reach.
- Sample one selected level per position, or blend coefficients with weights summing to one. Do not add overlapping levels as separate media.
- Recenter/refill work has an explicit byte and dispatch budget. A large teleport initially uses a valid distant representation while near data fills.
- Every cache records generation, field revision, lighting revision and age. Old values are usable only under a declared approximation policy.
- Dense 3D textures are the initial implementation. Sparse brick pools are introduced only where occupancy and measured cost justify their complexity; they do not require Vulkan sparse-image residency.

### Empty-space acceleration

Start with conservative occupancy/max-extinction bounds and ordered compute traversal. A zero bound must mean that the entire filtered, warped sampling support is empty. A maximum of a few point samples is not a bound on arbitrary procedural noise.

If final detail only removes density from a nonnegative base field, that base can provide an upper bound, subject to reconstruction/filtering. If detail adds density or displaces support, include its amplitude/displacement envelope. Invalid or unknown bounds cause sampling, not skipping. SDF acceleration is a later option requiring conservative distance under animation and filtering. Guerrilla's published Nubis work is useful research context for immersive clouds and acceleration, not a preset to copy. [S15]

The encoding of a bound must also be conservative. Ordinary half-float rounding can lower a maximum or turn a tiny positive value into zero. Use upward-conservative quantization, a separate nonzero-occupancy flag, or a wider bound with a documented numerical allowance. Filtering and coordinate conversion are included in this guarantee. Zero means proven empty, not too small to survive the chosen encoding.

## 8. Volume transport and atmosphere composition

The renderer exposes a transport pair for each non-overlapping ray interval: in-scattered/emitted radiance `L` and transmittance `T`. For neutral cloud extinction, a scalar may be used internally; the combined atmosphere contract uses RGB transmittance.

For a constant-coefficient step of length `ds`, extinction `sigma_t` and source term `j`:

`j` is radiance added per metre: scattering coefficient times incident illumination and phase, plus emission per metre. RGB operations and zero-extinction limits apply componentwise.

```text
T_step = exp(-sigma_t * ds)
L_step = (j / sigma_t) * (1 - T_step)
L_accum += T_accum * L_step
T_accum *= T_step
```

Use the continuous limit `L_step = j * ds` when extinction approaches zero. Perform accumulation in f32 even when caches use half precision. This step is exact for locally constant coefficients; heterogeneous marching remains an approximation. Exponential transmittance and interval composition follow standard volume transport. [S16, S17]

For front interval A and back interval B:

```text
L_AB = L_A + T_A * L_B
T_AB = T_A * T_B
scene_HDR = L_medium + T_medium * surface_HDR
```

This composition is valid for ordered non-overlapping intervals. For overlapping fog, cloud, smoke and clear atmosphere, combine their local extinction and source contributions before integration, or use an explicit approximation with a measured error. Independent arbitrary alpha layers are insufficient.

### View integration requirements

1. Obtain a valid surface distance or a bounded visibility domain.
2. Intersect relevant cloud/effect regions and atmosphere limits.
3. Traverse ordered intervals, skipping only proven-empty regions.
4. Integrate local extinction, sun/moon scattering, sky fill and emission.
5. Use adaptive step sizes constrained by optical depth and representation scale.
6. Terminate when the residual contribution is below the selected error budget; a simple transmittance threshold needs special handling for bright lightning/emission behind dense media.
7. Output radiance/transmittance and history metadata before tone mapping.

Primary rays end at opaque geometry. Transparent water/glass requires interval-aware composition with the engine's transparency path; it cannot be represented by an opaque depth stop alone. Near media should expose integration to arbitrary segment endpoints for transparent surfaces and selected reflection rays. A distant cloud/sky environment approximation remains available for cheap secondary rays, with its limitations declared.

## 9. Sky, multiple scattering and lighting caches

Extend the existing sky system using a low-dimensional LUT approach: atmospheric transmittance, an approximate multiple-scattering contribution, per-view sky radiance and aerial perspective. Hillaire's published technique is a suitable independent implementation reference for dynamic atmospheric parameters and ground-to-space views. Existing Lithium LUTs should be audited and reused where their units and assumptions match. [S06, S14]

Use a normalized, documented phase model for cloud single scattering. Keep artistic controls on physically meaningful parameters or clearly separate appearance multipliers. A two-lobe approximation may be offered, but it must have normalized weights and bounded parameters. Cloud multiple scattering uses an explicitly approximate local/low-frequency lighting cache; compare it with a slower reference before assigning physical-accuracy claims.

### Shared light products

- **Sun optical depth/transmittance:** shared by cloud rendering and voxel surface shading.
- **Ambient cloud illumination:** directional or low-order representation that dims skylight beneath thick layers without making all cloud interiors black.
- **Geometry visibility:** compute/RQ results injected at selected lighting samples or froxels.
- **Local lights:** bounded lists for lightning, lamps and emissive objects, with culling and stable IDs.

Cache view-independent incident illumination and optical depth; evaluate the scattering phase for the current view direction. The initial RGBA16F lighting allocation assumes RGB approximately isotropic incident illumination plus one scalar cloud sun optical depth, with geometry visibility/validity in separate bounded metadata. Higher-order directional lighting needs additional storage and a revised budget. Do not cache view-dependent outgoing colour as though it were valid for every camera direction.

Exact visibility queries alone do not prevent leaks introduced by low-resolution interpolation. Mark occlusion discontinuities, refine near thin geometry or conservatively bound visibility, and reject temporal/spatial filter taps across incompatible occlusion regions. Validate the rendered fog beneath a 1 cm roof as well as the underlying ray query. Geometry edits invalidate affected light-cache footprints and their histories.

A ground-projected 2D cloud-shadow map is appropriate for distant decks and ground receivers. It cannot answer the remaining optical depth from every point inside a cloud. Inside-cloud views use altitude-aware/3D light data or a bounded march toward the light. Update lighting immediately or invalidate affected history when sun direction, density, geometry or emissive events change beyond the cache tolerance.

The clear-air LUT is not composited twice. Clear intervals may use LUT-derived segment transport; cloud/fog intervals include the relevant atmosphere coefficients/source terms in the same integration contract. The final image receives exposure, bloom and tone mapping once.

## 10. Vulkan and RTX feature strategy

The first production backend is Lithium's existing native wgpu Vulkan path. WGSL remains the shader language. Pin the toolchain and validate the exact version in CI. wgpu 30.0.1 documents Vulkan-only experimental ray queries; availability must be checked on the enabled device, not inferred from the GPU name or the mere presence of Vulkan. [S03, S12]

| Capability tier | Role | Selection policy |
| --- | --- | --- |
| Compute baseline | Complete atmosphere/cloud/fog rendering | Always available on supported engine devices |
| Vulkan ray queries | Solid-world visibility for chosen lighting workloads | Explicit capability + successful validation + measured value |
| Ray-tracing pipelines | Optional progressive/reference or research renderer | Separate project gate; unnecessary for inline ray queries |
| Native extension bridge | A capability not exposed by the pinned wgpu version | Narrow, audited HAL/ash ownership boundary |
| Vendor reconstruction | Reuse existing supported DLSS integration | Optional engine setting; does not replace volume-specific history |

At native Vulkan level, ray queries use `VK_KHR_ray_query` and acceleration structures, with their required dependencies and enabled features. A direct Vulkan 1.2+ implementation needs the AS/deferred-host-operations extension path and `bufferDeviceAddress`, `accelerationStructure`, and `rayQuery` features. Ray-tracing pipelines add a separate capability. Let wgpu negotiate this in the normal implementation; a Vulkan version number alone is not an RT guarantee. [S13, S18]

### Where hardware RT helps

Use the shared scene AS to answer whether mountains, buildings or objects block selected lighting paths. Good initial cases are sun shafts in fog, lamps in smoke, lightning visibility and sky-probe updates. Evaluate these in a lighting cache, not at every density sample. Cloud self-shadowing and density integration remain compute tasks.

Reuse the engine's brick/chunk representation. Hardware traversal returns a candidate region; shader traversal resolves actual voxel occupancy. Do not allocate one AS primitive per centimetre voxel. The existing legacy architecture already follows a brick-AABB approach, but its centimetre adapter still needs to be written. [S06]

### Required AABB and freshness semantics

An AABB candidate may be a conservative false positive. Intersect the actual region bounds, traverse the valid voxel interval, and report a generated hit only for actual occupied geometry. Candidate order is not guaranteed front to back, so never accumulate cloud transparency in hardware candidate order. Terminate early only when the requested query is any confirmed occluder; a nearest-blocker query must retain nearest-hit semantics. [S18]

If occupancy changes inside permanently included brick bounds, the AS may remain structurally valid while voxel data changes. If empty bricks were omitted, newly occupied regions require AS insertion/rebuild. Retain a dirty-region map until the AS and geometry revisions agree. Query dirty regions through compute or return Unknown; do not let a newly placed roof leak sunlight or rain until the build catches up.

The fallback tests every dirty region intersecting the requested interval, including additions absent from the old AS. Validate or ignore stale candidates for deleted/moved geometry and recycled identities. Combine clean-AS and current compute hits by the request's semantics: any confirmed blocker for occlusion, the minimum valid distance for nearest hit. KnownVisible is forbidden while relevant dirty or unavailable intervals remain unresolved; a nearest hit also remains unresolved if unknown geometry could precede it.

### Native escape hatch and synchronization

Any HAL/ash path uses the same underlying device and documented lifetimes. It must handle image layout tracking, access visibility, queue ownership and deferred destruction explicitly. A compute shader executing a ray query is synchronized at the compute shader stage, not automatically at a ray-tracing-pipeline stage. Start on the current queue; introduce asynchronous compute only after contention and overlap measurements justify it. [S13, S19]

Descriptor indexing, subgroup operations, indirect active-tile dispatch and half-precision storage are useful optimization candidates. Mesh shaders, shader execution reordering, opacity micromaps and neural shader features are not initial requirements for this participating-medium problem.

## 11. Rust package and ownership boundaries

Use one reusable library and a thin engine adapter. Proposed paths are design targets, not files created by this work.

| Proposed location | Responsibility |
| --- | --- |
| `crates/lithium-atmosphere/src/config.rs` | Versioned validated parameters, styles and quality profiles |
| `crates/lithium-atmosphere/src/weather.rs` | Renderer-facing weather snapshots and procedural field evaluation |
| `crates/lithium-atmosphere/src/transport.rs` | Shared transport conventions and CPU reference helpers |
| `crates/lithium-atmosphere/src/lightning/` | Field/graph generation, pulse evaluation, visual refinement and compact source descriptors |
| `crates/lithium-core/src/weather/lightning.rs` | Proposed authoritative event/impact contract; placement follows actual core module ownership |
| `crates/lithium-audio/src/thunder/` | Source clustering, propagation plans, sample scheduling and lifecycle |
| `crates/lithium-audio/src/voices/thunder.rs` | Bounded procedural thunder voice within the existing mixer |
| `crates/lithium-atmosphere/src/gpu/` | Field, lighting, view and reconstruction passes |
| `crates/lithium-atmosphere/shaders/` | Original WGSL density/transport/cache shaders |
| `crates/lithium-render/src/passes/atmosphere/` | Frame scheduling, shared resources and legacy environment replacement |
| `crates/lithium-render/src/cm_gpu/surface.rs` | Proposed centimetre surface adapter |
| `examples/atmosphere_lab.rs` | Minimal host with the same library and deterministic camera paths |

Existing engine weather/clock systems remain authoritative. The new weather module is an exchange/evaluation layer and must not create a second competing simulation clock. Backend-neutral data types can be extracted later if useful; avoid premature abstractions for unimplemented APIs.

### Ownership contract

The engine owns device, queues, swapchain, frame pacing, geometry snapshots, scene AS, scene buffers and total memory policy. The atmosphere library owns its density/light caches, lightning working pool, pipelines and per-view history through the engine-approved budget. Simulation owns accepted event/impact records; the audio engine owns delayed acoustic plans and callback resources. It records work into caller-owned encoders and does not submit, wait, read back or allocate large resources during the ordinary recording path.

Reallocation occurs through explicit resize/quality/residency operations. Old resources remain alive until queued GPU use completes. A recording receipt means commands were encoded, not that their results are ready on CPU. Different views, reflection captures and future stereo eyes need separate history identities.

### Proposed API shape

```rust
// Interface sketch, not compiled implementation.
pub fn prepare(&mut self, frame: &EnvironmentFrame,
               budget: &EnvironmentBudget) -> PreparePlan;

pub fn record_fields(&mut self, encoder: &mut CommandEncoder,
                     inputs: &FieldInputs) -> LightingViews;

pub fn record_view(&mut self, encoder: &mut CommandEncoder,
                   inputs: &SceneViewInputs) -> MediumViews;

pub fn invalidate(&mut self, reason: HistoryInvalidation);
pub fn statistics(&self) -> EnvironmentStats;
```

`LightingViews` supplies cloud transmittance and environment illumination to surface shading. `MediumViews` supplies integrated radiance/transmittance and reconstruction metadata. `SceneViewInputs` includes explicit colour, depth, ray, availability, motion, material and geometry-revision contracts. It must not accept an untyped bag of texture handles.

## 12. Centimetre surface and visibility contracts

### Surface adapter

For a valid Q12 hit, the display distance is derived from the submitted quantized segment:

```text
u = t_num / t_den
D_m = displacement_q12 / (4096 * 100)
P_hit_m = ray_origin_m + u * D_m
distance_from_ray_origin_m = length(D_m) * u
P_camera_relative_m = P_hit_m - camera_origin_m
```

Perform these operations after subtracting integer anchors, in bounded local coordinates. The segment distance is a camera distance only when the submitted ray origin equals the camera origin, as in the current perspective packet path. Other views or arbitrary packets must carry their own origin explicitly. Media consumers share the submitted ray origin/direction or use the derived position with a documented ray transform.

This conversion is approximate float display geometry; `CmHit` retains exact ownership/query data. Derive position from the original quantized ray or provide a direction that all consumers share. Do not combine this distance with an independently reconstructed camera ray. [S08, S09]

Recommended first bridge: expose explicit camera-relative surface positions derived from Q12 packets, with metre distance as a separate convenience. Migrate relevant lighting, denoising and medium consumers to that position source. Benchmark the additional bandwidth against a later common-direction reconstruction path.

| Frame input | Required convention |
| --- | --- |
| Surface position | Camera/anchor-relative metres derived from the traced ray |
| Surface distance | Metres along its normalized direction; valid only with an appropriate status |
| Normal | Documented handling of initial-inside hits and multiple entry faces |
| Material | Snapshot registry identity and a stable mapping to the lighting palette |
| Motion | Current UV minus previous UV; previous geometry/object pose and camera origins available |
| Surface HDR | Linear radiance in the engine's exposure convention |
| Availability | Hit, known finite clear interval, Pending, Budget, invalid and declared sky/domain termination |
| Identity | World/snapshot, geometry revision, material revision and origin epoch |

The existing production G-buffer has metre-distance R32Float, integer normal/material encoding, RGBA32Float motion and RGBA16Float scene HDR. Its current sky sentinel cannot represent all centimetre availability states, so add an explicit channel rather than overloading that sentinel. [S09]

### Wider visibility service

Define two services behind the same logical request: exact/authoritative geometry queries for gameplay, and explicitly approximate rendering visibility. Requests specify origin, normalized direction, finite interval in metres, purpose, geometry revision and permitted approximation tier.

Results distinguish KnownVisible, Occluded, Unknown and BudgetExceeded; include the interval actually covered and the revision used. Nearby roof/wall correctness can use exact centimetre traversal; distant terrain may use a conservative hierarchical representation. The current bounded GPU tracer remains a fixture/reference backend until broader residency exists.

Pending or budget-exhausted rendering may keep a valid history briefly, use conservative occlusion, or display a diagnostic fallback. Gameplay queries defer the affected update. None of these states is silently converted into an empty world. Hardware RT results are approximate rendering results unless separately proven to satisfy an authoritative query contract.

## 13. Frame scheduling and pass dependencies

The host schedules fields and shadows before surface lighting, then view-dependent media after primary visibility. The existing frame pipeline already provides these seams; the adapter should use them. [S05, S06]

| Order | Pass | Important dependency/output |
| --- | --- | --- |
| 1 | Publish environment and geometry snapshots | Stable weather time, scene revision and origin epoch |
| 2 | Update density/occupancy and sky LUTs | Budgeted dirty work; conservative validity metadata |
| 3 | Update cloud illumination and sun transmittance | Ready for surface lighting; selected geometry visibility |
| 4 | Primary geometry and surface bridge | Position, distance, material, normal, motion and availability |
| 5 | Surface lighting | Shared atmosphere/cloud illumination; linear HDR surface |
| 6 | Near/far medium integration | Clip at valid surfaces; combine overlapping media once |
| 7 | Cloud reconstruction and HDR composition | Use cloud motion/confidence; preserve radiance/transmittance |
| 8 | Engine temporal/upscale/post process | Declared media handling; one exposure/tone-map chain |
| 9 | Submit and retire resources | Engine-owned completion and lifetime tracking |

Avoid enabling old fog/cloud extinction and the replacement system for the same interval simultaneously. Migration uses explicit Legacy, Continuous and Cubic-compatible modes with mutually defined ownership. These modes can share caches but cannot double-apply opacity.

The sky/background and transparent surfaces participate in the same scene exposure convention. Reflection captures use their own origins, near/far range and history policy. Offline captures use a fixed weather tick and sample sequence for repeatability.

## 14. Temporal reconstruction and upscaling

Clouds have a distribution of density along a ray, not one reliable surface. Their motion is not the same as opaque-object motion. Store radiance, RGB transmittance, first significant-opacity distance, extinction-weighted distance, depth spread or confidence, wind-derived motion and relevant field/light generations.

Reproject using both camera motion and cloud advection. Reject or reduce history when visibility changes, a new clipmap slab appears, quality changes, the origin shifts, weather jumps, the sun changes abruptly or lightning fires. Exposure changes require rescaling pre-exposed history if that convention is used. Keep fast flash lighting in a separately versioned contribution: update affected regions immediately, shorten/reject their flash history and clear it promptly, while preserving valid slowly changing base-cloud history.

Neighbourhood clamping and variance checks limit stale colour, but cannot repair a wrong motion model. For multiple cloud layers or fast flight, reduce history reliance and allocate more current-frame samples. Keep a current-frame-only mode for diagnosis and quality comparisons.

Define the handoff to the engine's TAA/FSR/DLSS path explicitly. Prefer volume reconstruction to engine internal resolution, then provide the supported reactive/composition/confidence handling to the main reconstruction stage. Never replace the whole opaque scene's depth with cloud depth. Avoid two independently strong temporal filters that leave long trails.

NRD is not the default cloud denoiser: its own documentation says it is not natively designed for volumetrics/transparency. It can remain useful for supported surface-lighting signals elsewhere in the engine. Existing DLSS integration is optional; it does not eliminate the need for valid cloud inputs and history. [S20]

## 15. Weather, gameplay and local effects

### Authoritative weather

Persist world seed, weather tile/storm IDs, fixed tick, coverage, temperature, humidity proxy, precipitation rate, wind layers and lightning events. Establish deterministic CPU update order or replicate authoritative snapshots. GPU turbulence is visual and need not be bit-identical across vendors.

Begin with seeded front/storm models and slowly changing control fields. Fixed weather ticks and interpolation are independent of render FPS. Streaming reconstructs background weather from seed/time plus persisted overrides; camera movement does not generate new weather identities.

### Rain and snow

Visual precipitation uses a bounded camera-local particle pool, shared wind and GPU culling. Nearby collision probes use the visibility service; uncertain roofs suppress/defer the visual particle rather than knowingly drawing it indoors. Rendering particles do not own gameplay water mass.

Authoritative precipitation is a water-equivalent volume flux. Deposition integrates the incident flux over exposed projected surface area and elapsed simulation time. Vertical rain uses a sloped roof's horizontal projection, not its full geometric area. As a unit fixture, 1 mm over 1 square metre of horizontal catchment is 1 litre. Snow water equivalent and visual thickness use an explicit bulk-density conversion. Roof and cave exposure are queried against the relevant geometry revision. Approximate exposure cells refine around thin walls/holes or are marked unresolved. Never use a coarse average that declares a sealed 1 cm roof transparent.

Deferred deposition retains the unapplied tick interval, weather state and required geometry snapshot/revision, or records an explicit approximation policy. Stable source-event IDs make retries idempotent. A query against a later roof configuration must not silently claim to recover exposure for an earlier tick; if the needed historical state is unavailable, preserve that uncertainty in the accounting policy.

Wetness is a material state; snow depth can initially be a shader/surface field. Turning snow into solid geometry is a separate transaction with mass, collision and edit rules. Rain-to-water coupling emits a versioned source event to the fluid ledger. Do not modify VoxelFluids or its accounting implicitly as part of the rendering feature.

### Lightning and local volumes

Lightning uses the detailed shared-graph and pulse model in Section 16. Persist accepted event identity, topology or a validated reproducible representation, pulse timing and impact revision. Derive bounded flash-light clusters and distributed acoustic plans; an intracloud event requires no ground impact. History invalidation, sample-clock scheduling and delayed-event ownership are explicit parts of that contract.

Steam from machinery, waterfall spray and smoke from fire enter through explicit emitters with bounds, density/emission rates, velocity and lifetime. Initially these are visual one-way effects. Gameplay heat, gas toxicity, fluid mass or combustion remain separate authoritative systems until a deliberate coupling contract is implemented.

### Optional moist-fluid research

A bounded local solver may later evolve velocity, vapour, condensate and temperature, with buoyancy, phase change and pressure projection. Specify boundaries, numerical stability and water/energy diagnostics. Treat physically plausible artwork and validated fluid simulation as different quality levels. Full global CFD is unnecessary for the first useful weather system.

## 16. Detailed lightning and procedural thunder

### 16.1 Design objective and fidelity contract

Lightning is a persistent three-dimensional discharge graph with a shared physical timeline. Branch growth, current pulses, optical emission, cloud illumination, acoustic excitation and optional gameplay impacts derive from that event. The target experience includes intricate branching, faint advancing leaders, bright channel reuse, flashes buried inside clouds, exposed cloud-to-cloud arcs, ground attachments and thunder whose direction and rolling structure reflect the channel's shape.

The requested triggered-discharge reference documents a GPU field solver, dielectric-breakdown growth, Heidler current pulses, MTLE attenuation, rendering and procedural thunder. That establishes a useful feature reference, not measured performance or validated physics for this proposal. Its metadata/root listing/package/README were inspected at commit `b04e70417bec5c4b629eb5e10832926af8b75baf`; no recognized license or root license file was found, and its implementation/assets are not incorporated. [S21]

Use three declared fidelity levels:

| Lightning level | Purpose | Model and limitation |
| --- | --- | --- |
| Sequential reference | Numerical and topology validation | Small-grid field solve, one frontier addition, repeat; allowed to run slowly |
| Runtime discharge | Field-driven macro topology | Bounded, batched, polarity-aware growth with warm starts and local refinement; an approximation to the reference |
| Visual detail | Continuous, highly detailed channels | Stable geometric refinement of the macro graph; no claim of centimetre plasma simulation |

The electrical model is quasistatic. Current propagation uses engineering pulse models. Thunder uses calibrated source kernels and approximate propagation. These choices do not solve plasma chemistry, streamer kinetics, full electrodynamics or compressible shock formation. They provide separately testable models with explicit costs. DBM is a published stochastic method for branching breakdown, and adaptive numerical lightning models provide a relevant research foundation. [S22, S23]

### 16.2 One event, several bounded representations

Keep one canonical event and derive representations that fit each consumer. A high visual segment count must not imply an equally high light count or audio voice count.

| Lightning representation | Required data | Ownership and purpose |
| --- | --- | --- |
| Event record | ID, model version, storm ID, world anchor, physical start time, seed, flash class and revisions | Simulation/replay authority; survives visual culling |
| Macro graph | Stable node/edge IDs, connectivity, polarity, world-local positions, birth times, lengths and conductive-memory state | Electrical topology, pulse routing and source provenance |
| Pulse schedule | Pulse ID, origin node, start time, waveform parameters, propagation speed and branch allocation | Shared emission/heating timeline; each pulse has its own graph distances |
| Visual graph | Screen-error-limited subdivisions, radii, stable detail seed and emission integrals | Rendering; density changes do not create extra source energy |
| Lighting clusters | Finite line/area approximations, integrated power, extent and affected volume tiles | Bounded terrain/cloud lighting work |
| Acoustic plan | Physical source intervals, energy proxy, emission times, spectra, arrival ranges and spatial groups | Worker-prepared inputs to the audio engine |
| Impact record | Validated attachment, material, geometry revision and effect ID | Optional gameplay transaction, separate from presentation |

Store long-lived positions as integer-centimetre anchors plus bounded local metre offsets. A storm at kilometre scale does not require a float position with centimetre precision relative to the global origin. Pulse timestamps use integer ticks plus sub-tick time, or a versioned integer time unit, rather than growing f32 seconds.

GPU growth need not be bit-identical across vendors. Seed-only replay is insufficient if floating-point reductions change branch choices. Authoritative replay/network packets therefore contain the accepted compact macro graph, pulse parameters and exact impact result, or use a separately validated deterministic CPU generator. GPU visual refinement can vary within declared tolerances. Separate random streams for growth, visual detail and sound prevent a graphics setting from changing thunder or gameplay.

### 16.3 Storm charge and field domain

Represent the electrical environment as a bounded storm-local charge field. Initial storm presets use two or more signed charge lobes, configurable height/shape, humidity/ice/updraft proxies, slowly advected reservoirs and an event energy/recharge budget. This is an authored weather model, not a claim to simulate real charge separation. A renderer-facing density field alone does not determine charge. Preserve charge-region identities across cloud clipmap changes.

Solve the quasistatic field in SI conventions:

```text
div(epsilon * grad(phi)) = -rho
E = -grad(phi)
```

Here potential `phi` is volts, charge density `rho` is C/m^3, permittivity `epsilon` is F/m and field `E` is V/m. Laplace's equation is the zero-volume-charge special case. If a fast tier replaces distributed charge with prescribed boundary potentials, expose that as a different approximation. Normalize internal quantities for numerical conditioning and retain explicit conversion factors.

Use a 64-cubed coarse domain initially, with optional 96-cubed balanced refinement and local patches around leaders/attachment. A 128-cubed domain is a higher-cost option, gated by measurement. Domain dimensions are physical inputs: 64 cells across a 4 km region mean 62.5 m cells, so that grid can guide broad topology but cannot resolve a thin roof or detailed attachment. Near-ground refinement and exact voxel queries handle those separately.

Specify all boundaries. The bottom may contain validated grounded conductors; outer faces use an ambient-potential approximation matched to the storm charges. An electrically isolated object is not automatically ground just because it is solid. Start with a declared simplified material model for terrain/grounded structures and keep unknown conductivity distinct from air. Epsilon contrast, resistive objects and a connected electrical network are later extensions.

At an isolated bidirectional leader, use one floating conductor potential, initially with zero net channel charge. Do not assign independent positive and negative fixed potentials to two arms of the same connected conductor. This follows the neutral-conductor interpretation of bidirectional leader development. [S24]

One proposed finite-volume constraint is:

```text
w_f = epsilon_f * face_area_f / face_spacing_f
Q_channel = sum_f w_f * (V_channel - phi_air_f)
V_channel = (Q_target + sum_f w_f * phi_air_f) / sum_f w_f
```

Iterate that shared potential with the surrounding field. The formula is a design derivation; validate it independently through a small-grid superposition solution and flux-charge check. Ground attachment switches to a prescribed ground potential for the quasistatic stage. Charge changes and event budgets must be explicit; never silently create two infinite-energy reservoirs by clamping every channel endpoint.

### 16.4 Branch growth algorithm

Maintain a frontier of candidate cells adjacent to the conducting graph. Canonical equal-spacing DBM weights potential differences with an exponent and selects from that frontier; competition as the conductor grows produces branches. The reference implementation solves after each accepted addition. It is the comparison baseline, not the intended runtime cost. [S22, S23]

The proposed runtime law is:

```text
D_i = max(sigma_i * (V_channel - phi_i) / distance_i
          - threshold_i, 0)
w_i = (D_i / E_ref)^eta
p_i = w_i / sum_j(w_j)
```

Use `sigma = +1` for positive leader growth and `-1` for negative growth. The directional potential difference is essential: sampling only field magnitude would discard leader polarity. Divide by spacing when candidates have different distances. `E_ref` makes the exponent dimensionless. Thresholds, polarity handling, batching, frontier pruning and local refinement are controlled extensions of the canonical model, with model/version metadata.

The runtime sequence is:

1. Snapshot charge regions, grounded geometry, event constraints and the valid simulation domain.
2. Warm-start the field from the previous storm state; solve to a residual target or a bounded iteration count, recording which termination occurred.
3. Select an initiation region from the prescribed storm activity model and field criteria. Seed oppositely polarized fronts when the flash class calls for them.
4. Evaluate frontier candidates and sample a small non-conflicting batch with a deterministic per-event random stream.
5. Reject duplicates, occupied segments and invalid geometry transitions; publish accepted graph additions and update the conductor/frontier.
6. Re-solve or perform bounded local updates before the next batch. Resolve collisions between simultaneous tips through explicit merge/stop rules; an initial tree implementation can reject loops.
7. Stop or suspend on exhausted weights, domain limits, resource limits, charge-budget limits or an attachment/flash-class termination condition.

An all-zero frontier means growth has stalled. It does not authorize an arbitrary branch. A forced art-directable endpoint is a declared constrained mode, and its conditioning must be visible in diagnostics. Random thresholds and directional variation remain bounded, world-anchored and seed-stable. Compare branch angles, length distributions, endpoint distributions and orientation bias across many seeds rather than judging one attractive bolt.

The solver may use a multigrid hierarchy, restriction/prolongation, warm starts and local residual refinement. Basic Jacobi is useful for the reference and initial correctness slice; thousands of global Jacobi re-solves are not the performance plan. Make growth batch size and solver residual visible quality controls. Avoid CPU/GPU synchronization after each selected cell.

Prepare likely events ahead of reveal, or slice generation across render frames without changing their prescribed physical timing. If an interactive event cannot be prepared, choose a documented lower-cost valid graph or an explicit event-admission policy. Never let overloaded graphics silently delay an already-authoritative ground impact or destroy flash/thunder causality.

### 16.5 Fine detail, channel persistence and flash classes

Refine the macro graph into continuous channel curves using stable, multiscale displacement constrained by the field direction, parent edge and nearby solid geometry. Larger bends belong to electrical topology; smaller jaggedness is a rendering detail. Refine by projected error and curvature, preserving endpoints and branch junctions. Do not reseed the channel on every frame. Validate the displaced path near solids so added detail cannot tunnel through a 1 cm wall.

Give each branch a birth time, propagation direction, energy allocation and cooling/conductive-memory state. Later pulses can follow established channels, while genuinely new growth appends new graph sections. Decorative microbranches receive a bounded share of the parent emission budget; tessellation alone adds no physical branch or source power.

Implement distinct event behaviours:

| Flash class | Required behaviour | Rendering and gameplay consequence |
| --- | --- | --- |
| Intracloud | Bidirectional growth between suitable charge regions, internal branching and channel reillumination | May show only moving, localized cloud glow; thunder without a ground impact |
| Intercloud | Network connecting distinct storm charge regions with possible exposed portions | Continuous travel through cloud/clear intervals; independent visibility of each portion |
| Cloud-to-ground | Leader development, local attachment including an upward connecting leader where modelled, energetic return pulse and optional reuse | Exact validated impact and ground-rooted pulse distances; branches can fade differently |
| Upward / unusual polarity | Later extension with its own initiation and boundary rules | Do not approximate by reversing a video of the default event |

NWS distinguishes intracloud charge transfer from ground-reaching flashes and describes the leader/attachment/return-stroke sequence. The implementation must not impose a ground return-stroke sequence on every internal cloud flash. [S25]

For attachment, use local refined fields plus the shared geometry query service to propose a connection, then validate the exact endpoint against the authoritative centimetre snapshot. Pending/Budget remains unresolved. A visual approximation cannot authorize damage or a hole through the world. Any gameplay effect is idempotent by event/impact ID; material heating, fire and damage use separate simulation rules and budgets.

### 16.6 Current waveform, propagation and emission

Use a normalized Heidler-family pulse for an engineering current envelope, with independently authored presets. The family is well established for approximating lightning currents; its shape constants do not directly equal every measured rise/decay statistic. [S26]

```text
g(t) = ((t/tau1)^n / (1 + (t/tau1)^n)) * exp(-t/tau2), t >= 0
g(t) = 0, t < 0
kappa = max_t g(t)
I0(t) = I_peak * g(t) / kappa
```

Compute `kappa` once per preset. The peak can be found by solving the monotonic positive-root equation `x * (1 + x^n) = n * tau2 / tau1`, where `x = t_peak / tau1`. Validate positive time constants and exponents; use `n > 1` when a zero initial slope is intended. For a sum of delayed pulses, the total peak is measured from that sum rather than assumed to equal a component parameter.

An MTLE-inspired graph extension is:

```text
I(s,t) = branch_allocation * exp(-s/lambda) * I0(t - s/v)
```

Published MTLE is an engineering return-stroke model with exponential current attenuation along a channel. Replacing vertical height with curved graph arclength is our explicit extension. [S27]

Measure `s` from the origin of the particular pulse. A ground return stroke starts at its attachment and propagates along the established graph away from that point; distance labels from the original in-cloud seed would run in the wrong direction. Intracloud pulses can have different roots and directions. The front speed is distinct from charge-carrier drift. Handle edge birth times so a pulse never illuminates an edge that does not exist yet.

At a fork, allocate current through a declared conductance/share model instead of copying the full pulse into every child. Keep branch-current accounting and total event emission/heating caps. A branched collection of MTLE envelopes is an approximation, not automatically a self-consistent electrical circuit. Record this model choice rather than implying exact current conservation has been solved throughout a plasma network.

Use deposited energy per length as a possible coupling quantity:

```text
q_prime(s) = integral I(s,t)^2 * resistance_per_metre(s,t) dt
segment_heat = integral_over_edge q_prime(s) ds
```

Evaluate edge heat with fixed physical quadrature or analytic integrals independent of visual tessellation; a single q_prime sample times length is only a constant/midpoint approximation. Calibrated optical/acoustic fractions can derive source budgets. If resistance and efficiency are artistic parameters, name the result a heating/energy proxy and avoid fictitious physical calibration. Subdividing an unchanged physical edge must preserve integrated light and sound; adding real branches redistributes the event budget according to the chosen model.

Integrate emission over the video exposure interval using pulse integrals/LUTs or adaptive quadrature. A microsecond pulse sampled once per video frame may vanish between frames. Default gameplay exposure covers contiguous frame intervals; a capture mode with shutter gaps needs an explicit pulse-capture policy. Preserve physical timestamps for audio even when the visual output averages a fast pulse over a frame. Any slow-motion laboratory view uses an explicit presentation-time mapping. Continuing-current glow, channel cooling and pulse trains are separately parameterized rather than simulated by arbitrary frame flicker.

### 16.7 Lightning within participating media

Render the core as analytic/instanced finite channel segments or ribbons with stable antialiasing and a controlled emission profile. A physically narrow core can be subpixel; evaluate pixel coverage and radiance instead of inflating it into a kilometre-scale cylinder. Bloom remains a display-stage effect with its own exposure response. Optional reflections consume the same emission description and stay within the renderer's supported reflection tier.

Composite direct channel emission at its actual depth through intervening cloud/fog transmittance and opaque geometry visibility. Separately integrate cloud in-scattering caused by the flash. Dense cloud can conceal the line while surrounding density glows strongly. Avoid adding an unattenuated screen-space bolt over the final cloud image or counting the same direct emission twice.

Cluster energetic graph intervals into bounded finite-line or area-source proxies. Preserve total source power, spatial extent and the nearest bright sections. Update a local flash-light field around the event and inject it into relevant view samples. Falloff and optical depth for these local sources differ from the directional sun cache; compute appropriate source-to-sample paths. The flash field must support nonuniform illumination moving through the internal channel network.

Use geometry-aware flash filtering, optical-depth sampling through cloud density and selected solid-visibility queries. Vulkan ray queries can test voxel/mesh occlusion of important source paths; they do not integrate participating media or solve the electric field. A fully shadowed local source must not leak across a sealed 1 cm roof merely because its light cache is coarse. Refine or conservatively mask uncertain boundary samples, preserving the existing unavailable-data contract.

Keep a fast, short-lived flash contribution separate from slowly accumulated base lighting. Mark affected tiles/history with pulse revisions, react immediately to emission changes and clear the contribution promptly. Reduce or reject history around new channel edges and moving flash illumination. Resetting every cloud history for every distant flash is unnecessary; retaining long flash history creates ghost lightning. Include bright-hidden-source cases when testing early ray termination.

### 16.8 Distributed thunder source model

Generate sound from energetic sections of the channel, including intracloud activity without any ground contact. Different channel portions have different heat input and propagation delay; neither equal power per vertex nor one sound at the impact captures that structure. Observational research supports a distributed source representation and spatially uneven acoustic power. [S28]

Partition physical arclength into acoustic patches independently of the visual tessellation. Each patch carries position/extent, emission times, energy or energy proxy, a source spectrum and a finite temporal envelope. Retain current/heat provenance. Do not turn a microsecond electrical pulse directly into PCM and call it a complete acoustic model.

Build original kernels combining a short bipolar pressure-pulse/weak-shock-inspired attack, band-limited stochastic crack detail and a broader low-frequency component. Set duration and spectrum through calibrated source parameters. The main roll should emerge from distributed emission/arrival times and environmental responses; an optional procedural tail supplements it. Faint leaders and decorative microbranches need not be as loud as energetic pulses.

For coherently modelled source portions, use arclength quadrature weights. For stochastic components, define a physical coherence/correlation length and preserve integrated energy as partitions change. Do not add a new independently randomized full-energy crack at every render vertex. Compare energy, earliest arrival, temporal energy histogram and angular extent before/after clustering.

Cluster acoustically similar contributions into a small set of spatial buses. Preserve arrival-time intervals or a short weighted tap distribution inside each group. Replacing a long overhead channel with only its midpoint can lose the nearest crack and truncate the roll. An event may be visually hidden yet remain the closest and loudest acoustic source. The differing travel times of channel portions are a documented explanation for rolling thunder. [S29]

### 16.9 Travel time, filtering and voxel acoustics

For a stationary source and uniform atmosphere, reception satisfies:

```text
t_arrival = t_emission + length(listener(t_arrival) - source) / c
```

Use the listener position at reception. A player travelling while distant thunder approaches must not hear a permanently frozen delay calculated at flash time. A practical time-domain approximation evaluates the source at `t_audio - distance(source, listener_now) / c`, with smooth fractional delay/resampling and bounded worker-side plan updates. Head rotation changes spatialization without rewriting emission timestamps.

Procedural kernels must support deterministic evaluation at a requested sample coordinate derived from event, patch and pulse identity, or use a bounded prepared kernel buffer. A PRNG advanced only while audible cannot reproduce delayed entry, listener motion or a revised propagation plan reliably. Preserve stochastic phase/correlation across regrouping and crossfade plan revisions. Long low-frequency tails use bounded parametric state; prepared kernel buffers have explicit length and byte limits.

Sound speed depends on the atmosphere; the ideal-gas relation uses temperature in Kelvin. At an explicitly configured 343 m/s, 343 m corresponds to one second, 1 km to about 2.92 seconds and 5 km to about 14.58 seconds. These are arithmetic fixtures, not universal weather constants. [S30]

The initial path model uses straight travel paths, geometric pressure spreading and frequency-dependent air absorption. Pressure scales approximately as inverse distance in the far field; intensity scales as inverse distance squared. Do not apply inverse-square attenuation directly to pressure samples. Regularize the close field using finite source extent/reference distance. Specify whether absorption coefficients are amplitude nepers/metre or dB/metre before conversion; temperature, humidity and pressure belong to the selected model. Longer paths generally lose more high-frequency detail. A straight-path weather integral does not simulate atmospheric refraction or ducting.

Combine this propagation with nearby voxel acoustics: frequency-dependent transmission through roofs/walls, a bounded set of early reflection candidates, an explicit diffraction/leakage approximation and the existing local room reverb. Optical blockage is not a binary acoustic mute. Clouds are not acoustic walls merely because they are optically thick. A closed roof can hide the flash while muffling, rather than eliminating, thunder. Large ridge echoes need their own delayed paths; local room reverb is not a kilometre-scale propagation model.

Retain path length and causality for every reflection/detour. Do not add another generic delay/reverb stage that duplicates the distributed-source roll. There is one owner for distance gain, one for each propagation filter and one for final spatialization. If future GPU ray queries generate acoustic path candidates, read them asynchronously; the callback never waits for them. The first implementation can use CPU geometry queries and the existing approximate acoustics layer.

### 16.10 Integration with Lithium audio and clocks

The inspected audio crate is presentation-only and already has procedural voices, playback/capture backends, spatial emitters, material-aware acoustics, filtering and reverb. Its voice render contract forbids allocation/blocking. Reuse that engine and add a channel-to-thunder plan plus a dedicated bounded voice group. [S33]

The current general event pool defaults to 16 voices; the Kira implementation disables its own distance attenuation because the engine applies it elsewhere, uses ordinary spatial panning and processes an internal 256-frame buffer. This is not an existing HRTF implementation. Do not consume the entire ordinary event pool with a long thunder tail or apply distance attenuation twice. [S34]

Create a worker-owned `ThunderPlan` containing immutable compact source schedules. Publish handles through a bounded preallocated queue with generation/lifetime checks. The nine current scalar voice parameter slots are not a substitute for a complete channel schedule. Keep plan reclamation on the worker: dropping the last owner of a large plan on the callback would still perform deallocation. [S33]

The callback only performs bounded synthesis, interpolation, filtering and mixing. It performs no field solving, channel growth, geometry tracing, GPU readback, file I/O, mutex acquisition or heap allocation/deallocation. Preallocate for the allowed sample-rate/filter range; the current sample-rate update path must not introduce hidden allocation. These restrictions match established real-time callback guidance. [S32-S34]

A GPU-generated graph needs a compact CPU acoustic descriptor ready before a nearby event is published, or a ready CPU proxy whose later refinement cannot shift an already-committed arrival. Waiting until a flash appears to request a blocking full-graph readback is not acceptable. Delay distant audio through sparse timestamps and procedural source evaluation, not megabytes of silence in per-source PCM buffers.

Map simulation/pulse time to the audio sample clock, including output latency where known. Multiple impulses inside one render frame retain separate sample timestamps. Define lifecycle rules:

- Origin rebase changes local positions while keeping world-space source identity and travel history.
- Normal motion updates reception distance; teleport crossfades/rebuilds listener-side paths rather than producing an uncontrolled delay sweep.
- Pause/time dilation follows an explicit game/audio clock policy; the laboratory can preserve physical audio or mute while scrubbing.
- World unload cancels or transfers owned event plans through a bounded fade and generation reset.
- Audio-device/sample-rate change rebuilds timing/filter state through the prepared lifecycle path, preserving event time where possible.
- Visual lifetime expiration never deletes a pending acoustic event; retire only after its admitted audible travel horizon and tail complete.

Three centimetre migration tasks are mandatory. AudioFrame currently uses the legacy lattice scale/anchor; migrate to the common split-coordinate contract. The acoustic ray result currently loses unavailable/budget states; add KnownClear/Occluded/Unknown/Budget provenance. Its inferred wall-thickness minimum is hardcoded to 1/16 m; replace that assumption before claiming material transmission through a 1 cm wall. [S35, S36]

### 16.11 Starting budgets and degradation order

Every number here is an initial allocation/profiling target. None is a benchmark. Apply limits globally across simultaneous events, not independently per strike.

| Lightning resource | Balanced starting target | Limit behaviour |
| --- | --- | --- |
| Field domains | One active 64-cubed solver; optional 96-cubed quality step | Queue/precompute other event growth; 128-cubed requires a higher-tier budget |
| Macro graph | Up to 8,192 nodes for an important event; 32,768 retained live graph nodes globally | Prune low-importance growth before publication; preserve accepted impacts/pulses |
| Visual segments | Up to 65,536 across visible events | Screen-error LOD; stable topology and integrated emission |
| Local flash lights | Up to 32 energetic clusters globally | Merge distant/low-power intervals while preserving power and extent |
| Acoustic patches | 64-256 per important event; 512 receiver-active source contributions globally | Dormant descriptors remain charged to the CPU pool; preserve first arrivals and temporal spread |
| Spatial audio buses | 4-16 for an important event; 32 active globally | Bounds spatialization/filtering instances, separately from source synthesis work |
| Pending/active event plans | Up to 64 individually scheduled flashes, also subject to byte/record caps | Merge low-importance distant activity into a bounded storm bed before overflow |
| Pulse and tap records | Up to 1,024 retained source pulses and 8,192 scheduled impulse/path-tap records globally | Counts include repeated strokes and reflected/diffraction paths; worker merges before publication |
| Callback work | Up to 512 active contribution evaluations and 64 new tap activations per block | Prepare combined attacks before admission; preserve committed onset times instead of deferring them |
| Extra GPU time | Typical planning range 0.5-1.5 ms; p95 goal <= 1.5 ms and p99 <= 2 ms | Includes growth, core/flash rendering and feature-induced visibility work |
| Extra GPU allocation | 32-64 MiB global lightning pool | Includes field hierarchy, graphs, flash cache and retained generations |
| CPU acoustic memory | 16 MiB global peak pool | Includes dormant descriptors, kernels, filter state and retired generations awaiting reclamation |
| Extra audio callback | At 48 kHz, target p95 <= 0.5 ms and p99 <= 1 ms per 256-frame block | Profile on intended CPU; total mixer must still meet its deadline |

A 256-frame block at 48 kHz lasts about 5.33 ms. The callback goals reserve only part of that period; they do not guarantee the whole engine's audio deadline. Each active contribution evaluation has bounded per-sample/filter work; the cap is not permission for an arbitrary convolution or per-sample graph traversal. Worker-side plan construction/geometry work gets separate measured budgets and must not move into the callback to hide its cost.

Use finite admission horizons. A proposed default allows at most 2 seconds of emission per event, paths up to 30 km, supported propagation speed of at least 300 m/s, and at most 20 seconds of source/response tail. A 128-second physical-audio event lifetime covers the resulting nominal 122-second bound with margin. These are configurable game limits, not assertions about universal thunder duration or audibility. Longer activity is represented by separate bounded events. Changing limits requires rechecking queue/pool sizing; paths beyond the configured horizon are deliberately outside that quality tier. Pauses follow the declared audio clock. Moving listeners and path revisions still obey these admission limits.

Tap quotas are enforced before plan publication, with reserved onset capacity for important nearby events. Merge compatible low-importance contributions into precomputed/parametric attacks on the worker and preserve their total energy/first arrival. Do not meet a per-block activation limit by postponing an already-committed crack. The audio schedule must support bounded access to due taps rather than rescanning every dormant event in every callback.

Two f32 potential arrays plus f32 charge and u32 mask consume 4 MiB at 64 cubed, 13.5 MiB at 96 cubed and 32 MiB at 128 cubed. Those are arithmetic lower bounds, excluding residuals, hierarchy, graph storage and flash caches. A 128-cubed solve therefore cannot honestly be advertised as fitting the entire 32 MiB pool.

Budget growth provisionally at <= 0.75 ms of GPU work per frame while generation is active; fit all visible lightning work within the combined limit. GPU timing from previous frames guides future dispatch sizing; it cannot interrupt an already-running dispatch. Large passes must be partitioned into bounded work batches. Do not assume asynchronous compute is free overlap on an already saturated GPU.

Under pressure, reduce future field refinement/growth batches, fine visual tessellation, distant flash-light detail, acoustic patch count and reflection candidates. Preserve event identity, major branch timing, source-energy accounting, nearest important sound onset and accepted geometry interactions. Reduce pending plans through explicit admission/merging; never silently delete an audible scheduled nearby attack. Maximum-range/tail settings and storm event density must agree with the finite queue capacity.

RTX is useful for solid-world visibility and selected attachment/path checks. Field relaxation, graph compaction, procedural sound and cloud transmittance remain compute/CPU tasks. RT support is an optional implementation route within the existing engine capability contract, not a requirement for convincing branching or thunder.

### 16.12 Delivery slices and acceptance

| Lightning slice | Deliverable | Required gate |
| --- | --- | --- |
| L0: numerical reference | Tiny-grid Poisson/DBM, floating conductor and deterministic graph export | Correct field sign, boundaries, residuals, charge constraint and stalled-growth behaviour |
| L1: detailed channel | Persistent macro graph, stable refinement, pulse roots and exposure-integrated core rendering | No per-frame reseeding; CG pulse propagates from attachment; subdivision preserves emission |
| L2: cloud lightning | Intracloud growth/pulses, localized flash field, cloud/solid attenuation and temporal handling | Hidden channel lights cloud correctly; no roof leaks or lingering flash history |
| L3: distributed thunder | Channel-derived kernels, travel times, moving listener and offline capture | Timing/energy tests pass; callback remains bounded; no dependency on ground contact |
| L4: engine storms | cm material/availability adapters, exact impacts, event replay and global budgets | Integrated overlap/streaming tests and real-hardware profiling meet declared quality tier |

L0-L3 can proceed in the shared laboratory while centimetre production visibility is developed. L4 requires the world/surface/revision contracts; a local fixture is not proof of kilometre-scale correctness. Do not postpone all lightning work until precipitation/fluid coupling is complete.

Required fixtures include uniform/analytic fields, rotated domains, floating neutral channels, zero-weight frontiers, sequential-versus-batched topology statistics, graph rerooting, repeated pulses and energy-preserving visual/audio subdivision. Compare integrated linear emission/fluence over contiguous physical frame intervals at 30/60/144 FPS, before exposure and tone mapping. Do not compare sums of nonlinear display pixels as an energy test. Tiny-grid residual and flux tolerances are chosen before accepting solver results.

For acoustics, configure `c = 343 m/s`: a source at 343 m arrives one second after emission; two simultaneous patches differing in range by 343 m arrive one second apart. Test moving listener, origin rebase, teleport, device change, missed visual lifetime, intracloud-only events and maximum overlap. Exercise pulse/tap limits, dormant-event horizons and plan replacement at maximum pool occupancy. Compare random-access source evaluation with uninterrupted rendering of the same kernel. Verify that a thin roof affects optical and acoustic paths differently and that unknown terrain is labelled rather than assumed absent.

Capture procedural thunder offline through the existing mixer. Inspect onset times, spectra, integrated energy and limiter activity, then conduct listening comparisons against appropriately licensed recordings at matched loudness. Research on thunder synthesis reports that improved physics-inspired methods can still be distinguishable from recordings; physical terminology alone is not proof of perceptual realism. [S31]

Acceptance requires measured GPU and audio tail latency, allocated peak bytes, zero callback allocation/blocking, stable delayed-event lifecycle and an explicit list of remaining approximations. Stress one nearby complex flash alongside distant intracloud activity, streaming edits, rain and ordinary game sounds. No performance claim is complete if it excludes the cost of cloud illumination, propagation planning or AS maintenance introduced by the feature.

## 17. Laboratory, authoring and diagnostics

The laboratory is part of the product, using the same shaders and parameters as the engine. Provide a deterministic camera track, play/pause/scrub weather time, sun/moon controls, cloud shape editing, preset save/load and a no-history reference view.

Offer independent controls for weather coverage, base/top altitude, cloud type, density, erosion, wind/shear, precipitation and lighting. Changing lighting should not accidentally reseed geometry. Presets are original and versioned. Include clear sky, broken cumulus, overcast, storm anvil, thin high cloud, valley fog and a local industrial steam scene.

Debug modes include density slices, sampled level, conservative bounds, step count, optical depth, sun visibility, geometry availability, cache revision/age, temporal confidence, wind vectors and per-pass GPU timing. Export parameters and benchmark metadata with each capture. Unknown-data overlays must be distinguishable from an artistic fog colour.

The lightning laboratory additionally exposes charge slices, potential/field, floating-channel charge error, solver residual, frontier weights, polarity, branch age, pulse roots/arrival fronts, deposition proxies, flash-cache age and acoustic patch arrivals. Scrub the electrical/pulse timeline independently from the normal-speed presentation. Provide intracloud-only, exposed branching, ground attachment, repeated-channel and roof/cave fixtures, plus offline thunder WAV capture. Save seeds, accepted graphs, pulse parameters and source/model versions with each scene.

## 18. Performance and memory specification

### Measurement policy

Use the RTX 3070 Ti 8 GB as the first performance target, then validate another supported GPU vendor. A software Vulkan run can check correctness and shader compilation but cannot establish RTX performance. Record driver, enabled features, engine commit, resolution, scene seed, quality settings and warm-up state with every result.

The Balanced base-atmosphere target is 1920 x 1080 engine internal resolution, 960 x 540 cloud view sampling, final reconstruction to 1080p, and a proposed 2-4 ms incremental GPU cost. Base-atmosphere targets are p95 <= 4 ms and p99 <= 6 ms. Detailed lightning adds a separate global budget, initially a planning range of 0.5-1.5 ms, with a p95 goal <= 1.5 ms and p99 <= 2 ms.

For the combined storm workload, the planning range is roughly 2.5-5.5 ms incremental GPU time, with independently measured aggregate goals p95 <= 5.5 ms and p99 <= 8 ms. Adding component percentiles does not prove an aggregate percentile; capture both. These are engineering goals, not forecasts or achieved results. If missed, reduce settings or revise the target explicitly. Capture cold initialization/teleports separately from steady-state, streaming-edit and overlapping-flash workloads.

Cost includes density updates, light caches, view integration, reconstruction, composition and any AS work introduced by the atmosphere feature. Report whole-frame changes too: reused AS resources may already be paid for by another pass, while enabling RT solely for weather may introduce substantial new cost.

### Quality tiers

| Tier | Proposed behavior | Incremental budget target |
| --- | --- | --- |
| Fast | Distant layers, reduced local detail, compute visibility | Roughly 1-2 ms; lower memory cap |
| Balanced | Three density levels, local fog, selective visibility | Base 2-4 ms; 384 MiB base cap; storm total up to 448 MiB |
| High | More current samples, richer local lighting/volumes | Base planning range 4-7 ms; storm additions measured separately; 512 MiB total feature cap if permitted |
| Reference | Long integration, fixed state, no temporal reliance | No real-time promise; user-controlled cap |

Adaptive quality first reduces refresh frequency within valid cache tolerances, distant detail and view sampling. Preserve thin-feature/availability correctness. Memory pressure can reduce clipmap levels/local effect counts. Do not silently lower the authoritative weather or gameplay simulation tick because rendering is overloaded.

### Illustrative Balanced allocation

All values below are MiB. Counts describe logical allocations; driver overhead, staging and retained in-flight generations require headroom. Formats are candidates subject to enabled format capabilities; if a format is widened for portable storage, recalculate before allocating.

Check required storage/sampling usages, access modes and filterability for each format. R16F storage is not assumed from default wgpu format policy. Enable adapter-specific format features only when supported and needed; otherwise choose a supported write-only ping-pong format and recalculate the cap. R32F may require manual interpolation if unfilterable; RGBA16F is another possible layout. Do not silently assume read/write storage access. [S12]

| Resource | Assumed layout | MiB |
| --- | --- | --- |
| Weather field caches | 3 x 512² RGBA16F, double buffered | 12 |
| Density clipmaps | 3 x 128³ R16F, double buffered | 24 |
| Conservative maximum hierarchy | 3 x 128³ R16F including 3D mip chains | About 14 |
| Cloud lighting caches | 3 x 128³ RGBA16F, double buffered | 96 |
| Cloud sun maps | 3 x 1024² R16F, double buffered | 12 |
| Near-medium froxel working set | 160 x 90 x 64 RGBA16F, three volumes | About 22 |
| View/reconstruction targets | 960 x 540 histories plus 1080p resolve targets | Allowance 56 |
| Local-effect pool | Bounded, initially optional | Allowance 32 |
| LUT/noise/metadata | Bounded original data and cache bookkeeping | Allowance 16 |
| Logical subtotal | Rounded planning estimate | About 284 |
| Balanced base peak cap | Includes retained generations and staging headroom | 384 |
| Optional active lightning pool | Global solver/graph/flash resources from Section 16 | Up to 64 |
| Balanced storm peak cap | Base plus admitted lightning, including retained resources | 448 |

The 284 MiB subtotal is not a measured driver allocation. The 64 MiB lightning allowance is additional to the base cap, not hidden inside the original estimate. If the engine can allow only 384 MiB total, explicitly reduce optional atmosphere allocations before enabling a full lightning pool; memory headroom cannot be promised twice. The 16 MiB audio pool is CPU memory and is reported separately. Shared scene AS costs and geometry allocations are tracked separately; any incremental AS build storage/scratch introduced here still counts against total feature and engine budgets. Exceeding the peak cap causes planned quality reduction or an allocation refusal, not uncontrolled growth.

## 19. Implementation milestones

Effort categories are relative engineering scope, not delivery dates. Several tasks can overlap, but the dependency gates must remain explicit.

| Milestone | Deliverable | Exit criterion |
| --- | --- | --- |
| M0: contracts and baseline | Capability report, exact source audit, transport/frame schemas, fixtures | Existing engine compiles; ownership and cm gaps documented; baseline captures reproducible |
| M1: shared laboratory | Original continuous cloud density, sky, compute marcher and reference mode | Same crate runs in lab; stable lighting/time controls; analytic transport tests pass |
| M2: legacy-engine integration | Shared HDR composition, cloud shadows and environment inputs | Occlusion/exposure correct; old/new medium ownership explicit; no image readback path |
| M3: centimetre surface bridge | Q12-derived surface positions, status, material and motion contracts | Thin-wall and quantized-ray cases pass; unavailable results never become sky |
| M4: broader world visibility | Streaming/multiscale rendering query service and revision policy | Coverage extends beyond the 10.24 m fixture; finite clear intervals remain explicit |
| M5: fly-through and reconstruction | Density clipmaps, conservative skipping, local media and temporal validation | Recenter/flight tests show no missing density or persistent history trails |
| M6: RT-assisted lighting | Shared AS adapter, dirty-region fallback, per-pass RT settings | Correctness parity within declared tolerances; total cost measured including builds |
| M7: weather interactions | Exposed-surface rain/snow, wetness and local emitters | Deterministic weather replay; roof/cave behavior; bounded resource use |
| M8: detailed lightning and thunder | L0-L4 electrical graph, cloud flash lighting, distributed sound and cm adapters | Shared causal timeline, exact accepted impacts, audio timing/callback gates and global storm budgets |

M1 and M2 can proceed while M3/M4 are developed in the centimetre branch. M5 relies on the field/transport contract and can be explored in the laboratory early. M6 can be prototyped on legacy scenes, but cannot claim centimetre-world correctness until M3/M4 and snapshot handling are complete. M7's authoritative effects depend on exact query availability independently of the chosen rendering backend. M8 is a parallel workstream: its reference, visual and audio slices can start in the laboratory before M7. Final M8 integration depends on M3/M4 geometry and the audio adapters, not on completing fluid or snow physics.

## 20. Validation and acceptance suite

Tests here are planned acceptance requirements. They were not executed as renderer tests during specification work.

### Transport and coordinates

- Vacuum gives zero medium radiance and unit transmittance.
- Homogeneous slabs match exponential attenuation; splitting a slab into ordered intervals preserves the result within tolerance.
- RGB extinction remains bounded and finite; zero-extinction emission uses the correct limit.
- Step-size refinement converges against a high-sample reference for fixed heterogeneous fields.
- Large-world rebase changes coordinates without shifting cloud appearance or shadows.
- Q12 depth/position conversion uses the actual segment and remains consistent with surface consumers.

### Geometry and availability

- A sealed 1 cm roof blocks known sun/precipitation paths; an authored hole opens them after the geometry revision is published.
- New geometry appears while the AS rebuild is delayed; dirty fallback prevents light/rain leakage.
- Pending, Budget and finite-segment Miss remain distinct in lighting, media and gameplay.
- Negative coordinates, root boundaries, initial-inside hits and multi-face entries have declared behavior.
- World streaming does not turn missing terrain into a clear horizon.

### Rendering and motion

- Clear noon, low sun, moonlight, thick overcast and a backlit filament.
- Camera below, inside and above clouds; cloud/terrain intersection and mountain silhouettes.
- Fast flight, 180-degree camera cut, teleport, origin rebase and clipmap refill.
- Wind reversal, weather transition, sudden sun change and lightning.
- Local lamp in fog/smoke; overlap of fog/cloud/smoke without double extinction.
- Water/reflection/transparent-object interaction with the declared approximation tier.

### Lightning and thunder

- Run the detailed L0-L4 fixtures from Section 16, including field/charge constraints, polarity and graph-rooted pulse timing.
- Check invariant integrated emission/acoustic energy under visual subdivision and changed display frame rate.
- Test cloud-only flashes, hidden channels, moving localized cloud glow, repeated pulses and 1 cm roof visibility/transmission.
- Preserve acoustic events after their visual lifetime, through rebases and while the listener travels.
- Capture maximum admitted overlap with rain, ordinary sounds and streaming edits; verify bounded queues, memory and callback latency.
- Record approximations, plan admission/merging and fallback use alongside any visual/audio capture.

### Performance and tools

- Compare compute and RQ at identical scene/settings with warm-up and captured GPU timestamps.
- Report p50/p95/p99 GPU and CPU frame costs, AS builds, queue time and peak resident/transient bytes.
- Test heavy streaming, rapid edits and memory pressure, not only an empty or clear-sky scene.
- Verify device-loss/resource recreation, resize, quality change and no stale texture bindings.
- Run shader validation and relevant analytic/parity tests in CI; reserve visual acceptance and RT timing for real hardware.

Quality comparisons use deterministic camera/weather states, a current-frame reference, radiance/transmittance error maps and temporal sequences. Proposed metrics are starting tools, not a substitute for checking recognizable artifacts such as cloud-edge boiling, ghost trails and thin-wall leaks.

## 21. Main risks and decisions

| Risk | Design response |
| --- | --- |
| A beautiful standalone demo fails to integrate | Require engine-owned resources, HDR transport and M2/M3 gates |
| RT costs more than compute | Keep per-pass choices and include AS maintenance in measurement |
| Centimetre data is confused with legacy geometry | Dedicated position/material/status adapter; no hidden unit conversion |
| Near clouds consume voxel-world memory | Separate caps, lower detail under pressure, bounded effect pools |
| Empty-space acceleration drops thin density | Conservative support bounds and brute-force comparison mode |
| Clouds/fog/sky darken the scene twice | One interval/medium ownership contract |
| Temporal reconstruction hides errors | No-history reference mode, explicit generations and fast-flight sampling |
| Weather visuals imply unimplemented physics | Separate authoritative events, appearance fields and local solver research |
| Unlicensed reference assets leak into the project | Original implementation/assets and source provenance record |
| Detailed branching causes large frame spikes | Batched/reference separation, precomputation, bounded dispatches and global solver pool |
| A cloud flash and thunder describe different events | Shared graph, pulse timeline, source energy and persistent event identity |
| Delayed thunder blocks or overruns audio | Worker-prepared plans, fixed resources, sample-clock events and no GPU waits |
| More visual detail makes a flash brighter/louder | Arclength/energy-based source integration and subdivision tests |

### Architectural decisions recorded by this revision

1. Continue Rust/WGSL/wgpu Vulkan; ash only for a demonstrated extension gap.
2. Compute integrates media; optional ray queries answer solid visibility.
3. Reuse host device, queues, timing and scene AS infrastructure.
4. Keep 1 cm geometry and metre-scale atmosphere representations separate.
5. Introduce a centimetre surface bridge and wider visibility before claiming full integration.
6. Preserve unavailable states and revisions throughout rendering/gameplay.
7. Output radiance/transmittance and share weather/light conventions.
8. Deliver a reusable library and laboratory, with measured hardware gates.
9. Give lightning a persistent field-driven macro graph, stable fine detail and a shared pulse timeline.
10. Model intracloud flashes independently of ground-return-stroke events.
11. Derive distributed procedural thunder from channel energy/timing and reuse Lithium audio.
12. Report combined storm GPU, CPU/audio and memory costs, including delayed work and peak resource overlap.

## 22. Next implementation session

Start with M0 and the smallest part of M1. Add the atmosphere crate and feature-gated host adapter, define the frame/transport/weather snapshots, implement a homogeneous-medium reference and one original seeded cloud field, and record it through the existing device into linear radiance/transmittance targets. Use a simple fixed geometry fixture for occlusion and a no-history view.

In parallel, specify the centimetre surface-position/status output from the existing Q12 batch without changing its exact query ABI. The first integrated demonstration should show one moving cloud casting a coherent shadow on a voxel platform, a camera entering that cloud, and a 1 cm roof correctly controlling visibility within a known test domain.

For the new lightning workstream, begin L0 with a tiny-grid CPU reference and one floating intracloud graph, then a ground-attachment fixture with per-pulse rerooting. Add a bounded 64-cubed GPU solver only after the numerical reference works. L1/L3 can consume exported graphs early: render stable refined channels with exposure-integrated pulses and generate an offline thunder capture from the same timestamps. This produces a concrete electrical/visual/audio vertical slice before richer storm authoring.

The end-of-session handoff should record the exact commit, implemented versus proposed behavior, test environment and actual GPU/CPU, remaining cm/visibility/audio limitations, measurements, and the next concrete slice. Do not label the system fully centimetre-integrated until its world reach and production surface contracts have passed their gates.

## 23. Sources and evidence

Source snapshots were inspected on 13 December 2026. GitHub links are pinned where implementation state matters. External documentation describes methods and capabilities; proposed architecture, settings and budgets remain this specification's decisions.

- **S01 - Cloud Lab project documentation:** [README at inspected commit](https://github.com/lovisdotio/cloud-lab/blob/f248776f42401642afb877dee238faee870b957b/README.md).
- **S02 - Cloud Lab integration documentation:** [engine README](https://github.com/lovisdotio/cloud-lab/blob/f248776f42401642afb877dee238faee870b957b/engine/README.md); [package metadata](https://github.com/lovisdotio/cloud-lab/blob/f248776f42401642afb877dee238faee870b957b/package.json).
- **S03 - Lithium dependencies and license declaration:** [Cargo.toml](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/Cargo.toml).
- **S04 - Current device and trace-backend policy:** [context.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/context.rs).
- **S05 - Existing cubic clouds and shadow integration:** [clouds.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/passes/clouds.rs).
- **S06 - Existing scene acceleration and frame sequence:** [accel.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/accel.rs); [renderer/frame.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/renderer/frame.rs).
- **S07 - Bounded centimetre GPU path:** [cm_gpu.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/cm_gpu.rs).
- **S08 - Exact hit ABI and diagnostic output:** [layout.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/cm_gpu/layout.rs); [diagnostic.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/cm_gpu/diagnostic.rs).
- **S09 - Surface reconstruction gap and legacy formats:** [1cm-frame-next-slice.md](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/docs/1cm-frame-next-slice.md); [gbuffer.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-render/src/gbuffer.rs).
- **S10 - Lithium notices:** [NOTICE](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/NOTICE).
- **S11 - Default licensing context:** [GitHub: Licensing a repository](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository).
- **S12 - Pinned wgpu capability declarations:** [wgpu 30.0.1 Features](https://docs.rs/wgpu/30.0.1/wgpu/struct.Features.html).
- **S13 - Vulkan RT architecture:** [Khronos Ray Tracing guide](https://docs.vulkan.org/guide/latest/extensions/ray_tracing.html).
- **S14 - Dynamic atmosphere method:** [Hillaire, A Scalable and Production Ready Sky and Atmosphere Rendering Technique, EGSR 2020](https://diglib.eg.org/items/8a3e5350-18b3-46bd-9274-3add5af88c75).
- **S15 - Immersive cloud research:** [Nubis 3, SIGGRAPH 2023 Advances in Real-Time Rendering](https://advances.realtimerendering.com/s2023/).
- **S16 - Volume transmission:** [PBRT 4e: Transmittance](https://pbr-book.org/4ed/Volume_Scattering/Transmittance).
- **S17 - Heterogeneous media and bounds:** [PBRT 4e: Media](https://pbr-book.org/4ed/Volume_Scattering/Media).
- **S18 - AABB/traversal semantics:** [Khronos Ray Traversal specification](https://docs.vulkan.org/spec/latest/chapters/raytraversal.html); [ray query extension](https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_ray_query.html); [AS extension](https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_acceleration_structure.html).
- **S19 - Device and native access contracts:** [wgpu 30.0.1 Device](https://docs.rs/wgpu/30.0.1/wgpu/struct.Device.html).
- **S20 - Denoiser scope:** [NVIDIA NRD documentation](https://github.com/NVIDIA-RTX/NRD).

- **S21 - Requested discharge reference:** [triggered-discharge README at inspected commit](https://github.com/diluuuu10/triggered-discharge/blob/b04e70417bec5c4b629eb5e10832926af8b75baf/README.md); feature documentation only, not implementation reuse or performance validation.
- **S22 - Dielectric breakdown foundation:** [Niemeyer, Pietronero and Wiesmann, Fractal Dimension of Dielectric Breakdown, PRL 1984](https://journals.aps.org/prl/abstract/10.1103/PhysRevLett.52.1033).
- **S23 - Adaptive field-driven lightning:** [Kim and Lin, Fast Animation of Lightning Using an Adaptive Mesh, TVCG 2007, author project](https://www.tkim.graphics/FAST_LIGHTNING/); [author-hosted paper](https://www.tkim.graphics/FAST_LIGHTNING/lightning_tvcg_2007.pdf).
- **S24 - Bidirectional/floating leader interpretation:** [Mazur and Ruhnke, Determining leader potential in cloud-to-ground flashes, 2002](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2001GL014159).
- **S25 - Flash classes and development:** [NOAA/NWS, Types of Lightning Flashes](https://www.weather.gov/safety/lightning-science-types-flashes); [Initiation and Leaders](https://www.weather.gov/safety/lightning-science-initiation-leaders).
- **S26 - Heidler-family current approximation:** [Javor et al., Application of Genetic Algorithm to Estimation of Function Parameters in Lightning Currents Approximations, 2017, Section 2](https://onlinelibrary.wiley.com/doi/10.1155/2017/4937943). Numerical peak normalization in this specification is an explicit design choice.
- **S27 - MTLE engineering model:** [Rachidi et al., Effect of vertically extended strike object on the distribution of current along the lightning channel, 2002, Section 2 and Table 1](https://agupubs.onlinelibrary.wiley.com/doi/10.1029/2002JD002119). Graph arclength/branch allocation is the proposed extension.
- **S28 - Distributed thunder and source limitations:** [Bestard et al., Acoustical Power of Lightning Flashes, 2023](https://agupubs.onlinelibrary.wiley.com/doi/full/10.1029/2023JD038714).
- **S29 - Thunder travel and rolling sound:** [NOAA/NWS, Understanding Lightning: Thunder](https://www.weather.gov/safety/lightning-science-thunder).
- **S30 - Sound speed:** [NASA, Speed of Sound](https://www.nasa.gov/aeronautics/aeronautics-stem/bga/speed-of-sound-interactive/).
- **S31 - Perceptual thunder synthesis evaluation:** [Fineberg, Walters and Reiss, Advances in Thunder Sound Synthesis, 2022](https://arxiv.org/abs/2204.08026).
- **S32 - Real-time callback restrictions:** [PortAudio, Writing a Callback Function](https://portaudio.com/docs/v19-doxydocs/writing_a_callback.html); used for general callback constraints, not as a claim that Lithium uses PortAudio.
- **S33 - Existing audio ownership and voice contract:** [lithium-audio/lib.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-audio/src/lib.rs); [voice.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-audio/src/voice.rs).
- **S34 - Existing mixer and resource settings:** [kira_mixer.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-audio/src/mixer/kira_mixer.rs); [settings.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-audio/src/settings.rs).
- **S35 - Audio coordinate migration:** [frame.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-audio/src/frame.rs).
- **S36 - Acoustic query/scale migration:** [acoustics/ray.rs](https://github.com/Officialy/Lithium-Voxel-Engine/blob/c38ec36b8f32078ee82e1ad33dc029f223a90de4/crates/lithium-audio/src/acoustics/ray.rs).

End of specification.
