# 01 · Source audit and migration evidence

## Input and limits
The supplied `crates.zip` contains the `crates/` subtree of Lithium. It has 11 crates: app, audio, content, core, entity, gen, net, render, server, sim, stream. The source snapshot was extracted and inspected read-only. The root Cargo workspace/lock, external docs referenced by comments, content pack and VoxelFluids repository are not in this input. No builds, engine tests, GPU runs or source edits were performed. The archive's SHA-256 and complete file inventory are in `source-manifest.tsv` and `source-info.txt`. File paths below relative to `crates/`. Line references refer to this snapshot only. Additional lexical candidates in `unit-audit.tsv` are a scan, not verified defects. `test-inventory.tsv` lists existing test-bearing source paths and test annotations, not executed tests.

| Source evidence [S] | Observed behaviour | Migration consequence |
|---|---|---|
| `lithium-core/src/consts.rs:9–51` | VPM16, brick8, chunk64, MAX_LEVELS8; world limit ±134M metres with i32 margin assertion; 8 also packed hardware/stream limit | typed i64 coordinates; audit level bits, not just change constant |
| `lithium-core/src/coords.rs:29–160` | metre conversions to IVec3; anchor lattice 16*1024 and divisibility assertion at 85–86; floor splits | explicit local/global types, remove global lattice dependence |
| `lithium-core/src/brick.rs:24–33` | Brick 576B, align64, occupancy + byte materials | adaptive codecs compare actual allocated bytes |
| `lithium-core/src/chunk.rs:17–25` | ChunkData 2112B including brick refs and mask | region hierarchy independent render page |
| `lithium-core/src/refs.rs:6–99` | tagged empty/uniform/pool; chunk UNLOADED separate, coarse fallback | preserve semantic distinction; versioned virtual handles |
| `lithium-core/src/config.rs:53–185` | sim margin max32, default sim reach96m, default brick capacity2.5M, default window31 | independent simulation anchors, byte cap |
| `lithium-core/src/level.rs:1–38` | toroidal clipmap windows | keep as derived optional cache |
| `lithium-core/src/lod.rs:1–11` | any-child solid, nonair majority, liquid special majority | separate conservative bounds and visual coverage, no LOD physics authority |
| `lithium-render/src/gpu_world.rs:1–11,73–79` | shared CPU/GPU indices, dirty runs, brick-before-chunk upload, unloaded until safe, upload budget64MiB /4ms | preserve safe ordering; independent virtual pages and fence retirement |
| `lithium-render/src/accel.rs:1–24,51–64` | per chunk BLAS/per brick AABB, TLAS mask per LOD, custom 24bit data, incremental rebuild | macro region AS experiment, no 12-level mask assumption |
| `lithium-render/src/memory.rs:1–16` | fixed pool estimates, warns above safe share | hard resource budgets and fallback instead of warning-only design |
| `lithium-stream/src/requests.rs:1–6,20–63` | bit per window slot, nearest-first ring priority | retain CPU prefetch source, add feedback and age fairness |
| `lithium-gen/src/builder.rs:1–12` | dense 64³ scratch | hierarchical classifier and leaf batches |
| `lithium-core/src/object.rs:1–25,69–97` | object grid up to 4 chunks per axis, current physical max16m, 4096 voxels/m³ | object-local sparse geometry; mass unit fixes; physical size limits |
| `lithium-core/src/water.rs:1–21` | water level presentation, simulation owns fills; levels not hashed/saved here | do not migrate presentation as mass authority |
| `lithium-sim/src/water/mod.rs:1–21,37–87` | still bodies, moving columns/streams, integer 1024 fill units and ordered iteration; ledger categories including displaced and parked | dormant concepts retained; external solver adapter and policy changes explicit |
| `lithium-sim/src/water_api.rs:1–4` | simulation water API, save/absorbed/core step/render/settle | inventory all existing consumers before extraction |
| `lithium-core/src/destruct/` | existing connectivity/fracture/grain/debris/wear/structure modules and tests | preserve useful algorithms and behavioural tests; don't assume destruction absent |
| `lithium-core/src/save/`, `lithium-net/src/` | save and network module sets present | inspect exact protocols in R0, version compatibility decisions |

## External status [U], not verified
User-provided VoxelFluids description: adaptive solver, no solids/drains/sources or GPU adaptation yet, ~117ms on 1600-face dam break, ~400–500ms on 77k faces. Later pasted session report claims commits `32894d8` and `5d38ca7`, transport budget8, energy budget16384, 65 tests/preview passed and deep-grid submissions <=28ms. These are reported results, not reproduced. Verify actual commits and approval, exact metrics and exclusive GPU ownership before using. Existing Lithium water docs described by user are not included; source comments independently corroborate dormant bodies and integer ledger, but not every claim about current runtime determinism. The full source tree has extensive tests; only lexical inventory created here.

## Migration dependency map
Core coordinate/material/geometry APIs feed gen, stream, render, entity, sim, net, audio, app and server. Start with low-level contracts and adapters; map call sites and tests, then replace implementation. Render shader constants and GPU layout change in lockstep with Rust serialization. Hardware acceleration and streaming priority keys embed LOD count. Old water affects core display attributes, sim, render water/spray, entity buoyancy/swimming, audio, gen river/ocean and save. Do not just delete modules; add a disabled-fluid profile and interface adapter, then retire after F5. Root pack and docs needed for full unit audit. No source code included in bible beyond newly authored illustrative snippets.
