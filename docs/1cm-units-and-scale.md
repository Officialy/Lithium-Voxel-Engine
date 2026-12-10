# R1 — physical units and generated scale contract

Status: isolated candidate; the original 13 coordinate/scale/unit tests passed standalone and in targeted Cargo execution, and the headless Naga check passed separately. Current expanded branch checks are recorded in [the review checkpoint](1cm-review-checkpoint.md). The original hosted CPU baseline passed; target Windows/release/GPU gates remain pending. No legacy runtime consumers changed. This work builds on [coordinate foundation](1cm-coordinate-foundation.md), [geometry contract](project-bible/architecture/02-units-and-geometry.md) and [R1 roadmap](project-bible/planning/16-roadmap.md).

## Implementation

- `lithium_core::cm_scale` owns the experimental geometry scale. The existing public constants in `centimetres` are re-exported for compatibility. Finest cell = 1 cm, leaf 8³, Tree64 subdivisions 4³, three internal levels per 512³ root. Render LODs 0–11 have dyadic edges 1–2048 cm, independent of the tree. LOD bounds are checked, not silently clamped.
- `wgsl_constants()` generates a WGSL preamble directly from Rust constants. No shader i64 support required; absolute world coordinates stay CPU-side. The generator is deliberately not included in the legacy shader loader. A headless Naga integration test parses and validates an experimental compute module with baseline capabilities. This checks syntax and semantics, not GPU execution, ABI layouts or traversal parity.
- `lithium_core::units`: private-field validated SI magnitudes for length, area, volume, duration, density and mass; signed velocity; exact discrete length (u64), area and volume (u128). Checked operations avoid integer wrapping, invalid physical inputs and nonfinite products. Float outputs are approximations (underflow/rounding follows binary64). The count wrappers do not confer allocation authority or imply a bounded world coordinate. Exact counts and integer millilitres are not the entire future fractional fluid ledger.
- Legacy 16 cells/m conversion uses integer rational arithmetic. One legacy cell = 25/4 cm; only multiples of four align exactly. For example, 1 legacy voxel returns NotCellAligned, 4 returns 25 cm, 16 returns 100 cm. Nonaligned assets retain physical dimensions until their rasterization policy is selected. No implicit nearest rounding.

## Verification

The integrated [Actions run 48379821445](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48379821445) also passed: 6 coordinate, 2 scale, 5 unit tests in Cargo and 1 headless Naga validation test. Logs inspected. That run did not establish full workspace or GPU validation; see the current review checkpoint for subsequent CPU evidence.

GitHub Actions [run 48379592444](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48379592444), commit `161aa60f6d06fee8a843372ab2887e4d8a83a2a0`: Rust 1.100.1, standalone harness compiled and executed **13 passed, 0 failed** (6 coordinate, 2 scale, 5 units). Job log independently inspected. Cargo workspace, Naga integration and GPU tests are separate gates, not established by this run.

The Rust source contains 7 scale/unit tests: 2 scale tests and 5 unit tests. Existing 6 coordinate tests remain intact. The renderer integration test is headless and uses the existing Naga dev dependency; no new dependencies or Cargo lockfile changes. The initial standalone harness compiled these three std-only modules; it now also covers leaves, interning, Tree64 and CPU rays without workspace dependencies.

Run:

```sh
bash scripts/check_cm_foundation.sh
```

Or just the dependency-free subset:

```sh
rustc --edition=2024 --test scripts/cm_foundation.rs -o /tmp/cm_foundation
/tmp/cm_foundation
```

A CPU-only GitHub Actions workflow runs the standalone harness and has a separate integrated job for the full repository checks, including Naga. The generated preamble test is not a substitute for shader ABI or GPU validation. COORD-010 is partially addressed by the 1 m cube count and SI mass test; rendering, collision, and content dimensions are still unverified. The [CPU ray tests](1cm-ray-traversal.md) exercise translated queries, while the render/GPU portions of COORD-006/008 remain open. No test-catalog gate is marked passed prematurely.

## Next

Complete the target Windows release build and hardware baseline, then migrate physical-unit consumers one at a time (object mass/inertia, material lengths, gameplay brush geometry, generation). Keep legacy content and shader constants intact until a tested centimetre backend is ready. [R2 compressed leaves and sharing](1cm-leaf-store.md) and the [R3 CPU tree](1cm-tree.md) are implemented independently; their broader stage gates remain open.
