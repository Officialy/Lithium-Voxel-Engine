//! Compare both descents over one immutable upload, including malformed V1 words.

use super::*;

pub(super) struct Traversals {
    pub(super) root: SnapshotGpu,
    leaf: SnapshotGpu,
}

impl Traversals {
    pub(super) fn new(software: &Software, packed: &PackedSnapshot) -> Self {
        Self::pair(
            software,
            SnapshotGpu::new(&software.device, packed).unwrap(),
        )
    }

    pub(super) fn upload(software: &Software, packed: &PackedSnapshot, words: &[u32]) -> Self {
        let root = SnapshotGpu::upload(&software.device, packed, words).unwrap();
        Self::pair(software, root)
    }

    fn pair(software: &Software, root: SnapshotGpu) -> Self {
        let leaf = root
            .with_q12_traversal(&software.device, Q12Traversal::LastLeaf)
            .unwrap();
        assert_eq!(root.buffer, leaf.buffer);
        assert_ne!(root.trace_q12, leaf.trace_q12);
        Self { root, leaf }
    }

    pub(super) fn trace(&self, software: &Software, rays: &[CmRayQ12]) -> Vec<CmHit> {
        let trace = |gpu: &SnapshotGpu| {
            gpu.trace_q12(&software.device, &software.queue, rays)
                .unwrap()
        };
        let root = trace(&self.root);
        let leaf = trace(&self.leaf);
        assert_eq!(root.len(), rays.len());
        assert_eq!(leaf.len(), rays.len());
        for ((ray, a), b) in rays.iter().zip(&root).zip(&leaf) {
            assert_eq!(
                bytemuck::bytes_of(a),
                bytemuck::bytes_of(b),
                "Q12 {ray:?}, root {a:?}, last leaf {b:?}"
            );
        }
        root
    }
}

// Every visit lands in a mixed leaf, costing one root and three child
// probes even when the cached reference can skip the descent.
fn budgets(software: &Software) -> usize {
    let window = window([-WORLD_LIMIT_CM / 512; 3], [1; 3]);
    let mut world = world();
    region(&mut world, window, [0; 3], 0);
    for axis in 0..3 {
        edit(&mut world, window, rotate([7, 0, 0], axis), 7);
        edit(&mut world, window, rotate([10, 1, 0], axis), 13);
    }
    let snapshot = world.snapshot();
    let gpu = Traversals::new(software, &packed(&snapshot, window));
    let mut totals = Totals::default();
    for axis in 0..3 {
        // Same leaf, then a crossing in each direction. A stale reference
        // would give different materials on the two sides of the boundary.
        for (x, y, end) in [(0, 0, 7), (0, 1, 10), (15, 0, 7)] {
            let delta: i32 = end - x;
            let steps = delta.unsigned_abs();
            let cost = 4 * (steps + 1);
            let rays: Vec<_> = (0..=cost + 1)
                .map(|work| {
                    ray_q12(
                        rotate([x, y, 0], axis),
                        [2048; 3],
                        rotate([delta * Q, 0, 0], axis),
                        work,
                    )
                })
                .collect();
            let hits = batch(software, &gpu, &snapshot, &rays, &mut totals);
            for (ray, hit) in rays.iter().zip(hits) {
                let current = x + delta.signum() * (ray.work / 4).min(steps) as i32;
                assert_eq!(hit.cell, rotate([current, y, 0], axis), "{ray:?}");
                assert_eq!(hit.probes, ray.work.min(cost));
                assert_eq!(
                    hit.kind(),
                    Some(if ray.work < cost {
                        CmStatus::Budget
                    } else {
                        CmStatus::Hit
                    })
                );
            }
        }
    }
    assert_eq!(totals.hits, 18);
    assert_eq!(totals.budget, 336);
    totals.rays
}

fn malformed_selector(software: &Software) -> usize {
    let window = window([0; 3], [1; 3]);
    let mut world = world();
    region(&mut world, window, [0; 3], 0);
    let packed = packed(&world.snapshot(), window);
    let leaf = CompressedLeaf::encode(&std::array::from_fn(|i| (i % 3) as u8));
    assert_eq!(leaf.codec(), LeafCodec::Palette2);
    let mut words = super::super::codecs::leaf_words(&leaf);
    // The first selector byte follows the header and four palette bytes.
    // Leave cell 0 as air. Cell 1 selects an absent fourth material.
    let selectors = words[13] as usize + 2;
    words[selectors] |= 3 << 2;
    let gpu = Traversals::upload(software, &packed, &words);
    let mut rays: Vec<_> = (0..=9)
        .map(|work| ray_q12([0; 3], [2048; 3], [Q, 0, 0], work))
        .collect();
    // Ending on the plane must never inspect the invalid selector.
    rays.push(ray_q12([0; 3], [2048; 3], [Q / 2, 0, 0], 4));
    let hits = gpu.trace(software, &rays);
    for (ray, hit) in rays.iter().zip(&hits) {
        if ray.displacement_q12[0] == Q / 2 {
            assert_eq!(hit.kind(), Some(CmStatus::Miss));
            assert_eq!(hit.probes, 4);
        } else {
            assert_eq!(hit.cell, [i32::from(ray.work >= 4), 0, 0]);
            assert_eq!(hit.probes, ray.work.min(8));
            assert_eq!(
                hit.kind(),
                Some(if ray.work < 8 {
                    CmStatus::Budget
                } else {
                    CmStatus::InvalidSnapshot
                })
            );
        }
    }
    hits.len()
}

pub(super) fn check_reuse(software: &Software) {
    let budgets = budgets(software);
    let corrupt = malformed_selector(software);
    eprintln!(
        "Q12 last-leaf parity: {budgets} budget records, {corrupt} malformed-selector records"
    );
}
