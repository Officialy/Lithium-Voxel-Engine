//! Synthetic CPU interner experiment; not representative engine telemetry.
//! rustc --edition=2024 -O scripts/cm_store_bench.rs -o /tmp/cm_store_bench

#[path = "../crates/lithium-core/src/cm_leaf.rs"]
pub mod cm_leaf;
#[path = "../crates/lithium-core/src/cm_scale.rs"]
pub mod cm_scale;
#[path = "../crates/lithium-core/src/cm_store.rs"]
pub mod cm_store;

use cm_leaf::{CompressedLeaf, DenseLeaf};
use cm_store::{LeafStore, RegistryKey};
use std::collections::HashSet;
use std::hint::black_box;
use std::time::Instant;

const LEAVES: usize = 4096;
const EDITS: usize = 1024;
const TIGHT_CLASSES: [usize; 6] = [32, 64, 80, 144, 288, 528];

fn random(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

fn dense_fixture(kind: usize, index: usize, seed: &mut u32) -> DenseLeaf {
    match kind {
        0 => [(index % 8) as u8; 512],
        1 => {
            let height = 1 + index % 7;
            let material = 1 + (index / 7 % 16) as u8;
            std::array::from_fn(|i| if i / 64 < height { material } else { 0 })
        }
        2 => {
            let mut dense = [7; 512];
            dense[index % 512] = 0;
            dense[(index + 17) % 512] = (1 + index / 512) as u8;
            dense
        }
        3 => match index % 4 {
            0 => dense_fixture(0, index, seed),
            1 => dense_fixture(1, index, seed),
            2 => dense_fixture(2, index, seed),
            _ => dense_fixture(4, index, seed),
        },
        _ => std::array::from_fn(|_| random(seed) as u8),
    }
}

fn main() {
    println!(
        "fixture,logical_leaves,unique_leaves,unshared_serialized_bytes,shared_serialized_bytes,pow2_charge_bytes,tight_charge_bytes,aligned16_charge_bytes,intern_ns_per_leaf,edit32_ns_per_batch,snapshot_peak_charge,after_edit_release_charge,final_charge,final_index"
    );
    for (kind, name) in [
        "uniform_repeated",
        "surface_repeated",
        "sparse_overrides",
        "mixed_synthetic",
        "unique_noise",
    ]
    .into_iter()
    .enumerate()
    {
        let mut seed = 0x6a09_e667;
        let leaves: Vec<_> = (0..LEAVES)
            .map(|index| dense_fixture(kind, index, &mut seed))
            .collect();
        // Large enough to avoid conflating throughput with budget rejection.
        let mut store = LeafStore::new(RegistryKey([1; 32]), 32 << 20, LEAVES + EDITS);
        let unshared: usize = leaves
            .iter()
            .map(|cells| CompressedLeaf::encode(cells).encoded_len())
            .sum();
        let mut handles = Vec::with_capacity(LEAVES);
        let start = Instant::now();
        for cells in &leaves {
            handles.push(store.intern_dense(black_box(cells)).unwrap());
        }
        let intern_ns = start.elapsed().as_nanos() as f64 / LEAVES as f64;
        let stats = store.stats();
        let unique: HashSet<_> = handles.iter().map(|h| h.leaf().as_bytes()).collect();
        assert_eq!(unique.len(), stats.live_entries);
        assert_eq!(
            unique.iter().map(|b| b.len()).sum::<usize>(),
            stats.serialized_payload
        );
        let tight: usize = unique
            .iter()
            .map(|b| *TIGHT_CLASSES.iter().find(|&&n| n >= b.len()).unwrap())
            .sum();
        let aligned: usize = unique.iter().map(|b| b.len().div_ceil(16) * 16).sum();
        drop(unique);

        // Hold old snapshots while independently editing selected leaves.
        // The source fixtures stay live for the duration of this phase.
        let snapshots = handles.clone();
        let mut batches = Vec::with_capacity(EDITS);
        for i in 0..EDITS {
            let mut batch = [(0, 0); 32];
            for edit in &mut batch {
                let index = random(&mut seed) as usize % 512;
                *edit = (index, random(&mut seed) as u8);
            }
            batches.push((i, batch));
        }
        let start = Instant::now();
        for (i, edits) in &batches {
            handles[*i] = store.edit_batch(&snapshots[*i], black_box(edits)).unwrap();
        }
        let edit_ns = start.elapsed().as_nanos() as f64 / EDITS as f64;
        let peak = store.stats().charged_payload;
        for (i, edits) in &batches {
            let mut expected = leaves[*i];
            for &(cell, material) in edits {
                expected[cell] = material;
            }
            assert_eq!(handles[*i].leaf().decode(), expected);
            assert_eq!(snapshots[*i].leaf().decode(), leaves[*i]);
        }
        drop(snapshots);
        let after_edit = store.stats().charged_payload;
        drop(handles);
        store.compact_index();
        let final_stats = store.stats();
        assert_eq!(final_stats.charged_payload, 0);
        assert_eq!(final_stats.indexed_entries, 0);
        println!(
            "{name},{LEAVES},{},{unshared},{},{},{tight},{aligned},{intern_ns:.2},{edit_ns:.2},{peak},{after_edit},{},{}",
            stats.live_entries,
            stats.serialized_payload,
            stats.charged_payload,
            final_stats.charged_payload,
            final_stats.indexed_entries,
        );
    }
}
