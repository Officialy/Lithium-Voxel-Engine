# Centimetre development — next steps and session handoff

## Standalone tree generator R03 · 15 December 2026

Branch `research/procedural-trees` advances R02 at `2267610`. The published
[implementation](https://github.com/Officialy/Lithium-Voxel-Engine/commit/42d57bf2a5f8660c305d4a1a24d27b6786ba857b)
is `42d57bf2a5f8660c305d4a1a24d27b6786ba857b`, tree
`933d41c112fcdc1717054b5e156681dca890463b`. Fetch verified the exact
staged tree and a clean working directory. This handoff follows as a
documentation-only commit. No merge or force push. The centimetre runtime
branch remains independent. Live terrain remains version 35 at 16 cells/m.

### Crown feedback and results

The [crown study](arbor-crowns.md) documents the clipping defect, new
directional growth rules and reproducible preview commands. The public
regression failed as expected on R02 with zero of 2,108 terminal tips past
the old envelope. It passes on R03. Graph version 2 requires explicitly
regenerating old catalogues. Voxelizer version 2 remains unchanged.

- Rebuilt the six reference specimens and six woodland seeds. The six main
  asset digests match the previously reviewed candidate after workspace
  recovery. Three redwoods preserve exported branches, foliage, bounds and
  six native crops byte for byte apart from graph metadata in the JSON.
- Reviewed fixed-scale leafy and bare crowns, three directions, plan view
  and six seeds. Checked the offline viewer in Chromium at desktop and phone
  widths. The standalone evidence pack also includes a searchable catalogue.
  Exporting 500 filtered recipes preserved their fields, and one downloaded
  recipe reproduced its geometry digest with the Rust exporter.
- The [release audit](arbor-generator.md#actual-10000-graph-audit) with
  `--count 10000 --seed 20261214 --validate-only` validated 5,001 oaks and
  4,999 redwoods with distinct skeleton and asset hashes in 215.9 s.
  Mean graph generation was 14.715 ms with p99 51.604 ms under concurrent
  build load. No full-tree bakes. Checked names, seeds, DBH, budgets and
  dimensions against the manifest. Regenerated minimum, median and maximum
  relative spread examples per oak habit and matched all nine audit hashes.
- Woodland median maximum horizontal spread was 113.2% of target. Use
  actual bounds when placing trees. Some seeds still show sparse high
  shoots and recurring upward angles. Directional opportunity is a seeded
  approximation. It does not account for neighbours or intercepted light.
- Twelve main 96³ crops passed header, class, size and occupancy checks.
  `arbor_support --leaf-samples 4096` found paths to supporting wood for
  1,330,709 foliage cells across 24,576 isolated samples, with zero empty,
  unsupported or boundary-unresolved samples. This is local evidence only.

### Checks on the implementation

`RUST_TEST_THREADS=4 CARGO_BUILD_JOBS=5 bash scripts/check.sh` passed
formatting, strict workspace/all-target Clippy, 1,783 workspace tests with
0 failures and 98 existing ignores, and the separate default-pack recheck
(one repeated test). Both new crown regressions passed.
`cargo test --locked --workspace --example arbor_support` passed both tests.
The implementation documentation passed 296 local link target checks and
`git diff --cached --check`.

The first check stopped at the server test link because the environment
lacked the ALSA shared library target. The local build sysroot was repaired
without changing repository source. No engine GPU tests or renderer captures
were run. Generated evidence stays outside git.

### Next tree work in order

1. Build bounded sparse export. Classify empty and uniform interior pages,
   check mixed pages against the sampler across signed seams, and report
   explicit incomplete results at scratch, work or output limits. Include
   graph and voxelizer versions, full recipe, transform and materials in
   cache identity.
2. Calibrate crown spread and limb angles against reference trees. Preserve
   the seed comparisons, check the distribution of high shoots, and extend
   old-redwood replacement growth. Compare a neighbour-aware model with
   the seeded proxy before adopting its complexity.
3. Once the centimetre backend is ready, bind semantic classes to registry
   materials and test paging, edits, root connectivity and physical foliage
   support across boundaries. Measure GPU residency and uplink costs on
   scenes that can contain full trees.

The earlier R02 and R01 sections retain their historical results.

## Historical standalone tree generator R02 · 14 December 2026

Branch: `research/procedural-trees`, continuing R01 handoff
`85aaf4e335966038bb22c76f9b056e980b40bdea`. The engine base remains
`1c59567eab2bd7c73543dc3803f297533180d55a`; this work does not advance or merge
the separate centimetre runtime branch. The [coverage checkpoint](arbor-coverage.md)
records the mathematical contract, reproduction commands, measurements and
limits. The [arbor guide](arbor-generator.md) covers the authoring API and the
unchanged graph generator.

Published implementation:
[`399492b5cf4923d97451634e517a9481c47818de`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/399492b5cf4923d97451634e517a9481c47818de),
tree `51c68ef4a57f81b5985457afca87dbf8f286ca0a`. The remote branch was fetched,
and its tree matched the checked local index exactly. This handoff is a
documentation-only follow-up to that tested implementation. No merge or
force-push was performed.

### Completed R02 work

- Replaced centre-only wood sampling with conservative closed-cell overlap
  against a ball swept along each segment with linearly interpolated radius.
  The bounded, cell-local `f64` predicate includes face/edge/corner contacts
  without query heap allocation. Physical branch radii are unchanged; newly
  covered boundary cells receive bark.
- Added closed-cell coverage of redwood spray ribs and selected feather axes.
  Each feather starts on its rib and is clipped to the sampling envelope.
  The mask retains gaps between rows. Bounds include the numerical allowances
  needed to keep valid candidates, without adding per-needle records or BVH
  primitives. Oak retains its lobed centre-sampled leaf mask.
- Advanced `VOXELIZER_VERSION` to 2 and retained `ARBOR_VERSION = 1`. All six
  geometry JSON exports and the recipe manifest are byte-for-byte identical
  to R01. The saved R01 10,000-graph catalogue audit remains historical evidence
  for unchanged graph code; it was not repeated or relabelled as an R02 bake.
- Added bounded `arbor_support` diagnostics that isolate each selected leaf
  or spray with its own supporting segment. The paired 1,536-record audit
  changes from 1,276 records with unsupported cells on R01 to zero on R02.
  The expanded audit checks 24,576 records and 1,331,600 foliage cells, with
  zero unsupported, empty or boundary-unresolved results.
- Regenerated the twelve 96³ native crops and four previews. Independent
  analysis of the full-tree crops finds 41,993 foliage cells with observed
  wood paths, 884 boundary-unresolved cells and zero enclosed unsupported
  cells. A clipped crop cannot establish a path that continues outside it.
  Whole-tree previews draw analytic geometry; detail previews draw native
  voxel bytes. Neither is an engine screenshot or a full-tree voxel bake.

### Actual R02 verification

- `RUST_TEST_THREADS=1 CARGO_BUILD_JOBS=4 bash scripts/check.sh` exited 0:
  formatting, strict workspace/all-target Clippy, **1,781 passed, 0 failed,
  98 existing ignores**, then the separate built-in default-pack recheck
  (**1 repeated test passed**).
- All 44 arbor tests are included: 24 unit tests, 12 existing integration
  tests and eight new coverage integration tests. These include 3,000
  minimum-radius twig placements, independent overlap oracles, closed contact,
  accepted attachment tolerance, negative/large coordinates, seams,
  two/four-worker equality, and the 14 observed redwood support regressions.
- `cargo test --locked --workspace --example arbor_support` separately
  passed both diagnostic tests on the final source.
- The first parallel workspace run stopped on an existing core wall-clock
  assertion (32 steps after a nominal 250 ms sleep, maximum 31). The same
  built test passed in isolation and in the full serial gate. No assertion
  was weakened or core code changed. The earlier strict-Clippy attempt also
  caught test-only `powi(2)`, which was replaced with explicit multiplication
  before the final source checkpoint. All attempt logs are retained.
- The before/after manifest of 1,105 Rust files is identical, SHA-256
  `740279a859d1b6c9ed69b3e2362d115e4c2753830d3290c72fa0133eea9b6436`.
  `Cargo.lock` is unchanged, SHA-256
  `737b7d669ad44da63ec621c70a05023d1cf7bcf31838cc4010be19ef0223b4fa`.
  Release executable hashes are also unchanged. Export headers, payloads,
  classes, counts and support totals reconcile with the CSV/JSON evidence.
- Documentation links and whitespace checks passed. No generated output is
  tracked in git, and no GPU was used.

This remains standalone CPU authoring code. Semantic bytes 0–4 need material
registry mapping before import. The audit measures six-neighbour wood and
26-neighbour foliage paths within its stated bounds; it does not establish
whole-tree root connectivity, the runtime foliage reach, cross-region support,
felling or rendering. Whole-cell occupancy overstates subcell twig and needle
volume. Extreme manually authored kilometre-long segments also retain the
documented `f32` attachment versus `f64` sweep limitation. The live terrain
path on this branch remains generator version 35 at 16 cells per metre.

### Next tree actions and acceptance

1. **Build sparse, bounded authoring export.** Classify empty space and uniform
   wood interiors hierarchically, then emit stable pages or regions with
   explicit scratch-memory, output and job budgets. A nominal 90 × 18 × 18 m
   box contains 29.16 billion centimetre cells, so do not allocate a dense
   full-tree box. Define material mapping and cache identity from the recipe,
   graph version 1, voxelizer version 2, lattice transform and material table.
   Compare paged results with the existing sampler across region seams and
   retain explicit incomplete states when a budget is exhausted.
2. **Improve species architecture against references.** Compare constrained
   oak crown growth with the current scaffold, improve old-redwood replacement
   axes and reiteration, and review fixed-seed leafless and foliated silhouettes.
   Keep light/collision effects and physical thickness changes explicit. Change
   the graph version only when its geometry contract changes intentionally.
3. **Integrate when the centimetre backend is ready.** Coordinate with the
   active runtime branch, resolve semantic classes through its registry, express
   foliage support reach in physical units, and test cross-region edits,
   support and root connectivity under the target runtime rules. Begin with
   bounded regions and measured upload/refusal behaviour. Full redwoods need
   paging beyond the current preview window and separate renderer acceptance.

The R01 section below is historical. Its thin-wood action is completed by R02;
the ordered R02 actions above are the current tree continuation plan.

## Historical standalone tree generator R01 · 14 December 2026

Branch: `research/procedural-trees`, continuing the research publication at
`a331d39ce7859897d9d6dcd41f542140a5cfcfb2`. The branch retains its engine base
`1c59567eab2bd7c73543dc3803f297533180d55a`; it does not advance the separate
centimetre runtime's implementation gates. The
[arbor guide](arbor-generator.md) contains the reproducible commands, output
format, dimensions, memory figures, hashes and algorithm limits.

Published implementation:
[`552da1586796b3904aa97ded41e99c7b369c2277`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/552da1586796b3904aa97ded41e99c7b369c2277),
tree `9f0144a8b418ff7b962db27cee3e46a5be93290d`. The preparatory Clippy changes
are isolated in
[`a210bdd30142f7176c9572fcfc1b9295bba70e16`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/a210bdd30142f7176c9572fcfc1b9295bba70e16).
The fetched remote implementation tree matched the checked local tree exactly.
This publication record is a documentation-only follow-up to that tested
implementation. No merge or force-push was performed.

### Completed tree work

- Added `lithium_gen::arbor`: explicit parent-attached branch and bud graphs,
  versioned physical recipes, species-specific oak/redwood architecture,
  physical oak leaves and redwood sprays, stable geometry hashes and output
  admission limits. Foliage quantity does not change wood or bud identities.
- Added the six default-pack authoring recipes, a diagnostic exporter, and a
  CPU preview script. Generated all six graphs, foliage-hidden previews and
  twelve native 96³-cell detail crops. Whole-tree images are graph previews;
  their redwood foliage draws physical spray envelopes. They are not full-tree
  centimetre engine renders.
- Added a deterministic BVH and bounded 1 cm sampling. Negative-coordinate and
  adjacent crops agree. Semantic bytes require registry mapping before import.
  A regression demonstrates that thin twigs can disappear or retain only
  diagonal voxel contacts even though the analytic branch graph is connected.
- Constructed and validated all 10,000 variants with master seed `20261214`,
  retaining only recipes and audit rows. All geometry digests were distinct;
  names/seeds, budgets and reported dimensions were checked against the manifest.
  There were 5,001 oak and 4,999 redwood recipes. The audit took 333.0 s;
  `generate` averaged 23.512 ms, p99 80.462 ms, with maximum graph vector capacity
  22,288,576 bytes. These Linux x86-64 release measurements were taken during
  concurrent compilation; they exclude BVHs and voxel baking.
- The wider audit found an oak endpoint rounding defect at variant 6. Final
  stem heights and the final scaffold attachment now preserve their exact
  declared endpoint; a regression covers the failing recipe. The complete
  audit and final six-specimen hash comparison use the fix.
- Updated architecture, code map, extension guide and both generation system
  pages. Ten small pre-existing Clippy sites in nine files were simplified
  with equivalent behavior so the Rust 1.95 workspace gate can run cleanly.

### Actual verification

- Rust 1.95 release exporter built and ran. The final-source smoke run's six
  graph hashes matched the saved specimen graphs and previews.
- All 12 arbor integration tests and 14 arbor unit tests passed (5 growth,
  9 voxel). These cover topology, dimensions, physical foliage, seed/worker
  determinism, budgets, u64 TOML roundtrips, geometry references, seams and
  both observed regressions.
- `bash scripts/check.sh` passed with exit 0: formatting, strict workspace and
  all-target Clippy, 1,763 workspace tests with 0 failed and 98 existing ignores,
  and the separate built-in default-pack check (1 repeated test). All 26 new
  arbor tests are included in the workspace total.
- Exported JSON counts/hashes and all twelve crop headers, payload sizes and
  occupied-cell counts matched `summary.csv`. Documentation links and
  `git diff --check` passed. No generated output is tracked in git.

No GPU was used for this work. The live terrain generator remains version 35
at 16 cells per metre. There is no centimetre world importer, material binding,
runtime tree cache or full-tree 1 cm bake in this checkpoint. Biological light
competition, pipe-model thickness, branch collisions, detailed bark, wind,
cross-platform hash verification and visual review of all 10,000 variants
remain unimplemented or unverified.

### Next tree actions and acceptance

1. **Resolve thin wood coverage.** Add a separately versioned conservative
   cell-box policy without altering authored radii. Test the required neighbour
   connectivity and explicit twig-to-leaf support paths across positive and
   negative crop seams. Keep the current aliasing fixture as a comparison.
2. **Improve species architecture against references.** Compare the oak
   scaffold with constrained crown growth; add collision/light-aware pruning
   and more varied old-redwood replacement axes. Review fixed-seed leafless
   and foliated silhouettes before changing the generator version.
3. **Build the bounded centimetre importer.** Resolve semantic classes to
   registry materials, classify empty and uniform interiors hierarchically,
   bound mixed-region work and publish through the supported world command or
   import path. Start with one 5.12 m region; measure peak scratch and refusals.
4. **Validate the catalogue workflow in the engine.** Recheck fixed hashes on
   Windows, add bounded asset/region caching and distant foliage detail, then
   measure representative forest scenes. Full redwoods require a larger GPU
   scene window; keep that renderer task separate from tree generation.

## Earlier tree research · 14 December 2026

Branch: `research/procedural-trees`, based on
`1c59567eab2bd7c73543dc3803f297533180d55a` from
`hard-fork/1cm-foundation`. The source revision below remains the engine
checkpoint; this research branch does not advance its implementation gates.

Published research commit: `d8bdecccc5682bdb876de815791eeeab8add8370`,
tree `7005e5c025309398c53aefd48ca8a9dc9ae5f155`. The remote branch was
verified at that commit with byte-identical files to the checked local tree.
This publication record is a later documentation-only follow-up. No merge or
force-push was performed.

The [procedural tree research](research/procedural-trees.md) compares
architectural rules, space colonization, self-organizing growth and reference
fitting. It proposes explicit English-oak and coast-redwood profiles, six
specimen targets, a stable branch graph, physically sized foliage, and bounded
hierarchical voxelization for a 10,000-variant catalogue. The source audit
records the existing metre-space generator, coarse oak foliage dimensions,
current centimetre APIs, and the 10.24 m-per-axis GPU preview limit.

That research checkpoint changed documentation only; it preceded R01 above.
No new trees were generated, and no runtime code, content settings or shaders
were changed in that earlier checkpoint. The local
`bash scripts/check.sh` attempt stopped at `cargo fmt` because Cargo is not
installed. Rust checks and GPU validation were unrun at that research-only
checkpoint; the R01 section above records the later Rust checks. Previous
engine results below are historical evidence for their named revision.

Documentation checks passed for 52 local links across the three changed
documents, balanced code fences, whitespace and dimensional arithmetic.
`git diff --check` passed. The research proposal received separate source/API
and algorithm reviews; their two wording refinements are included.

The original tree implementation plan is superseded by the completed R01 work
and ordered tree actions above. The independent engine tasks below retain
their named source revisions and historical verification results.

## Current checkpoint · 13 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Pushed implementation | [779d95891b7eeff3e87e64a532318080b0cdef77](https://github.com/Officialy/Lithium-Voxel-Engine/commit/779d95891b7eeff3e87e64a532318080b0cdef77), tree `9d699f458365a19ee0e4f1c65e41e8bb015b3b05` |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [Lighting and recovery](1cm-lighting-checkpoint.md), [hosted run 49178396978](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49178396978) and [unlit baseline](1cm-unlit-viewer-checkpoint.md) |
| Workspace | Documentation follow-up only. The handoff, both checkpoints and the range-control clarification are separate from the tested implementation. Generated captures and logs remain ignored. No independent VoxelFluids changes |

## What works

The [viewer](1cm-viewer.md) starts in diagnostic mode. Press **V** for
registry-checked materials, **L** to switch directional light on or off
and **P** to switch the palette. V remembers the lighting selection.
A lighting change draws from the retained material color and status.
The six directional gains use the actual signed entry faces. Initial
and tied hits keep their unlit colors. Pending, exhausted and invalid
results keep their diagnostic patterns. No extra image is allocated.

Rejected resizes preserve the last accepted image. Repeated **[** presses
can reduce the attempted range across several redraws. A rejected
increase rolls back to the accepted range. An expose preserves retry
state and restoring the original size clears it. The named Vulkan checker
now validates two material tables as well as the exact Q12 geometry.

## Reproduce

Use a process-local Cargo output directory. Launch from the repository
root with exclusive graphics access.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --release --locked -p lithium-render --example cm_viewer
```

WASD and E/Q move. Use arrows or left-click and mouse motion to look.
Escape releases capture. `=` and `-` change FOV, brackets change range
and R resets the camera. T toggles the 4 cm bar, M switches missing data,
B switches the probe budget and F5 recreates the surface.

For the physical check use a fresh shell with no software driver
overrides. Check NVIDIA and Windows GPU engine activity first.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --locked --release -p lithium-render --example cm_hardware_check -- "NVIDIA GeForce RTX 3070 Ti"
```

## Actual verification on `779d958`

- The Windows release workspace and six centimetre examples built.
  Git Bash `scripts/check.sh` on the verified LF archive passed
  formatting, all-target Clippy, 1,735 Windows workspace tests with
  0 failed and 98 ignored, and the separate default-pack check.
- `cargo test --locked -p lithium-render --example cm_viewer` passed
  18 host tests. The `--lib cm_gpu::` filter passed 36. The standalone
  foundation executable built by `rustc --edition=2024 --test
  scripts/cm_foundation.rs` passed 61. `python scripts/metal_check.py`
  passed 59 translation and pattern checks.
- SwiftShader on Windows used the compatibility arithmetic. The ignored
  example and `cm_gpu::gpu_tests` runs with `--test-threads=1` passed
  six viewer and 14 query suites. Four preview hashes matched their
  previous values. The discrete CLI rejected the CPU-only loader.
- The native CPU Vulkan fixture passed in WSL with 4,941 exact queries
  and points, 5,256 wide component products and 9,882 color/status pairs.
- Both hosted jobs passed on `779d958`. Linux recorded 1,737 passed,
  0 failed and 98 ignored. The 61 standalone tests, pack check, 59 Metal
  checks, 14 baseline query suites, six viewer suites, seven required
  native Int64 cases and four capture hashes passed.
- The WSL release viewer passed the isolated X11 window check
  with 42 captures and native shader Int64 on CPU Vulkan.
- The separate release `measure_serial_camera_updates` diagnostic sample
  on WSL llvmpipe recorded 35.46 ms mean and 41.15 ms p99 under host
  load. No physical-device or directional-mode timing is inferred.
- The guarded RTX 3070 Ti check recorded 205 samples without exclusive
  access. Separate checks also showed concurrent 3D and video workloads.
  Hardware execution is pending. No competing process was stopped.

See the [execution checkpoint](1cm-lighting-checkpoint.md) for commands,
exact job links, capture hashes and environment limits.

## Next actions and acceptance

1. **Record native RTX correctness during an exclusive interval.** Use
   the release command above. Capture the exact source revision, adapter,
   Vulkan backend, driver, enabled `SHADER_INT64`, storage and dispatch
   limits. Require 4,941 exact results and points, nonzero wide products
   and 9,882 color/status pairs with unchanged geometry. Keep software
   and physical results separate.
2. **Exercise the native Windows viewer.** Check controls, focus,
   cursor release, rejected range recovery, V/L/P, F5, minimize/restore
   and DPI changes where available. Capture diagnostic, unlit and
   shaded images from the same pose. Require stable silhouettes and
   unchanged unresolved overlays. A light-only draw must reuse the
   retained image. Record the surface format and scale factors.
3. **Prepare the [R4 benchmark fixtures](project-bible/validation/15-benchmark.md).**
   Start with B05, which fits one 5.12 m region. Require deterministic
   checkerboard and random-material queries, CPU parity, bounded
   admission and explicit memory accounting. Keep B01 and B03 open
   until their larger scenes can be represented faithfully. Record
   correctness captures separately from release timings.

Keep the [R0 baseline](1cm-fork-preparation.md) gate in place before a
runtime density change. The application still uses 16 cells per metre.
Apple runtime behavior, forced driver loss and mixed-monitor transitions
remain unverified. No user design decision is required for these checks.

## End-of-session record

Update this handoff every session. Record the branch, exact implementation
revision, commit and push status, actual commands and results, unrun or
failed checks and why, remaining workspace changes, decisions and ordered
next actions with acceptance criteria. Link the checkpoint for that source
and distinguish later evidence-only commits. Include next steps in the
closing response.
