//! Dependency-free test root for the isolated centimetre foundation.
//! Run from any checkout with rustc --edition 2024 --test scripts/cm_foundation.rs.
//! Cargo tests remain the authoritative integrated validation.

#[path = "../crates/lithium-core/src/centimetres.rs"]
pub mod centimetres;
#[path = "../crates/lithium-core/src/cm_scale.rs"]
pub mod cm_scale;
#[path = "../crates/lithium-core/src/units.rs"]
pub mod units;

#[path = "../crates/lithium-core/src/cm_leaf.rs"]
pub mod cm_leaf;

#[path = "../crates/lithium-core/src/cm_store.rs"]
pub mod cm_store;

#[path = "../crates/lithium-core/src/cm_tree.rs"]
pub mod cm_tree;

#[path = "../crates/lithium-core/src/cm_ray.rs"]
pub mod cm_ray;
