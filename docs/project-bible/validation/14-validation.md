# 14 · Verification and validation master plan

## Philosophy
Verification: does the implementation satisfy its discrete contract? Validation: does it approximate intended physical/visual behaviour at acceptable error? Performance: is it fast enough at defined quality? Treat these as independent gates. Exact ledger alone doesn't prove correct physics, and visually pleasing screenshots don't prove correct geometry. Existing source has significant tests but none executed here. `test-catalog.csv` is the initial registry of proposed tests, not results. IDs stable; each row describes setup, procedure and oracle; convert to automated tests and retain raw evidence.

## Test layers
1. Unit/property: pure integer coordinate math, masks, encodings, parser, allocator, ledgers, deterministic material mapping. Thousands of seeded random examples plus fixed boundary values. Dense reference for small regions, no GPU required.
2. Differential: CPU dense vs CPU tree vs GPU tree on identical discrete fixtures/rays, compare material/cell exact and t in metres tolerance. Resolve tie policies up front; ambiguous rays excluded from strict normal equality only by documented rule, never silently. Compare GPU/CPU solver on same topology, report residual and field error.
3. Metamorphic: translation by region lattice, axis permutation, mirror, edit order when commuting, uniform split/merge, save/load, evict/reload, refinement/coarsening, thread count. Same final logical world -> same canonical hash.
4. Integration: edits invalidate all consumers; fluids/geometry atomic transactions; streaming races, device loss, network reorder, persistence recovery. Test cancellation and budget exhaustion intentionally.
5. Physical verification: hydrostatic tank, manufactured pressure solutions, analytic heat slab, rigid mass/inertia, buoyancy, Poiseuille and convergence. Use reference fine solver when no analytic solution; test sensitivity to dt/mesh independently.
6. Performance/reliability: benchmark scenes, 10-minute flythrough/churn, long-running saves and water wake/sleep, pressure tests, GPU time budgets; real device results required.

## Proposed numeric gates [T]
| Metric | Gate / interpretation |
|---|---|
| Coordinates, material, occupancy, canonical encode/decode | exact equality |
| CPU dense vs sparse hit cell/material | exact under defined tie semantics |
| GPU hit cell/material | exact for resident fine fixture excluding explicitly classified boundary ambiguity; report all mismatches and separately test tie handling |
| GPU local hit t | <=max(1e-5 m, 4 ULP of expected local t in f32); long-distance/coarse precision separately bounded |
| Face aperture and solid volume aligned | exact integer count |
| Authoritative ledger | zero integer discrepancy; no negative owners or over-capacity |
| Floating fluid mass before correction | initial relative <=1e-6 per closed step and <=1e-4 cumulative/1000 steps, adjust to actual solver precision by evidence |
| Pressure solve | relative residual <=1e-5 CPU reference, <=1e-4 GPU initial; physical divergence RMS <=1e-3 s^-1 for test fixture or declared scale-specific tolerance |
| Closed wall leakage | exactly no face connectivity/flux, not merely small mass error |
| Hydrostatic rest | max speed <=1e-3 m/s after 10 s, mass exact ledger; refine tolerance by solver |
| Mass/inertia analytic | <=1e-8 relative CPU double for exact cuboids; discretized spheres compare dense voxel reference |
| Render LOD | p95 silhouette error <=1 px on agreed camera/scene, report thin-feature cases separately |
| Save/replay geometry | canonical hash exact across thread counts, after eviction and checkpoint |
| Latency | p95 frame <=16.67 ms target; p99 <=25 ms target on reference preset; no claimed pass until measured |
| Fluid interactive | sustained >=1 simulated second/wall second at agreed workload; target 2–5 ms amortized GPU/frame and render p99 gate |

Pressure residual uses ||Ap-b||/max(||b||, epsilon) with specified norm and gauge; for b=0 check absolute residual. Divergence normalized by open volume, excluding cells explicitly merged (test merged control volume instead); don't hide small cells from metrics. Relative error denominator robust when reference zero. Record tolerance version. These are first proposed thresholds, not assertions about current code or external solver. If infeasible, investigate before weakening; record ADR with alternative threshold and impact.

## Reproducibility and traceability
Every test has ID, linked requirement/hypothesis, deterministic seed, fixture definition and expected result. CI tiers: per-commit CPU fast, nightly CPU exhaustive/fuzz, opt-in dedicated GPU smoke, scheduled GPU benchmarks only when exclusive device available. CI must not require physical GPU for every change. GPU runners record actual features, skip unsupported optional backend with explicit reason; software fallback remains required. Use fixed RNG seeds for regression and rotating fuzz seed archived on failure. Save failing minimal repro, not only screenshots. Canonical test data under `tests/fixtures` in future repo; avoid large binaries unless necessary and licensed. Include deterministic JSON summary and artifacts paths. Test file placement proposed, not actual commands; use actual Cargo workspace once available.

## Mandatory pathological cases
All-empty/all-solid world, checkerboard full volume, extremely sparse single voxel, mixed nonair binary material, palette threshold transitions, hash collision injected, same brick shared then edited, huge coordinates and negative boundaries, sealed internal wall in coarse fluid cell, tiny cut cell, arbitrary rotated object, pressure graph disconnected nullspaces, edit during GPU in-flight, teleport while queue saturated, save interrupted after journal before manifest, source/drain at world boundary, water in sealed cavity displaced by placement, unsupported adapter, malformed network packets, worst-case vegetation and repeated procedural structure seams.

## Failure triage
First reproduce with seed/commit; classify contract vs numerical vs performance vs resource/unsupported. Reduce to smallest fixture; compare dense/CPU reference and inspect revisions. Don't tune tolerance to hide real bug. Preserve failing test, add regression, isolate fix in separate commit. If GPU hangs, record last submission/adapter and reduce test workload; no repeated uncontrolled GPU runs. Device loss should not corrupt CPU world. Regression severity: P0 corruption/authority/mass leak/security, P1 incorrect collision/geometry/solver instability, P2 unacceptable latency/memory, P3 visual/diagnostic. P0/P1 block integration; P2 blocks target preset; P3 may defer with documented impact.
