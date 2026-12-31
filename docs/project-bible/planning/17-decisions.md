# 17 · Architecture decision register and risk ledger

All entries proposed unless explicitly marked source evidence. Approval required before implementation changes with broad impact. Status can transition Proposed -> Accepted -> Superseded/Rejected with dated evidence. Do not treat this file as user approval of untested budgets.

| ADR | Proposal and rationale | Alternative / rejection trigger | Gate |
|---|---|---|---|
| 001 | exact cm and i64 global, local GPU coordinates | 1/128m power-of-two not exact cm; i32 restricts world | R1 |
| 002 | 512³ root/Tree64/8³ leaf candidate | SVO, flat brickmap, hybrid; choose by H01/H05 | R3 |
| 003 | adaptive palette lossless encoding, COW leaf dedup | raw fixed bricks, subtree DAG; benchmark churn and decode | R2/R3 |
| 004 | CPU authoritative deterministic geometry, GPU cache independent | GPU authority would change replay/network and headless | R4/R5 |
| 005 | virtual residency by bytes, fence-safe snapshots | direct mirror retained benchmark; simplify if smaller scene viable | R5 |
| 006 | 12 dyadic render LOD candidate, no global masks | fixed windows, screen-space adaptive with clipmap assist | R6 |
| 007 | procedural baseline version + exact sparse overlays | baked all geometry; use when generator cannot be preserved | R7/R9 |
| 008 | physical-unit content, no old save compatibility | optional lossy importer later, user opt-in | R1/R7 |
| 009 | independent simulation grids and exact collision query | full 1cm simulation infeasible; refine when physical need | R8 |
| 010 | dormant water retained, external VoxelFluids gate | legacy dynamics or water off until ready | F4/F5 |
| 011 | exact aligned cut-cell counts AND portal connectivity | fractions-only leaks; multi-control-volume later | F5 |
| 012 | integer nL accounting + floating solver residual tracking | old per-voxel fill; choose unit and bounds with actual external API | F1/F5 |
| 013 | sealed displacement reject transaction initially | compressibility/overflow explicit physical reservoir later | F5 |
| 014 | server-authoritative fluid, checkpoints for replay | lockstep deterministic CPU only if demonstrated | F7 |
| 015 | hardware ray queries optional macro AABB | per-brick/region software; choose measured | R10 |
| 016 | 8GiB reference class, quality and memory budget negotiated | lower target or presets; measured gate | R0/R10 |
| 017 | no unapproved external solver edits or concurrent GPU workloads | coordinate ownership first | all |

## Risks (severity × likelihood qualitative)
| Risk | Severity | Likelihood | Mitigation / evidence owner |
|---|---|---|---|
| Worst-case mixed volume still huge | High | High | B05, cap + reject/pending, adaptive render; storage lead |
| Tree pointer chasing slower than flat brickmap | High | Medium | H01, same hit/quality, keep alternative; render lead |
| Palette decode cost and material ID overflow | High | Medium | H02, registry validation and wider IDs; storage lead |
| GPU max binding/feature differences | High | High | probe actual limits, segmented arenas, fallback; render lead |
| Stale GPU data after destructive edit | Critical | Medium | revision/fence publication, invalidation and race fuzz; render lead |
| Generator classifier incorrectly uniform | Critical | Medium | conservative proof or Mixed, enclosed cave tests; gen lead |
| Exact geometry becomes dependent on render cache | Critical | Medium | separate query types and authority; core lead |
| Far-world precision and negative split errors | High | Medium | integer/local rebase suite; core lead |
| Content sizes silently shrink | High | High | physical-unit schema, real pack audit; content lead |
| Structural graph misses remote disconnection | High | Medium | exact fallback and pending state; sim lead |
| Fluid leaks through thin walls | Critical | High without topology | portal graph/refinement, W cases; fluid lead |
| Tiny cut cells collapse timestep | High | High | merge/redistribution experiment; fluid lead |
| Floating correction masks mass/physics errors | Critical | Medium | ledger and residual separate, spatial correction test; fluid lead |
| GPU solver submission short but total slow | High | High | complete step & simulated-time measurement; perf lead |
| Dormant/active handoff duplicates volume | Critical | Medium | transaction ownership, wake/sleep stress; fluid lead |
| External solver incompatible API or unavailable | High | Medium | standalone gates and adapter, defer integration; project lead |
| Save format incompatible/corrupt | Critical | Medium | atomic checkpoint/journal, preserve old saves; net/save lead |
| Agent broad changes break unrelated crates | High | Medium | staged PRs, dependency review, tests and ownership; project lead |

## Open questions to resolve at R0
Actual root Cargo version, wgpu limits and target backends; target world extent/vertical range and material registry size; expected geometry workloads and asset licensing; whether old content must visually match; gameplay priority (construction vs high-frequency destruction vs fluid); CPU/GPU budget shared with other work; external VoxelFluids source and numerical method; server hardware and replay requirement; exact dormant-body representation; target number of concurrent anchors; acceptance threshold for visible delayed edits; whether active fluids mandatory first public release. These are not blockers to design or small CPU prototype. Do not invent answers or silently promote optional theories to requirements.
