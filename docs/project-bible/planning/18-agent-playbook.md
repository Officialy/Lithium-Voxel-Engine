# 18 · Implementation agent playbook

## Mission prompt
You are implementing Lithium's 1cm hard fork. Read README, charter, source audit and the relevant subsystem spec, tests and ADRs before modifying code. Exact geometry is a CPU-authoritative contract. Derived LOD/residency/simulation may adapt independently. Preserve deterministic geometry, check revisions, never treat unknown as air in authoritative queries. Do not modify external VoxelFluids unless explicitly authorized and exclusive ownership confirmed. No claimed tests or performance without logs.

## Workflow per work package
1. Inspect actual workspace, git status/branch, lockfile, current changes and relevant source. Respect existing uncommitted work. Identify dependency boundaries, tests and unit/scale assumptions. Do not copy generated snippets verbatim without adapting types.
2. Write short change plan with linked requirement, ADR and test IDs, concrete acceptance oracle and affected crates. Record contradictions between bible and code; source is current behaviour, bible is proposal, user decision resolves scope.
3. Add failing test or minimal reproducible fixture, then smallest implementation. For high-risk changes use separate branch/feature flag and preserve baseline. Validate integer overflow, negative coords, missing-data, memory and threading. Do not remove correctness guards to increase FPS.
4. Run targeted CPU tests, compile dependent crates, check shader parsing and ABI. Full workspace tests at gate. GPU tests only on exclusive device, with actual driver/features recorded. Never run repeated expensive CI/GPU jobs without need. If unavailable, state unrun and why.
5. For performance changes run B-scene benchmark controlled conditions; archive raw data and quality checks. No optimization accepted with failed correctness. Distinguish CPU submit vs GPU time vs full frame; distinguish simulation step wall time vs simulated dt.
6. Update evidence log, ADR status and remaining blockers. Commit coherent code+tests+docs; describe exact changes, command outputs, known flaws and rollback. Never say complete if tests not run. Do not silently change targets or turn off failing tests.

## Suggested package backlog
- WP01 units schema + generated constants; WP02 coordinate types/negative roundtrip; WP03 source unit audit and content schema; WP04 leaf codecs and canonical hash; WP05 allocator accounting; WP06 Tree64 root/branch + dense oracle; WP07 COW edits and exact counts; WP08 ray DDA CPU; WP09 GPU layout and decoder; WP10 GPU traversal parity; WP11 immutable page publication; WP12 feedback and LOD; WP13 generator classifier; WP14 content conversion; WP15 object mass and physics; WP16 connectivity; WP17 save/journal; WP18 network/replay; WP19 benchmark optimization; WP20 fluid external readiness review; WP21 static solid API/portal tests; WP22 displacement transactions and ledger; WP23 dormant/active coupling; WP24 moving boundary; WP25 fluid replication. Dependencies align with roadmap, split further as needed.

## Definition of done
- Linked tests pass (or explicit approved skip of optional feature); no P0/P1 known regression.
- Rust/WGSL layout verified for affected types; public API docs describe units and error semantics.
- Source and derived cache ownership clear; lifetime and concurrency review complete.
- Reproducible evidence with git commit and commands; performance claim includes settings and raw data.
- ADR deviations recorded, no unintended scope expansion, no external repo touched without authorization.
- User-visible summary names blockers and what was not measured.
