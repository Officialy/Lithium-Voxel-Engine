# 16 · Delivery roadmap and stage gates

This is a dependency-ordered plan, not a schedule or estimate. Every revision ends with a buildable checkpoint in the complete local workspace; preserve the legacy baseline in its own branch/tag. No broad rewrite without tests. Gate results are initially NOT RUN. Use feature flags or separate backends to compare, then remove legacy only after parity and measured decision.

| Revision | Work and dependency | Deliverable / exit gate |
|---|---|---|
| R0 Baseline | Recover complete root Cargo.toml/lock, docs, pack, licenses, CI, current branches; isolate worktree; inspect VoxelFluids separately read-only | reproducible build, actual hardware limits, baseline test results, B01–B05/B08 snapshots, old save/geometry fixtures; scope ADR |
| R1 Units | Introduce typed cm/i64 positions, generated constants, adapters, physical units audit, water feature isolation | coordinate tests, negative and far worlds, physical shape dimensions, no unchecked scale literals; small playable legacy-backed scene at 1cm |
| R2 Leaf codecs | canonical stream, palette/bitpack, sparse overrides, counters, alloc classes, dense reference | exhaustive round-trip, mask/ABI tests, memory and edit microbenchmarks; decide global material ID width |
| R3 Exact tree | Tree64 region roots, uniform collapse, explicit unknowns, COW, edit overlays, CPU query and count | dense differential and random edit properties, exact save/evict semantics, compare SVO/brickmap, region seams |
| R4 Software rendering | serialize snapshots, GPU ABI, CPU/GPU DDA, local anchors, simple shading | exact hit parity, GPU validation, image fixtures, benchmark B01/B03/B05; no hardware dependency |
| R5 Virtual memory | page tables, alloc/fence, asynchronous staging, parent publication and device loss | fault injection/races, bounded memory, no stale removed geometry, B08 teleport, explicit fallback |
| R6 Adaptive LOD | derived coarse caches, screen-space policy, feedback queue, prefetch/hysteresis | H07–H09 results, km visibility, quality/stream metrics, exact tool pinning |
| R7 World gen/content | hierarchical classifier, feature ownership, pinned versions, assets/physical migration | exact generation across workers and order, enclosure tests, performance H12, pack audit complete |
| R8 Physics | object-local trees, mass moments, collision/sweep, destruction graph, active sim grids | analytic physics and graph tests, playable build/cut/carry; no silent unknown collision |
| R9 Persistence/network | durable region save, journal, versioned protocol, replay authority, multi-anchor | crash recovery, fuzz, replay hash, multi-client, stable IDs; implement minimum save earlier in R3 |
| R10 Render optimization | hybrid AS, wavefront experiments, temporal lighting | select measured Pareto improvements; baseline 8GiB preset gate with water off |
| F0–F4 External solver | independent VoxelFluids reproduction, solids/sources/drains, adaptive topology, solver convergence, profiling | separate evidence and approval; no simultaneous GPU runs; no integration if failed |
| F5 Water adapter | static cut-cell counts/portals, ownership ledger, dormant bodies, edit transactions | W tests, no leaks, mass and pressure validation, interactive combined budget |
| F6 Moving solids | swept volumes, buoyancy, forces, dynamic topology | piston, floating body, sealed placement and motion tests |
| F7 Fluid net/replay | authority, checkpoints, CPU fallback, visual replication | server tests, cross-device tolerances, reconnect and replay checkpoint integrity |
| R11 Release candidate | full stress, migrations, docs, presets, telemetry, risk review | all P0/P1 tests pass, accepted performance targets or explicit scope change, reproducible artifact |

## Work package discipline
Each package: one owner, explicit dependencies, linked requirement/test IDs, before/after source audit, smallest meaningful patch, tests, benchmark if performance-sensitive, rollback instructions and ADR update. Avoid one mega-commit spanning Rust core, WGSL, save and solver. Schema changes in dedicated commits with golden vectors. Keep API adapters until dependent crates migrate. Prefer feature gates with both code paths continuously compiling. Root workspace absent in supplied archive: do not invent exact Cargo commands until R0. Suggested eventual commands `cargo test --workspace`, `cargo test -p lithium-storage`, `cargo test -p lithium-spatial`, `cargo run -p lithium-app --release -- <actual benchmark options>`; verify actual CLI and package names. New crates optional until dependency review.

## Vertical slices
Slice A: exact 1cm cube, edit one voxel, render, save/reload. B: region with cave crossing seams, compressed tree and resident page swap. C: 2km vista with exact edit near camera and bounded GPU memory. D: construct 1cm wall, detach object, collision and save. E: dormant reservoir with active patch, 1cm wall impermeability, displace on placement, exact ledger. F: two clients and server checkpoint. Each slice demonstrates whole lifecycle, not just microbenchmarks.

## Rollback and recovery
Tag baseline and every accepted gate; keep old saves untouched. If a backend fails correctness, disable feature and preserve CPU truth. If tree loses performance vs flat bricks, retain storage interface and choose hybrid; don't rewrite all consumers. If GPU paging unstable, limit working set and use snapshot uploads while fixing lifetime. If VoxelFluids not interactive, ship core without active 3D water or keep approved legacy/dormant mode; do not force a blocked external dependency onto every build. If GPU ray queries unsupported, software path. If physical content migration incomplete, gate specific assets, not silent scale drift. Reject uncontrolled performance tuning that changes physics or rendering quality without labeling.
