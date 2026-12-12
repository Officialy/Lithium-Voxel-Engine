# R1 coordinate foundation — isolated candidate

Status: additive core module, **compiled and tested in both the standalone harness and Cargo**. Stage acceptance also requires the remaining runtime/content migration work. Legacy engine scale, GPU ABI, simulation, persistence and content remain unchanged. See [current review evidence](1cm-review-checkpoint.md), [the coordinate contract](project-bible/architecture/02-units-and-geometry.md) and [R0 preparation](1cm-fork-preparation.md).

## R0 source reconciliation

Compared the supplied crates.zip (1,172 file entries) to preserved main commit `d7be93226c0ab41b2a8d9d14a1e7b06d7b3b1394`. Raw ZIP SHA-256 evidence remains in the bible. For comparison, normalized CRLF to LF in non-binary files (Git's NUL-in-first-8-KiB heuristic), and represented each crate's LICENSE and NOTICE as the repository symlink (targets ../../LICENSE and ../../NOTICE). The Windows export materialized those symlinks as regular files; this is an archive representation difference, not an engine change. Reconstructed Git tree objects using the Git blob SHA-1 and tree modes. Results:

| Subtree | Reconstructed Git tree SHA (matches preserved checkout) |
|---|---|
| crates/lithium-app | d55c95ee4a8f5712dca656a84915d899be246dba |
| crates/lithium-audio | 4a5fc3ab9df03f48c9f5033fc30d09498c218678 |
| crates/lithium-content | 34814a65d640732b3f5dc8f1b44b5057ed99f009 |
| crates/lithium-core | 171a57e3ec5dd88f2dc6814d82daa3be63988af1 |
| crates/lithium-entity | fe1abc35555543f27df6a85c1f5c382ccbab4d93 |
| crates/lithium-gen | fdbc2b506ec6fdd46b1b1de6b7b0f1fd9bf7a341 |
| crates/lithium-net | da851fde993c51c8be6ed24398aab805818639a2 |
| crates/lithium-render | 4f4de21e52551b1528ab11ab14857a2a59d8ff94 |
| crates/lithium-server | b2b609a59c89674aac5111a5b315bf2ab42fefd1 |
| crates/lithium-sim | 9ef1c904ee9fb16401b85f8c8e92675568685760 |
| crates/lithium-stream | fe0279188083e27ec9d190524ef7eb9a50c01b52 |
| crates | 49a6d0981234f77eb5ef70dde0d0cea645236c67 |

Thus all 1,150 ordinary Git file entries and 22 restored symlink entries reconcile to the exact baseline crate tree. This does not establish runtime correctness or performance. Files outside crates were not in the archive.

## Implemented candidate

The additive module `lithium_core::centimetres` introduces private-field types with checked constructors: WorldPoint (binary64 metres), WorldVoxel (i64 centimetre cell minima), RegionKey, RegionLocal, and RebasedVoxel (i32 offsets). World domain is initially ±134,000,000 m / ±13,400,000,000 cm on every axis. Edge regions may be partly outside the domain; joining checks cell minima. These constructors bound point/cell addresses; the independent [CPU ray contract](1cm-ray-traversal.md) defines continuous clipping through the final valid cell. Negative addresses use Euclidean division and remainder. Root size is 512 cm; child widths 128, 32, 8 cm, x-fastest child order, x-fastest 8³ leaf order.

Important numeric decision: the contract says floor the exact represented binary64 input, not round the product to f64 before flooring. Multiplication by 100 can round a near-boundary point onto the wrong side. The implementation decodes IEEE-754 bits, multiplies the integer significand by 100 (fits u64), and uses a shift and remainder to perform exact floor, including subnormals and signed zero. Therefore decimal literal -0.01 as binary64 lies slightly below the exact mathematical boundary and maps to cell -2; positive 0.03 as binary64 maps to 2. This is intentional. Use integer address APIs or an explicit UI snap policy for intended decimal coordinates. Exact binary-representable 0.25 maps to 25, its immediately preceding representable neighbour to 24. No epsilon is introduced.

Rebase by subtracting i64 world positions first, then narrow only if the difference fits i32. A separate exact_f32 conversion only accepts integer magnitudes ≤2^24 cm; this is a representability bound, not a safe fractional-ray precision budget. The independent [CPU ray query](1cm-ray-traversal.md) now defines split origins and exact tie handling. GPU local-domain policy, object transforms, persistence and physical-unit migration remain pending. See [R1 units and scale](1cm-units-and-scale.md).

## Validation and remaining gates

- Python transcription of the exact-floor algorithm compared with Python Fraction(float) × 100 using 100,006 inputs: 25,000 seeded uniform points, 25,000 seeded centimetre-boundary candidates and their adjacent floats, plus edge/subnormal/signed-zero examples. All comparisons passed. Seed 100; this does **not** execute Rust.
- Six Rust unit tests cover exact represented-float floors, adjacent binary-exact boundary floats, invalid inputs/overflow, negative region seams and partial edge regions, 8,192 split/child/leaf reconstruction cases, and large-world integer rebasing. All six passed in the standalone GitHub Actions harness (see [run 48379592444](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48379592444)) and subsequent targeted Cargo runs. Current full-branch checks are recorded in [the review checkpoint](1cm-review-checkpoint.md).
- Reproduce the coordinate subset with `cargo test --locked -p lithium-core centimetres::tests`; use `scripts/check.sh` for formatting, Clippy, workspace tests and default pack loading. No existing runtime API consumers have migrated.
- R0: the original pinned workspace passed hosted CPU checks. Target Windows/release validation, adapter details and GPU measurements remain separate gates. Run GPU checks only with exclusive access and preserve the legacy baseline and its results.
- Next: review content and simulation units, then plan adapters and switch individual dependent paths only after the target baseline and relevant migration gates.
