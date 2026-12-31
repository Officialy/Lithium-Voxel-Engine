# 00 · Design charter and requirements

## 1. Product definition
Lithium is to remain a voxel engine, not a triangle game with decorative voxel textures. Geometry consists of discrete axis-aligned centimetre cells in world/object space. Exact occupancy and material at any valid cell must be recoverable from a pinned generator definition plus persisted edits, or from explicit lossless data. Arbitrary rotations of dynamic voxel objects need not align with the world grid until stamping; resampling on stamp is an explicit lossy operation with preview and acceptance. Render LOD, procedural surface shading and water are derived representations. A screenshot can lie about subpixel detail; an authoritative pick, save or collision must not silently do so.

## 2. Requirement hierarchy
MUST = correctness or interface guarantee. SHOULD = initial engineering default; deviation requires a record. MAY = experiment. Targets marked [T] are unmeasured. In conflicts, exact geometry/conservation/data integrity outrank frame rate, followed by responsiveness, fidelity and memory efficiency. A world outside residency may be unavailable for immediate simulation, but is not automatically air or solid. Fail explicitly rather than corrupt data.

| ID | Requirement | Verification |
|---|---|---|
| G-01 | Exactly 100 cells per metre on each axis; half-open discrete cells | coordinate oracle + Rust properties |
| G-02 | Global signed 64-bit centimetre coordinates; bounded checked arithmetic | boundary and negative-coordinate suite |
| G-03 | Exact logical occupancy/material after arbitrary edit, reload and eviction | dense oracle, replay and save hashes |
| G-04 | Unknown/nonresident distinct from air; no destructive query based on LOD | query status and edit transaction tests |
| G-05 | Identity and version of procedural baseline pinned per world | migration/generator mismatch tests |
| G-06 | Independent render, simulation, fluid and storage resolution | cross-subsystem tests |
| G-07 | CPU authoritative geometry; render cache never authoritative | differential tests |
| G-08 | Physical-unit gameplay definitions independent of voxel scale | migration golden scenes |
| G-09 | Bounds, materials and attributes obey canonical serialization | format and fuzz suite |
| R-01 | Software GPU traversal supported as baseline | adapter and shader validation |
| R-02 | Stable coarse fallback; no uninitialized pointer reads or visible stale removed geometry under stated consistency policy | residency race tests |
| R-03 | Configurable LOD through at least 2 km nominal visibility, longer as stretch | flythrough suite |
| R-04 | Budget-driven residency with explicit failure mode | pressure tests |
| R-05 | [T] 1080p/60 FPS on 8 GiB reference class, quality preset stated | measured full-frame latency |
| S-01 | Atomic edits, deterministic ordering and explicit transaction outcomes | concurrent edit tests |
| S-02 | Independent active-region scheduling and physical-unit physics | analytic fixtures |
| S-03 | Fine collision where required; safe incomplete-query handling | tunneling and missing-data tests |
| W-01 | Water volume/accounted mass conserved across representations and topology changes | ledger audit |
| W-02 | Impermeable centimetre solids; no spurious connectivity across subcell walls | thin-wall suite |
| W-03 | Fluid solver may be nondeterministic; authoritative replication policy explicit | cross-device network tests |
| W-04 | No integration until stand-alone solver supports solids, sources/drains and robust adaptation | independent gates |
| N-01 | Stable world IDs and versioned protocol; no runtime GPU address on wire | golden codecs |
| P-01 | Atomic durable save, corrupt-record detection, no silent generator drift | fault injection |
| E-01 | All performance claims tied to commit, seed, settings and timings | reproducible artifacts |

## 3. Scope and priorities
**Core milestone:** exact geometry, edits, compressed Tree64 prototype, CPU reference traversal, software GPU backend, versioned persistence, and bounded cache. **Next:** adaptive LOD, hierarchical generation, content conversion, objects and simulation. **Parallel external track:** VoxelFluids standalone readiness; design adapters now, do not fork the solver accidentally. **Later:** hardware ray-query hybrid, cross-region dynamic objects, advanced GI, hydraulic network, GPU topology mutation, fully coupled moving-solid pressure. Non-goals for first playable milestone: backwards-compatible saves, identical old world seeds, bit-identical GPU physics, global 1 cm fluid simulation, path-traced film-quality lighting at 60 FPS, custom engine replacement in Vulkan before demonstrating a wgpu limitation.

## 4. Working reference configuration [T]
- Reference GPU: RTX 3070 Ti class 8 GiB; CPU Ryzen 9 3900X class 12C/24T; 64 GiB RAM. Record actual adapter/backend/driver, thermals, power, feature limits; do not infer availability from model.
- 1920×1080 internal resolution, fixed vertical FOV 60°, first baseline direct lighting and one primary ray/pixel; separately test GI, transparency, water and upscale. 60 FPS target is 16.67 ms inclusive GPU frame budget with CPU overlap measured independently.
- Initial geometry render pages 64³ samples at power-of-two spacing; authoritative region root 512³ cells / 5.12 m; 8³ leaf, 4³ fanout. Page definition is not a physical allocation or required streaming chunk.
- 12 render LOD indices 0–11 as candidate; no bit-packed 8-level assumption. Coarse views are optional derived caches. Multiple independent simulation anchors; far-region geometry never requires a resident full-resolution cube.
- Budget starts with max 6.4 GiB engine-side planned allocation on nominal 8 GiB device, dynamically reduced using actual limits and pressure. No assumption that 6.4 GiB is actually allocatable. Hard failures must downgrade quality or decline workload.

## 5. Quality of evidence
No numbers in this charter are achieved benchmarks. The existing source is evidence of architecture, not correctness or runtime speed. Treat published research as motivation and techniques, not proof they work for mutable material-rich game geometry. Every speculative optimisation has a negative control and rejection criterion. The VoxelFluids reported 117 ms / 400–500 ms, budget 8/16384 and 28 ms submission data [U] describe an external project and must be reproduced in its own environment.

## 6. Design vocabulary
Cell: exact geometry address. Brick: leaf block. Node: spatial aggregate with occupancy and child references. Region: stable world-space root. Page: independently resident byte allocation; may hold multiple nodes, brick payloads or derived samples. LOD: rendering approximation scale. Simulation leaf: control volume, not a solid cell. Revision: monotonic mutation identity scoped to a region; epoch: lifetime of a snapshot or publication. Resident: payload accessible in specified cache. Dirty: changed since derived cache revision. Unknown: cannot answer without materialisation. Dormant: exact or parametrically reconstructible fluid mass not actively integrated. A GPU cache miss is not a gameplay fact.
