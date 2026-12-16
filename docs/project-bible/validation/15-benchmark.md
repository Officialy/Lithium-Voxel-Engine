# 15 · Benchmark protocol and scene suite

## Fixed runs
Record git commit, workspace lockfile, build profile, OS, CPU/RAM, adapter/VRAM, driver, wgpu backend, limits/features, resolution internal/display, FOV, samples, LOD quality, shadow/GI settings, cache caps, upload budget, simulation dt, scene seed and generator revision. Build release; distinguish cold start/first shader compile from warmed steady state. Warm 300 frames (or until shader/cache stable), measure ≥1800 frames or 30 s, repeat 5 times with randomized variant order. For streaming cold runs reset documented caches; run same camera timeline and fixed simulated time. Collect raw per-frame data, median and p95/p99, max, 1% low FPS derived from frame durations, CPU wall time and GPU timestamp pass totals. CPU+GPU overlap means sums not necessarily total latency. Report frame pacing. Thermal/power throttling and background GPU workloads recorded. No concurrent VoxelFluids runs without ownership coordination. Baseline at 6.25 cm then 1 cm naïve only in bounded fixtures; don't allocate hundreds of GiB to prove scaling.

## Scene definitions (implement fixtures)
| ID | Scene and physical dimensions | Camera / action | Main metrics |
|---|---|---|---|
| B01 | 120×120 m plane, layered materials | orbit at 2/10/50m | payload histogram, hierarchy skip, surface generation |
| B02 | 2×2 km rolling terrain, caves and ridges | flight 20m/s, horizon | LOD errors, page churn, view reach |
| B03 | 64×64m dense forest, fixed repeated trees | ground walk + rapid turn | thin leaves, dedup, transparency, GPU divergence |
| B04 | 64×64m city 8 blocks, repeated walls/windows | street walkthrough | palette diversity, reuse, silhouette |
| B05 | 5.12m region checkerboard and random materials | interior/exterior rays | worst-case memory and decode, no OOM corruption |
| B06 | 20×10×8m destructible building, 1cm drill/large cut | fixed edit script | edit p50/p99, dirty upload, structural components |
| B07 | 12m long moving vehicle/rigid object | follow + collision | object bounds/AS updates, mass, collision |
| B08 | teleport across 10km and repeated path | 5 teleports, reverse path | time to coarse view/exact tool region, requests and evictions |
| B09 | same B01 translated near world edge | identical local camera | precision and rebase stability |
| B10 | adaptive dam break small/medium/large | 10s simulated | complete step, dt, pressure iterations, mass, leaf/face count |
| B11 | 100×100m dormant lake with 2m active patch | drop object, wake and settle | active count, interface flux, ledger and combined GPU load |
| B12 | cut-cell 1cm wall/channel maze | constant pressure head | leakage, refinement cost, solver divergence |
| B13 | mixed gameplay B03+B06+B10 | run fixed player path | full frame p99 and solver throughput |
| B14 | two separated players/anchors, edits | alternate moves, server load | fairness, bandwidth, memory, exact query latency |
| B15 | lighting temporal stability on edited scene | camera cuts and moving occluder | image error, ghosting, frame cost |

## Metrics schema
`run_id,commit,scene_id,seed,frame,t_wall_s,t_sim_s,cpu_update_ms,cpu_encode_ms,cpu_submit_ms,cpu_wait_ms,gpu_frame_ms,gpu_trace_ms,gpu_lighting_ms,gpu_copy_ms,gpu_as_ms,gpu_fluid_ms,frame_wall_ms,allocated_bytes,resident_bytes,retired_bytes,brick_payload_bytes,node_bytes,request_count,unique_requests,overflow,uploads_bytes,evictions,coarse_pixels,exact_pending,edit_latency_ms,fluid_leaves,fluid_faces,fluid_dt_s,pressure_iters,pressure_residual,divergence_rms,ledger_error_nl,correction_nl`. Some metrics unavailable on backend: null, not zero. Additional per-run quality metrics and config file. Report GPU elapsed per submission vs CPU submit call vs completed wall-time step; don't conflate. Add optional node visits and cache counters only in instrumented runs, since instrumentation overhead biases FPS.

## Performance gate example
16.67ms GPU target allocation [T]: traversal 4.0, direct+GI lighting 4.0, post/history/present 2.0, AS/stream 1.0, fluid 3.0, slack 2.67. These are planning envelopes, not measurements; actual overlap/pass dependencies matter. If no fluid active redistribute; don't exceed total allocated cap. If full frame exceeds budget, lower derived quality/residency and maintain exact CPU correctness. Record actual pressure solver simulated dt/wall time; 3ms/frame target meaningless if simulation advances 1ms each frame. Long-run 10-minute stress: no unbounded cache growth after stable working set, no sustained request starvation, no corruption, mass ledger exact. Repeat under 80% memory cap, low-end adapter and optional hardware ray queries off. For each variant compare quality and memory alongside time. No regression threshold default for unknown baseline; after R0 freeze thresholds, suggested p95 >10% regression requires review with reproducibility evidence.
