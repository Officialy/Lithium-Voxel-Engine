# Centimetre development — next steps and session handoff

## Mixed woodland R07 · 15 December 2026

[Implementation 2876446](https://github.com/Officialy/Lithium-Voxel-Engine/commit/28764467a3cd850e075e9d1a656b83c9869ef5c2)
on `research/procedural-trees-1cm` merges the tree branch at `557f7ff`
and foundation `114f9aa`. The latter includes `d599875` and its follow-up
documentation. The fetched tree `20eb40b357533296776d080064909269b97033b8`
matched the staged source. The foundation ref stayed unchanged. See
[R07](arbor-r07.md) for example commands, units, limits and definitions.
This evidence is recorded in a separate documentation commit.

### Verification

- `RUST_TEST_THREADS=6 bash scripts/check.sh` passed formatting, strict
  all-target Clippy, 1,868 tests with 103 ignored and the separate default
  pack check. After final example edits, repeated formatting, all-target
  Clippy, generator example builds and the four woodland tests. The three
  CLI documentation checks passed after the docs update. No hosted push
  workflow result was returned for the implementation at handoff.
- The isolated centimetre harness passed 71 tests. Focused runs passed 29
  cm_tree tests, 15 B01, 10 B03, 12 B04 and 11 arbor_gpu example tests.
  These overlap workspace coverage. The tree example now checks reported
  probe cost exactly and replays GPU packets one probe short.
- Seed 20261215 yielded 16,386 distinct full graph hashes across a 1,024 m
  square. A second run restricted to three CPUs gave a byte-identical
  2,610,187-byte atlas CSV. All 260 central sites matched including the
  geometry hashes. The 128 m plot counted 57 external competitor pairs.
- Decoded six whole 1 cm assets totalling 55,752,894 occupied cells.
  Exhaustive checks matched 306,517,020 sampled cells for oak 078 and
  421,484,220 for redwood 067. The checked files matched the original
  samples byte for byte. Coordinate selection also reproduced the graph
  hash of the remote site at X 46,379 and Z 44,863 cm.
- The CPU route replayed an edited sector exactly after eviction and
  discarded a cancelled batch. It passed 65,548 checks with 4,508,640
  peak charged leaf bytes. It samples one ground cube per row and joins
  the workers at every decision. It still prepares a directory by growing
  every tree in the central patch once.
- Mesa software Vulkan checked 1,664,961 primary and shadow segments over
  three views of the 25.6 m cube and matched 65,536 source samples. The
  separate 14-tree trail fixture matched the R06 full PNG. Canopy saved
  70.32% of packed bytes but changed 12.86% of pixels by more than 32
  in at least one channel. Keep the near profile for close views.
- Both offline HTML viewers passed desktop and narrow-screen checks.
  The external R07 pack has 62 verified members, including an offline
  patch checked against the foundation tree. SHA-256
  `5d33da0dd32f97ae35c4b4d8b57f8385a95f500796e844309e52c4d75ed44654`.
  No discrete GPU timing, live game integration or full atlas bake.

### Next actions and acceptance

1. Replace the directory growth pass with a conservative spatial index.
   Compare full and indexed occupancy at tile boundaries, including
   overhangs from trees rooted outside the requested tile.
2. Stream contiguous ground and canopy regions with persistent workers,
   cancellation and moving distance bands. Keep the edit replay and short
   probe checks. Measure stalls, staging peaks and visible transitions.
3. Refine crown asymmetry, twig density and redwood branch tiers against
   reference silhouettes. Check multiple views and age groups, especially
   woodland oak 085 and open-grown 106.
4. With exclusive access to a named RTX adapter, repeat the matched views.
   Require identical hit records and report device timestamps separately
   from CPU growth, upload, validation and readback.

## Mixed stands R06 · 15 December 2026

[Implementation 34dab0f](https://github.com/Officialy/Lithium-Voxel-Engine/commit/34dab0f6e339f6ef4abc43f649195543ecf21293)
on `research/procedural-trees-1cm` incorporates foundation `cba3935`
as its second parent. Fetched tree `652d2fb418db1988f72b243c49fb841da14c57b3`
matched the tested checkout. The foundation ref was left untouched.
See [R06](arbor-r06.md) for reproduction, measurement definitions, plot
schema and CLI commands. This handoff is a separate documentation commit.

### Verification

- The initial workspace passed 1,841 tests. On the integrated source,
  `RUST_TEST_THREADS=6 bash scripts/check.sh` passed formatting, strict
  all-target Clippy, 1,858 tests with 103 ignored and the separate default
  pack check. Four arbor_gpu example tests and eight cm_b03 tests passed.
  B03 software Vulkan matched 60,198 records across twelve uploads.
- Repeated the isolated 10,000-graph run with master seed 20261214.
  Every field except timing matched R05. The grouped run generated
  10,000 distinct digests across 1,667 plots. These are graphs, not a
  resident voxel forest. Replayed a downloaded plot and checked its
  subject hash. Decoded both that bake and the edited woodland oak.
  A stale edit was rejected before writing output.
- The full 14-tree fixture passed 114,688 independent point checks
  and 3,059,229 camera and shadow comparisons across four views.
  Both distance trials passed 7,168 point checks each. The shared
  reference and distance runs preceded the foundation merge. Repeated
  the full-resolution trail on the integrated compact export and matched
  its PNG exactly. Keep shared leaves for unique assets. The compact
  export saved just 5 KiB on this scene. The two-entry CPU walk checked
  cancellation, eviction and eight reads of reapplied edits.
- Browser checks covered the offline comparison slider, gallery and
  catalogue downloads. The R06 pack is outside Git, SHA-256
  `93eef37ceb8e3dd838d6cea7e55169d8670db7cbbce65ac012627293b296ee81`.
  No physical GPU measurements or live game integration were performed.

### Next actions and acceptance

1. Run the identical views on the named discrete RTX adapter when idle.
   Require complete CPU parity. Measure device-only timing separately
   from scene construction, host shading, verification and readback.
2. Test the 12 m profile on a moving trail camera. Reuse adjacent roots,
   add hysteresis and detect silhouette jumps, stale shadows and lost
   edits during rapid turns. Profile peak staging bytes and cancellation
   latency before any live streaming integration.
3. Compare full-detail and reduced oak twigs and redwood sprays separately.
   Preserve sky gaps and thin wood. Test repeated placements against the
   new compact exporter alongside unique assets.
4. Calibrate competition against measured crown outlines across sites.
   Use a spatial index for neighbours, then check that the same stand
   grows identically across tile boundaries and load orders.

## Whole-tree R05 · 15 December 2026

Published on `research/procedural-trees-1cm` above `831cc95`. The
[implementation](https://github.com/Officialy/Lithium-Voxel-Engine/commit/acdff3069564ce31b1a22e05ad1f8748bffbdde7)
is `acdff3069564ce31b1a22e05ad1f8748bffbdde7`, tree `1718098db51e2c49cd9652b0136af14c0a42c247`.
The fetched source matched the staged tree and the checkout was clean.
This evidence-only handoff follows separately. No changes to the remote
foundation at `0bae80f` or the original tree branch.

### Evidence

The [R05 checkpoint](arbor-r05.md) contains commands, resource caps,
architecture, migration and results. These are isolated authoring tools.
Use the v3 specimen pack and regenerate caches. Keep the pinned R04
revision for old comparisons.

- `RUST_TEST_THREADS=4 bash scripts/check.sh` initially caught three
  disallowed floating-point powers. Replaced with explicit products.
  The rerun passed formatting, strict all-target Clippy, workspace
  tests (1,838 passed, 103 ignored, zero failures) and the separate default pack check. During
  that run the authoring CLI gained catalogue and relief flags and the
  broad-crown camera moved back to avoid clipping. Rechecked formatting,
  workspace all-target Clippy and the affected examples separately.
- `cargo test --locked -p lithium-render --example arbor_gpu` passed
  the clipped-ray translation test. The two arbor_support example tests
  passed. The unchanged B03 fixture matched 60,198 records on software
  Vulkan with eight uploads and the short-budget checks.
- Release arbor_gpu on llvmpipe checked 6,705,172 camera and shadow
  rays over eight final views, including two translated pairs. Captures
  used the matrix in scripts/arbor_verify.py. The quick software suite
  also passed. The old tree uploaded 74,142,748 bytes. No physical
  adapter was present, so hardware timing and residency remain unknown.
- All six LTARB04 outputs decoded to matching counts. All twelve crops
  matched, including the repeated old-tree file after the interior
  shortcut was enabled above the damaged base. Work fell from
  2,773,981,535 to 2,514,479,884 units. The shared-worker repeat took
  longer. No timing improvement is claimed.
- Release arbor_stream compared 136 roots across three trees. The
  10,000 graph audit retained 10,000 distinct digests. The offline
  gallery passed six-pair desktop and phone-size browser checks.
  A filtered catalogue download preserved the exact recipes and a
  single downloaded recipe reproduced the full-catalogue variant bake.
  Images, bakes, logs, catalogue and viewer are outside Git.

### Next actions and acceptance

1. Run the named RTX suite on an idle device. Match every primary and
   shadow record, then measure device-only dispatch time and GPU memory
   separately from CPU readback and comparison.
2. Test a multi-species stand. Budget overlapping roots and staged cache
   misses in bytes. Compare against the union of independently sampled
   trees, preserving terrain and player edits. Prove cancellation and
   eviction under camera movement before binding to live streaming.
3. Replace the single seeded shade direction with neighbouring crown
   competition. Check silhouette, bark and branch attachment at multiple
   angles, with particular attention to sparse oak gaps and the regular
   placement of broken redwood stubs. Repeat the graph audit.
4. Measure a coarse distant canopy and intermediate branch representation
   against the full 1 cm reference across transitions. The gallery's
   reduced line count during orbit is only a preview optimisation.

## Historical whole-tree R04 integration · 15 December 2026

The new branch `research/procedural-trees-1cm` combines the centimetre
foundation at `0bae80fe0c3dd4ba0623f25687519f79b35ffed5` and R03 at
`cc0926ece5e2d209b77beb5021e6fe72f6faaa41`. Both parent branches were
left in place. The [published implementation](https://github.com/Officialy/Lithium-Voxel-Engine/commit/2d7e27226c353094322568526722f14f1c88503d)
is `2d7e27226c353094322568526722f14f1c88503d`. Fetch verified both
parents and tree `7f9320ae0c7b00631ca64df2fe38ed1b1cf35309` against
the index with a clean checkout. This handoff follows as documentation only.

### Evidence

The [bake checkpoint](arbor-bake.md) includes commands, file layout,
limits and per-specimen results. The 34 new foundation commits since
`1c59567` include B01 wide V2 and B03 canonical mixed-leaf sharing.
The old redwood spans 19 roots vertically, inside the 24-root axis cap.
This is dimensional eligibility only. Shader support, upload budgets,
dispatch parity and frame cost for these assets remain untested.

- Built the release `arbor_bake` example and ran it for all six specimens.
  Exact occupied counts matched the CPU snapshot and independent reader.
  Verified all 12 earlier crops and exhaustively checked the young oak.
  A second bake of that oak compared equal with `cmp`. The Python preview
  rejected a file with its completion marker removed.
- `RUST_TEST_THREADS=4 bash scripts/check.sh` first stopped at two
  needless range loops in B03 on Rust 1.95. Replaced the loops with
  iteration over normals and paired exports. The rerun passed
  formatting, strict all-target Clippy, workspace tests (1,837 passed,
  103 ignored, zero failures) and the separate default pack check.
- Ran `cargo test --locked -p lithium-render --example cm_b03` (8 passed)
  and `cargo test --locked -p lithium-gen --example arbor_support` (2 passed).
  `cargo run --locked -p lithium-render --example cm_b03` passed at both
  anchors with 60,198 fixture rays and 3,426 shared mixed leaves.
- Regenerated the 10,000-recipe manifest using the release `arbor_export`
  example with `--count 10000 --seed 20261214 --manifest-only`. It compared
  byte-for-byte equal to the R03 audit input. The earlier full graph audit
  remains the source of the 10,000 geometry hashes.
- No hardware or software GPU execution for this integration. The test
  worker was used for CPU verification only. Existing foundation GPU
  evidence below applies to its fixed fixtures. No game registry mapping,
  rendering, collision, live terrain writes or 10,000 full-tree bakes.
  The previews and diagnostic exports remain outside Git.

### Next actions for arbor

1. Add a separate wide V2 parity example for the young oak and woodland
   oak. Check hits, misses, materials and entry faces against CPU rays
   across signed seams at two translations. Keep the fixed B03 scene intact.
2. Increase coast-redwood spray coverage with secondary drooping branchlets.
   Compare matched seeds from front and above, measure projected foliage
   fraction and retain wood and foliage support checks. Inspect the smooth
   oak stem surfaces and repeat the woodland crown regression.
3. Add a bounded region cache for selected recipes with eviction and
   cancellation. Require identical cells to the whole bake and no partial
   publication after failure. Measure resident bytes and cold and warm
   latency before scaling the catalogue workload.

## Historical standalone tree generator R03 · 15 December 2026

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

## Scene verification checkpoint · 15 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Reviewed base | `cba3935650e5aacbe3189e58ab89a67bf0bdc4a7`. Both jobs of [hosted run 49667069526](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49667069526) passed on this base |
| Implementation | [d599875](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d5998755140998aed34b089cd3b7db35c12f2144), tree `6b9a36d29d15769335e87b06a04d5ec40612ea1e` |
| Publication | Pushed the implementation and [its verification record](https://github.com/Officialy/Lithium-Voxel-Engine/commit/9deee56074d2bbc545b120340636de71fd530a88) to `origin/hard-fork/1cm-foundation`. `git ls-remote` confirmed `9deee56` and the working tree was clean. [Hosted run 49672747214](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49672747214) started for that revision. |

The [B03/B04 checker](1cm-b03.md#native-parity) now requires the CPU
to reproduce the result at the reported probe count and exhaust its
budget with one fewer. A two-root miss reported as one probe passed
the old checker. The regression failed before the fix and passed
afterwards. The checker also rejects incomplete readbacks and malformed
miss or budget records. [B04 tests](1cm-b04.md#checks) now cover floor
slabs and pin the six seam entries for both scenes.

[B01 timing](1cm-b01.md#device-timing) retains the original verified hits
and packets and checks the orbit digest. Future B01/B03/B04 runs use
B05's nearest-rank convention. Historical B01/B03/B04 timings retain
their upper medians. [Compact export](1cm-tree.md) no longer retains an address
entry for every source branch.

### Local verification

- `cargo test --locked -p lithium-core --lib cm_tree` passed 29 tests.
  The `cm_b01`, `cm_b03` and `cm_b04` example tests passed 15, 10 and 12.
  `rustc --edition=2024 --test scripts/cm_foundation.rs` and its test
  executable passed all 71 standalone tests.
- Windows Git Bash ran `scripts/check.sh` on an LF archive matching all
  1,482 entries of the tested Git tree. Formatting, workspace Clippy
  and the default pack check passed. The workspace suite had
  1,811 passes, 0 failures and 103 ignored tests.
- In WSL, `cargo build --locked --release -p lithium-render --example cm_b01 --example cm_b03 --example cm_b04` passed. All five runs used
  software Vulkan with Mesa llvmpipe 25.2.8 and `SHADER_INT64`.
  Shell expansion dropped the first executable's directory on the
  initial attempt. All runs passed with absolute paths under
  `D:\Lithium-Build`.
  All seven expected scene lines in the workflow matched. B01/B09
  retained the digest `0x5667df38adf01389`. Every scene passed its
  one-probe-short replay.

| Release example and arguments | Exact records or pairs | Probes per anchor |
|---|---:|---:|
| `cm_b01 --software` | 15,053 pairs | 140,313 |
| `cm_b03 --software` | 60,198 | 1,655,513 |
| `cm_b03 --forest --software` | 45,144 | 4,548,254 |
| `cm_b04 --software` | 56,436 | 1,142,087 |
| `cm_b04 --city --software` | 45,150 | 1,631,511 |

The compact uploads stayed at 592,296 bytes for the forest and
345,308 for the city. No shaders changed. This review added no new
physical GPU results or hardware timings.
Logs and build output remain under `D:\Lithium-Build` outside Git.

### Next steps

1. Verify hosted CI against the latest pushed revision,
   including the pinned B01/B03/B04 results.
2. With exclusive RTX access, repeat B03/B04 with the stricter probe
   checks and run B01 timing against the retained records. Require the
   same counts above and byte-identical final records. Keep historical
   and new percentile conventions separate.
3. Continue with [the remaining work](#next-actions-and-acceptance).
   No design decision is needed to resume.

## Previous published checkpoint · 15 December 2026

| Item | State |
|---|---|
| Branch | `hard-fork/1cm-foundation` |
| Committed and pushed implementation | [e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/commit/e1e124c) (B01/B09 and the V2 query), [0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0dc1f53d8ab674bfb91e914046aa815b45fc7b2b) (wide rendering), then [d13829d](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d13829d29d4ca7c7fbb6ac1b0a8e3ce9f4aaae08), tree `092cec68b94bb5c4cccdcd6988b582c55ddffd41` (wide material pass and `--hardware`), then [5f65a90](https://github.com/Officialy/Lithium-Voxel-Engine/commit/5f65a90), tree `98978a0091d373b136d262027108a39b8b19306a` (exact B01 orbit lens), then [589e8b4](https://github.com/Officialy/Lithium-Voxel-Engine/commit/589e8b4), tree `0d892349bd98243b404f49435c8340de530cd755` (B01 CPU work counts, `cm_b01 --measure`), then [0e8fad5](https://github.com/Officialy/Lithium-Voxel-Engine/commit/0e8fad5) (shared exact walk, `RationalLens::from_triples`) and [3e82ae1](https://github.com/Officialy/Lithium-Voxel-Engine/commit/3e82ae1), tree `41f9f56696167c0e56c134072df463e9a007abb6` (B03 stage 1, `cm_b03`), then [04d9a2b](https://github.com/Officialy/Lithium-Voxel-Engine/commit/04d9a2b), tree `4e2de8f10945d5d2533dfa11c38849cc6c4b957e` (`TreeSnapshot::export_shared` and the B03 forest, `cm_b03 --forest`), then [34e291d](https://github.com/Officialy/Lithium-Voxel-Engine/commit/34e291d), tree `2fd37f05c355b48e37cf82f05208f8245318f5c7` (`cm_b03 --hardware` and RTX forest timing), then [67bc4d2](https://github.com/Officialy/Lithium-Voxel-Engine/commit/67bc4d2) (`export_compact`), [f0bef38](https://github.com/Officialy/Lithium-Voxel-Engine/commit/f0bef38) (shared scene modules, B03 compact parity), [59b11c6](https://github.com/Officialy/Lithium-Voxel-Engine/commit/59b11c6) (`cm_b01 --time`) and [dd536ff](https://github.com/Officialy/Lithium-Voxel-Engine/commit/dd536ff), tree `87bd435abcb646734230e715c64085385f3685d0` (B04) |
| Review | [PR #1](https://github.com/Officialy/Lithium-Voxel-Engine/pull/1) remains open in draft. No merge or force-push |
| Evidence | [First RTX 3070 Ti runs](1cm-rtx-checkpoint.md), [B01/B09 and wide rendering checkpoint](1cm-b01-checkpoint.md), [hosted workflow for e1e124c](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49427914525), [hosted workflow for 0dc1f53](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49546747806), [hosted workflow for d13829d](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49563841061), [hosted workflow for 56d4881](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49590838254) (exact lens; printed the pinned digest on hosted Linux) |
| Workspace | No uncommitted changes remain. Logs, preview images and build products stay on D: outside Git. VoxelFluids is untouched |

## Completed work

- The [full B01/B09 fixture](1cm-b01.md) builds the 120 × 120 m
  three-layer plane at the origin and at the world edge. It counts
  292,608,000 exposed unit faces. A CPU plane oracle checks every
  entry cell, parameter and distance.
- The separate [native Int64 V2 query](1cm-b01.md#native-wide-v2-query)
  admits windows of up to 24 roots per axis and requires
  `SHADER_INT64`. V1 still admits only two roots and refuses V2 words.
- [Reusable wide rendering](1cm-wide-render.md) adds `WideQ12Batch`,
  `WideTraceReceipt`, `WideSurfacePass`, `wide_surface_point` and
  `WidePerspectiveQ12`. They reuse the V1 machinery without widening
  any V1 type. `cm_b01 --preview DIR` renders every prescribed orbit
  view at both anchors and verifies every pixel.
- `WideMaterialPass` and `wide_material_pixel` give wide traces a
  registry-checked unlit image under the V1 material contract.
  `CmDiagnostic` binds wide hits unchanged. The preview now saves the
  GPU material and diagnostic images and requires them byte-identical
  at both anchors and equal to the CPU references.
- `cm_b01 --hardware NAME` and `--preview DIR --hardware NAME` select
  only the single discrete Vulkan adapter with that exact name and
  require `SHADER_INT64`. SwiftShader refuses them, and both passed on
  the RTX.
- The first physical RTX 3070 Ti runs, on revision 86494ac, passed
  the native Q12/material fixture, B01/B09 parity and the full preview.
  The B05 last-leaf comparison ran on the same device. The native
  Windows viewer passed its controls in raw and indexed modes, and the
  user reported passing focus-loss and multi-monitor DPI tests by hand. See the
  [RTX checkpoint](1cm-rtx-checkpoint.md).
- `RationalLens` builds directions from an integer basis and a rational
  half-FOV tangent with correctly rounded arithmetic only.
  `WidePerspectiveQ12::with_lens` samples it; the V1 producer and the
  viewers keep the angle camera. Every B01 view now uses an exact lens
  with a 33/43 tangent (75.008°), and `ORBIT_DIGEST` pins the 24-view
  packets at `0x5667df38adf01389`. Windows (release and debug tests),
  WSL (release and debug tests) and the RTX gave that digest, the same
  15,053-pair parity and the same 541,728 preview pixels. All six RTX
  images are byte-identical to lavapipe's. Under WSL, debug builds of
  the four V1 frame, material, perspective and orthographic previews
  still match the workflow's pinned SHA-256 values. `scripts/check.sh`
  on an LF archive of tree `98978a0` passed 1,773 tests with 0 failed
  and 103 ignored, plus the pack check. The angle-camera test now hides its constants from the
  compiler, because folded and runtime `sin`/`tan` differed in the last
  bit under Linux.
- The [Texel Atlas notes](1cm-texel-atlas.md#regression-checks-for-b01)
  record the DDA tie and exposed-face checks adopted from the review.
  No code was imported.

## Reproduce

Use a fresh shell without software driver overrides for hardware
work. Launch the [viewer](1cm-viewer.md) from the repository root
with exclusive graphics access. Omit `-- --indexed` for the raw path.
Both modes start in diagnostics. V switches to materials, L toggles
directional lighting and P switches palettes.

```powershell
$env:CARGO_TARGET_DIR = 'D:\Lithium-Build'
cargo run --release --locked -p lithium-render --example cm_viewer -- --indexed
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

See [the paired comparison](1cm-palette-bench.md) for the
CPU-only release command, output format and driver isolation.

## Verification

[Execution details](1cm-b01-checkpoint.md) list the exact commands,
adapters and results.

- Windows Git Bash ran `scripts/check.sh` on byte-verified LF archives
  of all three trees. Formatting, workspace all-target Clippy and the
  default pack check passed each time. Workspace tests passed 1,760,
  1,764 and 1,767, with 101, 102 and 103 ignored and zero failures.
- WSL Mesa lavapipe (llvmpipe, LLVM 20.1.2, Mesa 25.2.8) with
  `SHADER_INT64` enabled matched 15,053 exact and 15,053
  one-probe-short B01/B09 pairs. The preview matched 541,728 pixels
  over 24 views at both anchors against the CPU tree, plane oracle,
  CPU points and, from d13829d, the material and diagnostic references.
- Windows SwiftShader passed 18 explicit CPU Vulkan suites. It lacks
  Int64, so the wide paths only confirm the `Int64Required` refusal.
- All 65 Metal translation checks passed.
- Hosted CI passed both jobs on e1e124c and 0dc1f53, including the
  15,053-pair B01/B09 parity and wide reuse lines. Both jobs also passed on d13829d, including the wide material line and
  the unchanged V1 material preview hash. It
  does not run the preview.
- On the RTX 3070 Ti (Vulkan, NVIDIA 621.47, `SHADER_INT64` enabled)
  the hardware check matched 4,941 results and points and 9,882
  color/status pairs. `cm_b01 --hardware` matched 15,053 exact and
  15,053 one-probe-short pairs. The RTX preview matched all 541,728
  pixels. Its material sheets were byte-identical to lavapipe's; one
  diagnostic pixel differed because Windows and Linux computed view 5's
  camera yaw one ulp apart. The exact lens removed that difference.
- `cm_b01 --measure` gives the B01 benchmark metrics as CPU work
  counts at both anchors: minimal tree probes against flat 1 cm,
  32 cm and 512 cm walks, the export payload by level, and the
  extractable exposed surface against the top cells the orbit reaches. Its probe totals
  equal the GPU totals. Each probe replaces 87, 274 and 453 unit-cell
  steps at 2, 10 and 50 m. Windows and WSL print identical output. See
  [B01 work counts](1cm-b01.md#cpu-work-counts). `scripts/check.sh` on
  an LF archive of tree `0d89234` passed 1,778 tests with 0 failed and
  103 ignored, plus the pack check. No workflow step runs `--measure`.
- [B03 stage 1](1cm-b03.md) builds one thin-leaved tree with
  `generate_region` from an integer membership function, at the origin
  and at the world edge. All 60,198 ground-walk and seam rays match an
  independent brute-force 1 cm walk, including two- and three-face tied
  entries. On lavapipe, V1 and wide records are byte-identical at both
  anchors and equal to the CPU tree, with minimal probes (1,655,513)
  and one-probe-short budgets. This is the first wide fixture with
  mixed leaves. One tree interns 20,425 leaf references to 3,426 unique
  leaves. `scripts/check.sh` on an LF archive of tree `41f9f56` passed
  1,782 tests with 0 failed and 103 ignored, plus the pack check. The
  workflow runs `cm_b03 --software` and pins its totals.
- `TreeSnapshot::export_shared` gives identical canonical leaves one
  export index; the GPU packers need no change. The [B03 forest](1cm-b03.md#forest)
  repeats the tree 256 times in a 13 × 4 × 13-root window. Volume,
  exports and all 45,144 ten-metre rays match the brute-force walk at
  both anchors, and on lavapipe the shared wide uploads give exact,
  minimal records (4,548,254 probes). Leaves shrink from 5,228,800
  copies (356,927,488 bytes) to 3,426 shared (185,672 bytes). Each probe
  replaces 8.12 unit-cell steps, against 87–453 on B01. The CPU
  lane-utilization proxy is 0.311. The forest runs locally, not in
  hosted CI. Hosted [run 49603707788](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49603707788)
  passed both jobs on 4d89b9d with the stage-1 B03 parity line.
  `scripts/check.sh` on an LF archive of tree `4e2de8f` (commit
  04d9a2b) passed 1,785 tests with 0 failed and 103 ignored, plus the
  pack check, in a fresh build directory. In the shared
  `D:\Lithium-Build` directory the same run failed in clippy: it kept a
  stale `lithium-core` without `export_shared`, although `cargo check`,
  tests and per-package clippy saw the new method. The cause is not
  known. With the user's approval, `cargo clean -p lithium-core` removed
  that package's cached output there, after which workspace clippy
  passed in that directory too. After `WideSnapshotGpu::size_bytes`
  (each forest upload measures 27,348,952 bytes on lavapipe), the same
  gate on tree `94d841a` again passed 1,785 tests with 0 failed and 103
  ignored. Hosted [run 49618034898](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/49618034898)
  passed both jobs on c7bbab4. Both re-pinned B03 lines matched (eight
  uploads), and the integrated job took 21 min 12 s of its 45 min limit.
- The RTX B05 suite reproduced all three checksums in 30 runs. Leaf
  reuse cut pooled device time by 14.66% on the checkerboard and
  16.23% on the sparse band, in every round, and left random layers
  unchanged (−0.20%, with wall time +5.30%). The host was shared, with
  the user's agreement, with NVIDIA Broadcast, TeamSpeak, Stremio and
  an 18–19% encoder session. No process was stopped.
- Two repeat RTX B05 suites at bb09b88 (order seeds 2821 and 2822)
  reproduced all three checksums in 60 runs. Leaf reuse cut pooled
  device time by 15.08% and 16.50% on the checkerboard and by 14.19%
  and 13.72% on the sparse band, in every round. Random layers
  changed by +14.84% and −1.27%, driven by run-to-run state, not
  traversal. Clocks were unlocked but recorded, and desktop
  applications kept the GPU 21–24% busy before the start. No process
  was stopped.
- `cm_b03 --hardware NAME` runs the B03 parity on one named discrete
  adapter; the B05 timestamp clock moved to `examples/support/cm_clock.rs`
  for both examples. On the RTX the tree and forest reproduced the
  lavapipe records, probes and budgets exactly. Two
  [forest timing runs](1cm-b03.md#rtx-forest-timing) gave median device
  times of 2.21 ms for all 45,144 rays, and 0.19, 1.73 and 1.99 ms for
  the lowered, level and raised pitches. Those times order with each
  set's longest ray (167, 1,924 and 2,336 probes), not its total
  probes. The host conditions matched the B05 repeat suites.
  `scripts/check.sh` on an LF archive of tree `2fd37f0` (commit
  34e291d) passed 1,789 tests with 0 failed and 103 ignored, plus the
  pack check.
- `TreeSnapshot::export_compact` gives identical branch subtrees, as
  well as leaves, one index, in post-order of first occurrence. Its
  core tests pass. It cuts the B03 forest from 172,518 branches and
  6,093,204 child references to 3,034 and 81,976, and its wide upload
  from 27,348,952 to 592,296 bytes. On the RTX the shared and compact
  forest uploads gave identical records and timed within 0.8% in the
  same rounds. B03's tree parity now covers twelve uploads (three
  forms, V1 and wide), with the pinned lines unchanged on lavapipe and
  the RTX.
- B03's oracle, parity, timing and segment code moved to
  `examples/support/cm_scene_*.rs` and `cm_segment.rs`, shared with
  B04; each example names itself through `SCENE`.
- `cm_b01 --time --hardware NAME` timed the verified orbit on the RTX:
  medians of 0.0205, 0.0338 and 0.1004 ms for the 2, 10 and 50 m orbits
  and 0.1055 ms for all 15,048 rays ([B01 device timing](1cm-b01.md#device-timing)).
- [B04](1cm-b04.md) builds brick buildings with windows, frames, floors,
  mosaic and sign bands, as one test building and an eight-block 64 m
  city. At both anchors the volumes, exports and every ray match the
  brute-force walk; distinct leaves cover binary, palette2, palette4
  and raw8. Lavapipe and the RTX gave the same parity lines: 56,436
  records and 1,142,087 probes for the test building, 45,150 and
  1,631,511 for the city. Compact exports are 27,252 and 345,308 bytes
  against 402,020 and 18,851,776 for shared leaves, with no resolved
  timing difference. The hosted workflow now runs the test building
  and pins its lines.
- These runs used unlocked clocks with desktop applications open; the
  GPU read 2–31% busy in single readings between runs.
- `scripts/check.sh` on an LF archive of tree `87bd435` (commit
  dd536ff) passed 1,806 tests with 0 failed and 103 ignored, plus the
  pack check. `cargo check --workspace --all-targets` passed on the
  trees of each of the three commits before it, and the first one's
  29 `cm_tree` tests passed.

## Next actions and acceptance

1. **Profile the B05 shaders and repeat on an idle host** before
   changing any default. Two more [RTX suites](1cm-rtx-checkpoint.md#two-repeat-suites)
   with recorded clocks confirmed a 14–17% device-time gain from leaf
   reuse on the checkerboard and sparse band in every round, and no
   resolved difference on random layers. The host still ran desktop
   applications (21–24% GPU busy), clocks were unlocked, and no shader
   profile exists: Nsight Compute does not profile Vulkan compute, so
   register use, spills and active lanes need Nsight Graphics or an
   equivalent, which is not installed. Root traversal stays the
   default. The same profile should measure active lanes on the B03
   forest, whose timing points to its slowest rays, and set them
   against its 0.311 CPU lane proxy.
2. **Add a wide indexed material output** only if a wide consumer needs
   deferred palette lookup. Wrap `CmIndexedOutput` as `WideMaterialPass`
   wraps the raw output, with the same extent override, and require
   byte-equal indexed words at both anchors on lavapipe and the RTX.
3. **Use the compact export for wide uploads** where exports are built
   for the GPU (the wide preview and viewer), since it is exact and no
   slower in B03 and B04. Measure export time and upload size for B01
   first; its aligned plane already shares little. Keep `export` and
   `export_shared` for callers that need per-occurrence records.
4. **B06 destructible building**: reuse the B04 building, apply a fixed
   1 cm drill and large-cut edit script through `TreeWorld` edits, and
   measure edit p50/p99, the dirty regions re-exported and uploaded, and
   exact rays before and after each edit against the brute-force walk.
5. **Repeat the B01, B03 and B04 timing** on an idle host with recorded
   clocks, at least two runs each, before drawing conclusions from
   differences under 3%.

Keep the [R0 baseline](1cm-fork-preparation.md) gate in place before a
runtime density change. The application still uses 16 cells per metre.
Apple runtime behavior and forced driver loss remain unverified. The
user reported passing mixed-monitor DPI checks in both viewer modes.
No user design decision is required for these checks.

## End-of-session record

Update this handoff every session. Record the branch, exact implementation
revision, commit and push status, actual commands and results, unrun or
failed checks and why, remaining workspace changes, decisions and ordered
next actions with acceptance criteria. Link the checkpoint for that source
and distinguish later evidence-only commits. Include next steps in the
closing response.
