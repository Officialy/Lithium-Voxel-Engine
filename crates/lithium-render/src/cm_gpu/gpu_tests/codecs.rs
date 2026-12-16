use super::*;

// A checked, independent fixture encoder: one 512->128->32->8 branch path.
// It can exercise the Uniform leaf decoder even though TreeWorld collapses
// uniform leaves to inline references before normal export.
pub(super) fn leaf_words(leaf: &CompressedLeaf) -> Vec<u32> {
    let payload_words = leaf.encoded_len() / 4;
    let mut words = vec![
        SNAPSHOT_MAGIC,
        SNAPSHOT_VERSION,
        (34 + payload_words) as u32,
        1,
        1,
        1,
        1,
        17,
        3,
        29,
        3,
        32,
        1,
        34,
        payload_words as u32,
        0,
        1 << 30,
    ];
    for first in 0..3 {
        words.extend([first, 1, 0, 0]);
    }
    words.extend([(1 << 30) | 1, (1 << 30) | 2, 2 << 30]);
    words.extend([0, leaf.encoded_len() as u32]);
    for chunk in leaf.as_bytes().as_chunks::<4>().0 {
        words.push(u32::from_le_bytes(*chunk));
    }
    assert_eq!(words.len(), words[2] as usize);
    words
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_decodes_every_leaf_codec() {
    let software = software();
    let window = window([0; 3], [1; 3]);
    let mut sparse = [7; 512];
    sparse[3] = 255;
    sparse[511] = 0;
    let cases: [(&str, DenseLeaf, LeafCodec); 7] = [
        ("uniform leaf", [11; 512], LeafCodec::Uniform),
        (
            "two non-air IDs",
            std::array::from_fn(|i| 5 + (i % 2) as u8),
            LeafCodec::Binary,
        ),
        (
            "three-entry palette",
            std::array::from_fn(|i| (i % 3) as u8),
            LeafCodec::Palette2,
        ),
        (
            "five-entry palette",
            std::array::from_fn(|i| (i % 5) as u8),
            LeafCodec::Palette4,
        ),
        (
            "sixteen-entry palette",
            std::array::from_fn(|i| (i % 16) as u8),
            LeafCodec::Palette4,
        ),
        (
            "raw material bytes",
            std::array::from_fn(|i| (i % 17) as u8),
            LeafCodec::Raw8,
        ),
        (
            "solid sparse default and air exception",
            sparse,
            LeafCodec::Sparse,
        ),
    ];
    let mut totals = Totals::default();
    for (name, cells, codec) in cases {
        let leaf = CompressedLeaf::encode(&cells);
        assert_eq!(leaf.codec(), codec, "{name}");
        let mut world = world();
        region(&mut world, window, [0; 3], 0);
        let edits: Vec<_> = cells
            .iter()
            .enumerate()
            .map(|(i, &material)| {
                let cell = [(i & 7) as i32, ((i >> 3) & 7) as i32, (i >> 6) as i32];
                (point(window, cell), material)
            })
            .collect();
        world.edit(world.snapshot().revision(), &edits).unwrap();
        let snapshot = world.snapshot();
        let packed = packed(&snapshot, window);
        let gpu = SnapshotGpu::upload(&software.device, &packed, &leaf_words(&leaf)).unwrap();
        let queries: Vec<_> = edits
            .iter()
            .map(|&(cell, _)| CmRay::lookup(window, cell, 4).unwrap())
            .collect();
        lookup_batch(&software, &gpu, &snapshot, &queries, &mut totals);
        let rays: Vec<_> = (0..64)
            .map(|i| ray([0, i & 7, i >> 3], [0, 2, 2], [8, 0, 0], 100))
            .collect();
        trace_batch(&software, &gpu, &snapshot, &rays, &mut totals);
        eprintln!("centimetre GPU codec {name}: 512 material lookups and 64 strict rays");
    }
    assert_eq!(totals.lookups, 7 * 512);
    assert_eq!(totals.rays, 7 * 64);
    eprintln!("centimetre GPU codec totals: {totals:?}");
}
