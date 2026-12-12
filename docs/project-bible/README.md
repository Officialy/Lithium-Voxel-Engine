# LITHIUM / CENTIMETRE WORLD
## Engineering project bible — hard-fork design baseline R0.1
**8 December 2026 · Proposed architecture · Not an implemented or benchmarked release**

### Mission
Build a GPU ray-traced, destructible, centimetre-addressable world engine in Rust/WGSL that scales to kilometre visibility on consumer hardware. A 1 cm cell is the smallest authoritative solid-geometry unit, not a universal render or simulation cell. Preserve exact discrete edits and a deterministic geometry authority; let sparse topology, virtual residency, rendering, fluids, heat and rigid-body simulation operate on different adaptive grids. The new fork may break old saves, content, APIs and wire formats. VoxelFluids is a separately developed candidate fluid engine; keep Lithium's dormant-water and conservation concepts while retiring its old dynamic solver only after a successful compatibility gate.

### Reading order
| Document | Purpose |
|---|---|
| [00 Design charter](architecture/00-charter.md) | Scope, requirements, priorities and non-negotiable invariants |
| [01 Source audit](evidence/01-source-audit.md) | Evidence from supplied crates, baseline limitations and missing artifacts |
| [02 Units and geometry](architecture/02-units-and-geometry.md) | Coordinate contract, exact edits, hierarchy, query semantics |
| [03 Storage](architecture/03-storage.md) | Tree64, leaf encodings, allocator, mutations, DAG and page formats |
| [04 GPU residency](architecture/04-residency.md) | Virtual pages, feedback, synchronization, memory budgets |
| [05 Traversal and rendering](architecture/05-rendering.md) | CPU/GPU DDA, hardware acceleration, LOD, materials and lighting |
| [06 Generation and content](architecture/06-generation.md) | Conservative classification, lazy generation, assets and units |
| [07 Physics and destruction](architecture/07-physics.md) | Collision, objects, fracture, heat, simulation scheduling |
| [08 Water integration](architecture/08-water.md) | Adaptive solver, cut cells, topology, mass, moving solids, dormant bodies |
| [09 Persistence and network](architecture/09-persistence-network.md) | Save schema, replay, authority, migration and replication |
| [10 Contracts](contracts/10-interfaces.md) | Proposed Rust/WGSL ABI, state machines and error handling |
| [11 Mathematical workbook](research/11-mathematics.md) | Scaling, ray error, pressure, conservation and bounds |
| [12 Research dossier](research/12-literature.md) | Linked primary research, evidence boundaries, reading plan |
| [13 Hypotheses](research/13-experiments.md) | Falsifiable theories, controls and decision rules |
| [14 Validation plan](validation/14-validation.md) | Test methodology, scenarios, acceptance gates and reproducibility |
| [Test catalog](validation/test-catalog.csv) | Machine-readable individual cases with procedures and oracles |
| [15 Benchmark protocol](validation/15-benchmark.md) | Performance suite, traces, hardware and regression rules |
| [16 Roadmap](planning/16-roadmap.md) | Dependency order, staged integration and rollback |
| [17 ADR register](planning/17-decisions.md) | Proposed decisions, alternatives, risks and open questions |
| [18 Agent playbook](planning/18-agent-playbook.md) | Implementation workflow and evidence requirements |
| [19 Models and oracle](tools/README.md) | Runnable standard-library Python checks; not engine code |

### Evidence taxonomy
- **[S]** inspected source in `crates.zip`; paths and line numbers refer to that snapshot, not a live checkout.
- **[U]** supplied conversation, including VoxelFluids timing and commit reports; not independently verified.
- **[Rxx]** linked external publication or specification; the research dossier describes what was verified and how it applies.
- **[D]** proposed design, not an existing feature.
- **[H]** falsifiable hypothesis; never report as a measured result.
- **[T]** proposed acceptance target; subject to baseline measurement and explicit approval.

This archive contains original engineering documents, not copies of third-party copyrighted papers. The bibliography links to publications and author-hosted copies where available. No VoxelFluids checkout, GPU, root Cargo workspace, complete pack, or original `docs/` directory was supplied. The source snapshot is not redistributed in this archive; its SHA-256 and a reproducible inventory are supplied. There is no claim that Lithium or VoxelFluids builds or that this design achieves real time.

### First action
Read the charter and audit; run the standalone model/oracle, establish R0 baseline from the complete local checkout, then start the R1 integer coordinate/units contract. Do not simultaneously mutate the separate VoxelFluids checkout or run GPU workloads while another session owns the GPU. The architecture is intended to guide implementation, not authorize unbounded scope creep.
