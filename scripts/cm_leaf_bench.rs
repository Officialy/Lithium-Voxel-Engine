//! Deterministic synthetic leaf microbenchmark (not a game or GPU benchmark).
//! rustc --edition=2024 -O scripts/cm_leaf_bench.rs -o /tmp/cm_leaf_bench

#[path = "../crates/lithium-core/src/cm_leaf.rs"]
pub mod cm_leaf;
#[path = "../crates/lithium-core/src/cm_scale.rs"]
pub mod cm_scale;

use cm_leaf::{CompressedLeaf, DenseLeaf};
use std::hint::black_box;
use std::time::Instant;

const ITERATIONS: usize = 10_000;
const LOOKUPS: usize = 1_000_000;

fn next(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

fn main() {
    let mut seed = 0x8a53_19b7;
    let raw: DenseLeaf = std::array::from_fn(|i| ((i + next(&mut seed) as usize) % 256) as u8);
    let mut sparse = [7; 512];
    sparse[1] = 0;
    sparse[100] = 3;
    sparse[511] = 255;
    let cases: [(&str, DenseLeaf); 7] = [
        ("air", [0; 512]),
        ("stone", [7; 512]),
        (
            "surface",
            std::array::from_fn(|i| if i / 64 < 4 { 7 } else { 0 }),
        ),
        ("palette4_ids", std::array::from_fn(|i| (i % 4) as u8)),
        ("palette16_ids", std::array::from_fn(|i| (i % 16) as u8)),
        ("raw_noise", raw),
        ("sparse_edits", sparse),
    ];
    let indices: Vec<usize> = (0..LOOKUPS)
        .map(|_| next(&mut seed) as usize % 512)
        .collect();

    println!(
        "fixture,codec,serialized_bytes,encode_ns,decode_ns,compressed_get_ns,dense_get_ns,single_edit_ns,batch_32_edit_ns"
    );
    for (name, cells) in cases {
        let leaf = CompressedLeaf::encode(&cells);
        assert_eq!(leaf.decode(), cells);
        // Warm each access path before measuring.
        for &index in indices.iter().take(4096) {
            black_box(leaf.get(black_box(index)));
            black_box(cells[black_box(index)]);
        }
        for _ in 0..100 {
            black_box(CompressedLeaf::encode(black_box(&cells)));
            black_box(leaf.decode());
        }
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            black_box(CompressedLeaf::encode(black_box(&cells)));
        }
        let encode_ns = start.elapsed().as_nanos() as f64 / ITERATIONS as f64;
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            black_box(black_box(&leaf).decode());
        }
        let decode_ns = start.elapsed().as_nanos() as f64 / ITERATIONS as f64;
        let start = Instant::now();
        for &index in &indices {
            black_box(black_box(&leaf).get(black_box(index)));
        }
        let get_ns = start.elapsed().as_nanos() as f64 / LOOKUPS as f64;
        let start = Instant::now();
        for &index in &indices {
            black_box(black_box(&cells)[black_box(index)]);
        }
        let dense_ns = start.elapsed().as_nanos() as f64 / LOOKUPS as f64;
        let start = Instant::now();
        for &index in indices.iter().take(ITERATIONS) {
            black_box(leaf.with_edit(black_box(index), cells[index] ^ 1).unwrap());
        }
        let edit_ns = start.elapsed().as_nanos() as f64 / ITERATIONS as f64;
        let start = Instant::now();
        for batch in indices.chunks_exact(32).take(ITERATIONS) {
            let mut dense = leaf.decode();
            for &index in batch {
                dense[black_box(index)] ^= 1;
            }
            black_box(CompressedLeaf::encode(black_box(&dense)));
        }
        let batch_ns = start.elapsed().as_nanos() as f64 / ITERATIONS as f64;
        println!(
            "{name},{:?},{},{encode_ns:.2},{decode_ns:.2},{get_ns:.2},{dense_ns:.2},{edit_ns:.2},{batch_ns:.2}",
            leaf.codec(),
            leaf.encoded_len()
        );
    }
}
