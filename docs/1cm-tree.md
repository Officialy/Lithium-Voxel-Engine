# R3 — exact CPU Tree64 prototype

Status: isolated implementation candidate; initial standalone tests passed, full runtime integration pending. No legacy rendering, density, simulation or external solver changes.

## Data model

512³ region, 4³ child branches, three branch levels, 8³ compressed leaves. A sparse BTreeMap directory has explicit materialized roots; absent root is Pending, not air. Within a materialized region all cells are known. Uniform subtrees inline a u8 material; mixed leaves share the R2 interner. The CPU branch uses a u64 exception mask, explicit default uniform material, rank-packed children, cached non-air count and shared lifetime budget. Default is most frequent uniform child, tie lowest ID, zero when no uniform children. All uniform children collapse. This deliberately differs from the proposed GPU presence-only mask: missing exception bits inherit default, not necessarily air. No GPU ABI compatibility claimed. Partially valid edge regions may contain inaccessible out-of-domain cells; public integer query and edit coordinates enforce world bounds.

## Queries and writes

Exact point lookup, uniform root classification and bounded half-open integer non-air count. Whole-subtree counts use cached totals; partial uniform intersections use integer volume and partial leaves use masks. Work allowance counts intersected nodes/regions, each partial leaf at most 512 cell checks. Unknown region or budget exhausted returns no partial count. Non-air does not imply collision solidity.

Single writer, Arc immutable snapshots and checked expected revision. Explicit fill_region materializes/replaces a whole root without leaf allocation. Cell transaction deduplicates by address (last-write-wins), rejects unknown roots before building, groups by region and child, decodes touched leaves once, stages new roots and publishes only after every allocation succeeds. Old snapshots remain consistent. No-op does not advance revision. Leaf and branch allocations include old+new versions. Failure drops staged allocations; weak index cache metadata may remain. Directory copy on write is O(region count) when snapshots share the directory; branch limits count allocations, not bytes. Region cap bounds the current directory only, not the number of historical directory snapshots. Edit cap bounds input cells, not total heap. No physical arena, durable journal, prepared edit handles, procedural evaluator, unknown subtrees inside materialized roots, region eviction, attribute planes, raycast or collision predicate yet. No GPU access.

## Verification

Ten new standalone/Cargo tests: unknown/air/uniform root, isolated far corner and collapse, seam and snapshot lifetime, conflict and branch-budget rollback, leaf-budget rollback and region/edit cap, bounds and work budget, 65,536 rank comparisons, 10,000 seeded edits with dense cell and box count differential checks, hierarchical 1 m cube and 1 cm wall removal, and cross-region fill rollback. Previous R0/R1/R2 hosted CPU checks passed; R3 acceptance remains open until tests and further storage/persistence/geometry work. The test catalogue remains unchanged because many rows have broader scopes than this prototype.

Next: region-aligned leaf materialization, explicit ray semantics, durable snapshots and measured traversal/memory tradeoffs. Integrate only after the target-machine baseline and required gates.

## Hierarchical fills

`fill_box` replaces fully covered subtrees with inline uniform material, descends only into partly covered children and decodes boundary leaves. It uses the same staged root publication and revision checks as cell edits, but has a caller-supplied node visit allowance rather than a cell-list input cap. A full two-region fill (268,435,456 addressed centimetre cells) takes two root visits, with no mixed leaves or branches. This is an algorithmic property tested by the new fixture, not a wall-clock performance result. A partial leaf visit performs at most 512 cell writes; no-op fills preserve revision. Missing regions and exhausted work/leaf/branch limits return errors without publishing any staged roots. A 100³ cube and one-centimetre cut test verifies exact integer volume, neighboring material and old snapshot retention.

## Hosted validation evidence

[Run 48431549437](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48431549437) for commit `6ddd2995b6cd97d7ecb92ef4d3e4626370fce325`: 36 standalone tests passed, zero failures, including all eight initial tree tests. Two compiler warnings (unused import and deprecated atomic fetch_update on Rust 1.100.1) were addressed in subsequent commits by using scale constants and a compare-exchange loop compatible with the existing toolchain. [Run 48431766994](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48431766994) also passed all 38 standalone tests, including both hierarchical fill tests. Integrated Cargo checks are tracked separately.
