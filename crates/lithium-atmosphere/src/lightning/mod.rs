//! Persistent electrical topology, pulse envelopes and distributed sound sources.
//!
//! The field and growth modules are bounded sequential CPU references. They are
//! validation oracles for future GPU implementations, not per-frame engine work.

pub mod field;
pub mod graph;
pub mod growth;
pub mod laboratory;
pub mod pulse;
pub mod record;
pub mod refinement;
pub mod schedule;
pub mod thunder;
