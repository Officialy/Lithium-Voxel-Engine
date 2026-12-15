# R3 — exact CPU Tree64 prototype

Status: isolated CPU implementation candidate with an explicit bounded
[GPU export consumer](1cm-gpu-snapshot.md). Additional mixed-fill tests and
exact CPU ray traversal are recorded in [the CPU review checkpoint](1cm-review-checkpoint.md).
Full runtime integration remains pending.

## Data model

512³ region, 4³ child branches, three branch levels, 8³ compressed leaves. A sparse BTreeMap directory has explicit materialized roots; absent root is Pending, not air. Within a materialized region all cells are known. Uniform subtrees inline a u8 material; mixed leaves share the R2 interner. The CPU branch uses a u64 exception mask, explicit default uniform material, rank-packed children, cached non-air count and shared lifetime budget. Default is most frequent uniform child, tie lowest ID, zero when no uniform children. All uniform children collapse. Missing exception bits inherit the default, not necessarily air; this differs from the bible's original proposed presence-only mask. The implemented GPU export preserves the exception/default semantics in its separate ABI. Partially valid edge regions may contain inaccessible out-of-domain cells; public integer query and edit coordinates enforce world bounds.

## Queries and writes

Exact point lookup, uniform root classification and bounded half-open integer non-air count. Whole-subtree counts use cached totals; partial uniform intersections use integer volume and partial leaves use masks. Work allowance counts intersected nodes/regions, each partial leaf at most 512 cell checks. Unknown region or budget exhausted returns no partial count. Non-air does not imply collision solidity.

Single writer, Arc immutable snapshots and checked expected revision. Explicit fill_region materializes/replaces a whole root without leaf allocation. Cell transaction deduplicates by address (last-write-wins), rejects unknown roots before building, groups by region and child, decodes touched leaves once, stages new roots and publishes only after every allocation succeeds. Old snapshots remain consistent. No-op does not advance revision. Leaf and branch allocations include old+new versions. Failure drops staged allocations; weak index cache metadata may remain. Directory copy on write is O(region count) when snapshots share the directory; branch limits count allocations, not bytes. Region cap bounds the current directory only, not the number of historical directory snapshots. Edit cap bounds input cells, not total heap. No physical arena, durable journal, prepared edit handles, procedural evaluator, unknown subtrees inside materialized roots, region eviction, attribute planes or collision predicate yet.

The independent [CPU ray query](1cm-ray-traversal.md) now finds first non-air
geometry with exact cell/face ownership and explicit unknown/work outcomes.
Its private `ray_block` adapter reads uniform subtrees without exposing
storage nodes or cloning snapshot handles.

## Verification

Ten new standalone/Cargo tests: unknown/air/uniform root, isolated far corner and collapse, seam and snapshot lifetime, conflict and branch-budget rollback, leaf-budget rollback and region/edit cap, bounds and work budget, 65,536 rank comparisons, 10,000 seeded edits with dense cell and box count differential checks, hierarchical 1 m cube and 1 cm wall removal, and cross-region fill rollback. Previous R0/R1/R2 hosted CPU checks passed; R3 acceptance remains open until tests and further storage/persistence/geometry work. The test catalogue remains unchanged because many rows have broader scopes than this prototype.

Two additional tests in `cm_tree/fill_tests.rs` compare 216 mixed fill/edit
transactions against three dense 8,640-cell fixtures, including negative,
128 cm and 512 cm boundaries. They retain 18 historical snapshots and check
every insufficient work allowance for an atomic partial multi-region fill.
Seven export regression tests additionally cover deterministic root/child
ordering, nonzero defaults, codec-byte preservation, snapshot metadata after
source drop, exact/insufficient budgets and global window bounds. Three generation tests additionally check callback order, admission,
snapshot isolation, reuse, uniform collapse and rollback. The tree modules
now have 22 tests. Durable snapshots, procedural overlays and measured
traversal and memory tradeoffs remain open.
Runtime integration still requires the target baseline and relevant gates.

## Bounded snapshot export

`TreeSnapshot::export` performs a read-only admission pass followed by a
complete owned copy. `ExportLimits` independently caps roots, branches,
child references, leaves and canonical leaf bytes. The snapshot pins its
registry fingerprint; the export retains it together with revision and an
integer region-aligned window. Unknown roots and branch default/exception
semantics are preserved. `TreeSnapshot::export_shared` returns the same
arrays except that identical canonical leaves share one index, so leaf
limits count distinct leaves. In the [B03 forest](1cm-b03.md) it reduces
5,228,800 copied leaves to 3,426. `TreeSnapshot::export_compact`
additionally gives identical branch subtrees one index: a branch is
identified by its default material, mask and interned child references,
so indices follow post-order of first occurrence and every limit except
`roots` counts distinct records. The interner retains a key per distinct
branch and leaf. It needs no address table for repeated occurrences.
In the B03 forest it reduces 172,518 branches to 3,034, and in the
[B04 city](1cm-b04.md) 238,587 to 3,331. Partial world-edge regions are rejected
by this window API. Exported records are neutral CPU data; `lithium_render::cm_gpu`
packs the separate V1 GPU representation. See [the complete export and GPU
contract](1cm-gpu-snapshot.md).

## Whole-region generation

`TreeWorld::generate_region` builds one complete root. It visits 266,305
nodes in depth-first order, taking x first at each 4³ subdivision.
For each of the 262,144 leaf minima, the callback returns one 8³ block
of material IDs in `x + 8*y + 64*z` order. Minima are relative to the
region and measured in centimetres. As with a uniform fill, a partial
world-edge region can contain inaccessible cells.

A revision conflict, lack of directory space or fewer than
`REGION_GENERATION_WORK` visits prevents generation before the first
callback. This allowance bounds calls, while the provider controls the
work per call. Mixed leaves are interned, uniform subtrees collapse,
and unchanged children retain their allocation. An existing identical
root keeps its revision. Generating all air for an absent key publishes
a known root. The old and staged roots both count against live budgets.
On allocation refusal the staged tree drops and the directory stays
unchanged. Callback side effects cannot be rolled back. There is no
per-cell edit list and the point transaction cap does not apply.

The [B05 example](1cm-b05.md) generates two complete region fixtures
and checks the actual cost of their exported representations.

## Hierarchical fills

`fill_box` replaces fully covered subtrees with inline uniform material, descends only into partly covered children and decodes boundary leaves. It uses the same staged root publication and revision checks as cell edits, but has a caller-supplied node visit allowance rather than a cell-list input cap. A full two-region fill (268,435,456 addressed centimetre cells) takes two root visits, with no mixed leaves or branches. This is an algorithmic property tested by the new fixture, not a wall-clock performance result. A partial leaf visit performs at most 512 cell writes; no-op fills preserve revision. Missing regions and exhausted work/leaf/branch limits return errors without publishing any staged roots. A 100³ cube and one-centimetre cut test verifies exact integer volume, neighboring material and old snapshot retention.

## Hosted validation evidence

[Run 48431549437](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48431549437) for commit `6ddd2995b6cd97d7ecb92ef4d3e4626370fce325`: 36 standalone tests passed, zero failures, including all eight initial tree tests. Two compiler warnings (unused import and deprecated atomic fetch_update on Rust 1.100.1) were addressed in subsequent commits by using scale constants and a compare-exchange loop compatible with the existing toolchain. [Run 48431766994](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48431766994) also passed all 38 standalone tests, including both hierarchical fill tests. Integrated Cargo checks are tracked separately.

[Run 48431877296](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48431877296)
at `b05f47ff8c4750c0d777db19a976aaea08d2cb66` completed successfully in both
jobs: all 38 foundation tests passed standalone and in targeted Cargo
execution, and the headless generated-scale WGSL check passed. Those tests
did not include full-branch formatting or Clippy; the subsequent review
closes that verification gap and expands the CI job.
