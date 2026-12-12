# 13 · Falsifiable theories and experiment registry

An optimisation is not accepted because it sounds advanced. Freeze one baseline, vary one intervention, use same seeds, scene, quality and ray workload; report memory, latency and correctness together. Thresholds below are proposed decision rules, amend via ADR before runs. Run enough repetitions to quantify variance. All experiments currently unrun.

| ID | Hypothesis / intervention | Control and workload | Metric and decision |
|---|---|---|---|
| H01 | Tree64 reduces hierarchy traversal and memory vs existing brickmap at 1 cm | flat brickmap, SVO; flat/cave/forest/checkerboard | exact hit agreement mandatory; prefer Tree64 if p95 GPU trace improves ≥15% on representative mix without >10% memory increase; retain alternative if tradeoff |
| H02 | Palette compression cuts working set substantially | raw576; terrain, city, heterogeneous materials | ≥2× allocated payload reduction median; decode GPU cost <15% trace penalty; no bit errors |
| H03 | Leaf dedup saves repeated structures | same scene without dedup; repeated city vs noisy terrain | unique bytes, hash cost, p99 edit; retain if ≥20% memory saving in relevant workloads with <10% edit overhead |
| H04 | DAG subtree sharing adds benefit beyond leaf dedup | H03; repeated prefab + destructive churn | measure extra memory and COW overhead; reject if little benefit or update latency exceeds target |
| H05 | 8³ leaf balances fetch/skip/mutation | 4³/8³/16³ leaves; boundary vs volume | Pareto memory, step count, p99 edits; select by weighted target scenes |
| H06 | 64 KiB paging balances transfer and overfetch | 16/64/256 KiB, same cache budget | upload amplification, page latency and stalls; choose minimum weighted p95 |
| H07 | GPU feedback improves visible detail vs distance-only | CPU nearest-first, feedback, hybrid; flight and turn | pixel error/fallback %, page latency, requests overhead; hybrid if faster detail convergence without starvation |
| H08 | Screen-space LOD saves memory while retaining quality | distance rings and exact small scene | target ≤1 px silhouette p95 for agreed scenes, stable thin features, no gameplay mismatch; evaluate image errors separately |
| H09 | Coverage summaries outperform any-child visual proxy | any-child and majority; fence/foliage/city | silhouette IoU, temporal flicker, thin-feature retention, shadow bias; conservative skip must stay exact |
| H10 | Macro-AABB hardware traversal beats per-brick AABBs | software Tree64, existing per-brick, macro 8/32/128/512cm | total frame incl AS build, memory, hit parity; choose hardware only where measurable net win |
| H11 | Wavefront/ray sorting improves secondary traversal | inline shaders, same rays/seeds | total GPU time incl queues/sort, memory; ≥10% gain in secondary-heavy workload or defer |
| H12 | Hierarchical classification avoids dense generation | existing scratch builder at matching physical scene | exact cell hash, CPU ms/m² of surface, scratch high-water; ≥3× generation throughput target, no missed enclosed features |
| H13 | GPU procedural cache improves latency | CPU generation with same semantic function | visual parity; exact parity needed if authoritative; CPU/GPU total cost, readback avoidance |
| H14 | Hierarchical connectivity handles destruction cheaply | dense flood fill; bridge, crack, remote support | exact connected components, p99 solve, fallback frequency; no false supported islands |
| H15 | Analytic uniform-node mass properties save CPU | dense enumeration; cube/composite object | mass/COM/inertia tolerance, time and allocations; exact count |
| H16 | Adaptive fluid cells preserve visible motion at lower cost | fine uniform reference; dam, channel, pool | volume-weighted velocity/interface error, wall time per simulated second, leaf count; target ≥4× speed with tolerances |
| H17 | Connectivity-aware cut cells prevent leakage | fractions-only vs forced refinement vs multi-volume | zero cross-wall flux in closed fixture; cost and narrow-gap flow accuracy |
| H18 | Hierarchical occupancy aggregation accelerates cut fractions | brute count on aligned voxel fixture | integer exact counts, p95 query time and invalidation cost; >2× in uniform-heavy scenes |
| H19 | Small-cell merge/redistribution avoids pathological dt | unmodified explicit step on sliver cases | mass, positivity, physical error, max stable dt, pressure residual; no topology violations |
| H20 | Multigrid preconditioning reduces pressure runtime | Jacobi/CG, same residual, same graph | total setup+solve GPU time, convergence, memory; ≥2× in large scenes and no regression small scenes beyond agreed overhead |
| H21 | GPU resident state & dispatch batching eliminate waits | external current solver, one change at time | CPU wait/submit, GPU timestamps, complete-step wall time, frame p99; preserve solver correctness, not just shorter submissions |
| H22 | Dormant bodies + active patches reduce simulation cost | full active lake at matched perturbation | local wave/flow error, wake latency, mass ledger, active leaf count; no artificial boundary reflection above tolerance |
| H23 | Fixed-point transfers keep exact accounting without degrading solver | floating-only accounting; repeated splits/wakes/edits | zero integer ledger discrepancy; correction magnitude and distribution bounded, no negative cells |
| H24 | Hydraulic subgrid model approximates narrow long channels | fine resolved laminar pipe | Q vs analytic Poiseuille in valid regime, pressure head, cost; reject outside applicability |
| H25 | Temporal reuse boosts lighting quality at equal time | no reuse, fixed sample counts and scenes | reference PSNR/SSIM and disocclusion/ghosting, GPU time; no stale geometry artifacts |
| H26 | Multi-anchor budget fairness prevents starvation | single global priority vs quotas+age | worst-anchor exact-data latency, resident bytes, frame p99; no unbounded oldest-request age |
| H27 | Smaller local coordinate domains prevent far-origin ray errors | absolute f32, rebased f32, f64 CPU | hit/material exactness and t error at 134M m; reject absolute f32 |
| H28 | Sparse overlays reduce save/network cost | full region snapshots; sparse vs dense edits | bytes, encode/decode, replay hash, conflict handling; fallback full snapshots when delta larger |

## Experiment record template
- ID, date, owner, hypothesis, source references, code commit, driver and adapter limits.
- Baseline and variant config JSON, seed, scene hash, camera path hash, resolution, samples, simulation dt and quality knobs.
- Correctness gates run first; describe any failed or skipped test. Raw logs, timing CSV, image/depth/material buffer comparisons and profiler captures saved by run ID.
- Warm-up count, repetitions, randomized run order, thermal condition, CPU/GPU overlap, statistical summary p50/p95/p99 and spread. No mixing results from different quality settings.
- Measured result, confounders, rejected alternative, decision: accept / revise / reject / inconclusive. Negative results are deliverables. Update ADR only with evidence. Reproduce on second adapter before defaulting to optional hardware-specific features.
