#!/usr/bin/env bash
# CPU-only foundation checks. No graphics adapter or renderer is opened.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
rustc --edition=2024 --test scripts/cm_foundation.rs -o "$tmp/cm_foundation"
"$tmp/cm_foundation"
cargo test --locked -p lithium-core centimetres::tests
cargo test --locked -p lithium-core cm_scale::tests
cargo test --locked -p lithium-core units::tests
cargo test --locked -p lithium-core --lib cm_leaf::tests
cargo test --locked -p lithium-core --lib cm_store::tests
cargo test --locked -p lithium-core --lib cm_tree::
cargo test --locked -p lithium-core --lib cm_ray::
cargo test --locked -p lithium-render --test cm_scale_wgsl
cargo test --locked -p lithium-render --lib cm_gpu::tests
cargo fmt --all -- --check
rustfmt --edition 2024 --check scripts/cm_foundation.rs scripts/cm_leaf_bench.rs scripts/cm_store_bench.rs
