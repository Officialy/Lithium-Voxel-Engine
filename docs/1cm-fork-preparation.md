# Centimetre hard fork — R0 preparation

Status: documentation bootstrap complete; isolated R1 coordinate candidate added. The legacy engine still uses 16 voxels per metre. No legacy coordinate paths, shaders, saves, default content, dependencies, or external VoxelFluids code have been changed. The R1 candidate is not a passed stage gate; 13 standalone and targeted Cargo core tests plus one headless Naga test passed in GitHub Actions; full workspace and hardware baseline remain pending.

Baseline: `d7be93226c0ab41b2a8d9d14a1e7b06d7b3b1394` on `main`. Keep this ref reproducible. The current ARCHITECTURE.md and systems documents describe the legacy engine; the project bible describes the proposed fork. Reconcile both as each feature lands, rather than making the legacy docs describe unimplemented features.

## Import gate

The original 32-file R0.1 archive is **fully imported** on this preparation branch. Every archive file's Git blob SHA was verified against the original bytes, including CSV/TSV line endings. The documentation import gate is complete; the independent R0 build and hardware baseline remain pending.

Original ZIP SHA-256: `867f339dbe41c75f41bd2e3d486095a817b42f2a27a80dce31ec614d7196d219`.

## R0 checklist

- [x] Identify the fork and preserve the main baseline.
- [x] Inspect the root Cargo manifest, existing agent guidance, documentation index and CLI.
- [x] Establish the fork scope, staged roadmap and executable reference oracle.
- [x] Import and validate all 32 project-bible files.
- [x] Compare archive with the preserved checkout: [source reconciliation](1cm-coordinate-foundation.md#r0-source-reconciliation). All 11 crate tree hashes match after normalizing text line endings and restoring licence/notice symlinks.
- [ ] Record OS, Rust toolchain (workspace requires Rust 1.95), GPU adapter, backend, driver, feature/limit query and current commit.
- [ ] Build and test the original workspace at the preserved baseline. Capture failures without silently modifying baseline code.
- [ ] Record representative no-water offscreen, flight and trace measurements at fixed settings; preserve raw results outside the repository's tracked files unless explicitly approved as curated evidence.
- [ ] Record existing water reference separately. Do not run GPU jobs concurrently with another active session.
- [ ] Resolve R1 coordinate and material-unit contracts and write the first differential tests.

## Verified existing commands (not executed by this preparation)

From the repository root:

```sh
rustc --version
cargo --version
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check
python docs/project-bible/tools/reference_oracle.py
```

Existing GPU trace parity command (exclusive GPU access required):

```sh
cargo test --release -p lithium-render --locked -- --ignored
```

Example no-water baseline, using flags present in docs/CLI.md:

```sh
cargo run --release --locked -p lithium-app -- --offscreen --no-water --size 1920x1080 --frames 248 --bench --bench-json baseline-dry.json
cargo run --release --locked -p lithium-app -- --offscreen --no-water --size 1920x1080 --fly 0,0,-50 --frames 600 --bench --bench-json baseline-flight.json
```

Use the existing scripts/check.sh, docs/WORLD_SEED.md and docs/STANDARDS.md to complete the baseline. CLI FOV is horizontal; the bible's reference FOV is vertical. At 16:9, vertical 60 degrees corresponds to about horizontal 91.49 degrees; explicitly set the chosen FOV and record it for like-for-like benchmarks. Verify the actual render preset, internal resolution, upscaler, lighting, and warmup before interpreting any numbers.

## First implementation work package (after baseline)

WP01/WP02: create explicit coordinate/unit types and negative-coordinate reference tests without immediately changing the global voxel density. Introduce checked integer centimetre addresses, Euclidean region splitting, camera-relative GPU conversions, and tests at large world coordinates. Keep legacy rendering operational through adapters; only change the actual geometry scale once dependent paths have migrated.

Water remains independent. Use the existing no-water flag for dry baselines. Preserve legacy water code until replacement gates are satisfied; no VoxelFluids dependency or external mutation at this stage.

## Gate status

An isolated [R2 canonical leaf codec](1cm-leaf-codec.md) and [CPU leaf store](1cm-leaf-store.md) are available for experimental validation; neither replaces legacy Brick nor alters active world geometry.

Reference oracle and isolated Rust foundation tests passed; full engine tests, GPU profiling, and VoxelFluids integration have not been run. The isolated coordinate candidate and tests are documented in [R1 coordinate foundation](1cm-coordinate-foundation.md) and [R1 units and scale](1cm-units-and-scale.md). Do not integrate it into the active world until the baseline is captured and the Rust tests pass. No performance claims.

## Hosted CPU baseline workflow

The [R0 legacy baseline workflow](../.github/workflows/r0-legacy-baseline.yml) checks out the original pinned commit rather than the experimental branch's source. It runs formatting, headless workspace tests, clippy and default pack load on a hosted Linux CPU runner; it does not build release binaries, open a graphics adapter, or measure the target machine. Results are pending at creation and must be checked against the job logs. This does not satisfy the exclusive target-GPU, driver/limits, benchmark or target-OS requirements.

## Completed hosted CPU baseline

[Run 48390561156](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48390561156) succeeded on pinned legacy commit: formatting, headless workspace tests, Clippy and default pack load all passed; logs inspected. Target Windows/GPU baseline, release build and adapter limits remain unverified. The new [R3 exact tree prototype](1cm-tree.md) is isolated and does not change the live engine.
