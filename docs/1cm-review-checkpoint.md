# Centimetre CPU review checkpoint — 10 December 2026

This is the CPU-stage checkpoint. The following day's
[bounded GPU snapshot slice](1cm-gpu-snapshot.md) documents the subsequent
export, compute-query implementation and its separate validation limits.

This review starts from `b05f47ff8c4750c0d777db19a976aaea08d2cb66` on
`hard-fork/1cm-foundation`. The preserved legacy baseline remains
`d7be93226c0ab41b2a8d9d14a1e7b06d7b3b1394`. The branch is an experimental
CPU backend; active engine density remains 16 cells per metre.

Implementation commit:
[`d8e044e20eb1cbe7b016df1e277824eece67e5a8`](https://github.com/Officialy/Lithium-Voxel-Engine/commit/d8e044e20eb1cbe7b016df1e277824eece67e5a8).
Expanded hosted validation:
[run 48589419212](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48589419212).

## Review of the previous work

The previously outstanding integrated job in
[run 48431877296](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48431877296)
completed successfully: 38 foundation tests passed in standalone and
targeted Cargo execution, plus the headless generated-scale WGSL check.
The original pinned workspace had already passed formatting, workspace
tests, Clippy and pack loading in
[run 48390561156](https://github.com/Officialy/Lithium-Voxel-Engine/actions/runs/48390561156).
Those are distinct baselines; the original baseline did not validate later
experimental code.

Independent review of canonical leaf decoding, interning, coordinate
bounds, Tree64 queries and staged edits found no confirmed geometry or
atomicity defect. The documented limitations remain material: budgets are
logical admissions, current-directory copying is proportional to region
count, historical snapshots retain allocations, and there is no durable
journal or procedural overlay yet.

The broader local check did expose four existing Clippy findings which the
targeted workflow had missed: two manual multiple checks and two prohibited
floating integer-power calls. The multiple checks now use `is_multiple_of`;
area/volume scale factors are computed as integer products. The original
centimetre modules and standalone scripts are formatted. No lint is
suppressed, and no legacy runtime consumer was migrated.

Mixed box fills also needed independent differential coverage. Two new
tests execute 216 mixed edit/fill transactions over three 8,640-cell dense
fixtures at negative, internal and region boundaries, retain 18 historical
snapshots, and check failure at every insufficient work allowance for a
multi-region fill. This complements the existing 10,000-cell-edit test.

## New implementation

`cm_ray` adds first-non-air CPU traversal with a canonical split origin and
half-open displacement segment. It skips uniform air, uses exact represented
binary64 plane ordering, reconstructs integer cell ownership without a
rounded world-position floor, advances tied axes together, and returns
explicit unknown/budget outcomes. Hit cells and entry faces are exact;
the reported metre distance is approximate. See
[the API, numerical policy and bounds](1cm-ray-traversal.md).

An independent dense 64³ integer-rational oracle compares 4,096 seeded and
2,736 boundary/tie segments. The committed tests also cover subnormal
offsets, nearly simultaneous crossings, exclusive endpoints, thin walls,
negative/far coordinates and old snapshot revisions.

A separate review probe compiled the actual numerical helper and compared
12,000 crossing-order decisions and 12,000 endpoint decisions with Python
`Fraction`; all matched. This is supplementary review evidence, not a
replacement for committed regression tests or a claim about GPU behavior.

## Validation

Local environment: Linux, Rust/Cargo 1.100.1. Validation uses the complete
checkout. ALSA development metadata points to the host's existing ALSA
1.2.14 runtime. No graphics adapter is opened.

| Check | Result |
|---|---|
| Dependency-free foundation harness | PASS: 54 passed, 0 failed, 0 ignored |
| Full workspace formatting | PASS |
| Standalone/benchmark script formatting | PASS |
| Full workspace/all-target Clippy with warnings denied | PASS |
| Full workspace tests | PASS: 1,664 passed, 0 failed, 78 ignored |
| Separate default pack load | PASS: 1 passed (a repeat of a workspace test) |
| Expanded hosted CI | PASS: both standalone and full-workspace jobs |

Foundation breakdown: coordinates 6, scale 2, units 5, codecs 6, interner 9,
tree 12 and ray 14. The ray's two differential tests contain the 6,832
individual segment cases; those are not 6,832 separate Rust test functions.

The completed hosted log independently confirms the same 1,664 workspace
passes, 78 ignored tests, separate pack-load pass and `check.sh: all passed`
marker on implementation commit `d8e044e20eb1cbe7b016df1e277824eece67e5a8`.
Its standalone job passed all 54 tests and both existing benchmark steps.
No Rust/compiler warnings were emitted. Subsequent commits recording this
evidence and the next GPU plan change documentation only.

Reproduction from the repository root:

```sh
rustc --edition=2024 --test scripts/cm_foundation.rs -o /tmp/cm_foundation
/tmp/cm_foundation
rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 scripts/check.sh
```

The initial full test build filled the 20 GiB scratch volume with generated
debug/incremental files before test execution. Removing generated build
output and omitting debug symbols/incremental caches addresses that
environment limit; test selection, optimization and assertions are
unchanged. The compact build completed `scripts/check.sh` with exit code 0
and its `all passed` marker. The expanded
`cm-foundation.yml` uses the same settings and executes the full repository
check script, including the headless WGSL integration test, instead of
only selected module filters. Nested ray/tree test files trigger CI.

## Remaining gates

- Target Windows release build, actual adapter/driver/limits and controlled
  dry/GPU baselines on the reference machine.
- Checked snapshot-to-GPU representation and CPU/GPU hit parity, followed
  by a visible interactive centimetre scene.
- Durable snapshots/journal, save/evict correctness, procedural base and edit
  overlays; material solidity/opacity policies and transformed objects.
- Measured traversal/memory tradeoffs before selecting the production
  algorithm. The fixed-limb CPU reference is not a performance claim.

The broader R1–R4 stage gates remain open. No external VoxelFluids source,
existing save format, content pack or active world consumer is changed.

The [next GPU slice audit](1cm-gpu-next-slice.md) identifies concrete export,
layout, shader-composition and parity-test dependencies in the existing
source. It is a proposed implementation sequence, not completed GPU work.
