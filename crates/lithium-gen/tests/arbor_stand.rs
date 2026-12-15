use lithium_core::centimetres::WorldVoxel;
use lithium_gen::arbor::{
    BranchCuts, Planting, TreeAsset, TreeCatalogue, VoxelSampler, generate, grow_in_stand,
};

fn sites() -> [Planting; 2] {
    let c = TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))
    .unwrap();
    [0, 3].map(|i| Planting {
        base: WorldVoxel::new([90 * i as i64, 0, 0]).unwrap(),
        recipe: c.specimens[i].clone(),
    })
}
fn tree(s: &[Planting], i: usize) -> TreeAsset {
    grow_in_stand(s, i, Default::default()).unwrap()
}

#[test]
fn competition_is_local_directional_and_order_independent() {
    let mut s = sites();
    let alone = generate(&s[0].recipe, Default::default()).unwrap();
    assert_eq!(tree(&s[..1], 0).stable_hash(), alone.stable_hash());
    let grouped = tree(&s, 0);
    let east = |t: &TreeAsset| {
        t.branches
            .iter()
            .flat_map(|b| &b.points)
            .map(|p| p.position.x.max(0.))
            .sum::<f32>()
    };
    assert!(east(&grouped) < east(&alone) * 0.90);
    assert!(grouped.foliage.len() < alone.foliage.len());
    s.reverse();
    for site in &mut s {
        site.base = WorldVoxel::new(site.base.cm().map(|v| v - 1_000_000)).unwrap();
    }
    assert_eq!(grouped.stable_hash(), tree(&s, 1).stable_hash());
    s[0].base = WorldVoxel::new([10000, 0, 0]).unwrap();
    assert_eq!(tree(&s, 1).stable_hash(), alone.stable_hash());
    s[0].base = s[1].base;
    assert!(grow_in_stand(&s, 1, Default::default()).is_err());
    assert!(grow_in_stand(&[], 0, Default::default()).is_err());
    assert!(grow_in_stand(&vec![s[0].clone(); 257], 0, Default::default()).is_err());
}
#[test]
fn cuts_reindex_and_require_the_original_graph() {
    let s = sites();
    let t = tree(&s, 0);
    let id = t
        .branches
        .iter()
        .find(|b| b.order == 1 && !b.dead && b.points[0].position.y > 1.)
        .unwrap()
        .id;
    let mut edit = BranchCuts {
        original: format!("{:016x}", t.stable_hash()),
        branches: vec![id],
    };
    let saved = toml::to_string(&edit).unwrap();
    let after = toml::from_str::<BranchCuts>(&saved)
        .unwrap()
        .replay(&t)
        .unwrap();
    after.validate().unwrap();
    assert!(after.branches.len() + 1 < t.branches.len());
    assert!(after.foliage.len() < t.foliage.len());
    assert!(edit.replay(&after).is_err());
    assert!(edit.replay(&tree(&s[..1], 0)).is_err());
    for bad in [vec![0], vec![id, id], vec![u32::MAX]] {
        edit.branches = bad;
        assert!(edit.replay(&t).is_err());
    }
}
#[test]
fn signed_unaligned_blocks_match_point_samples() {
    let a = tree(&sites(), 0);
    let s = VoxelSampler::new(&a).unwrap().with_bark_relief();
    let mut work = 1_000_000;
    for min in [[-5, -2, -3], [-14, 97, 7], [3, 128, -11]] {
        let cells = s.sample_block_cm(min, &mut work).unwrap();
        for (i, c) in cells.into_iter().enumerate() {
            let p = std::array::from_fn(|j| min[j] + ((i >> (3 * j)) & 7) as i64);
            assert_eq!(c, s.sample_cm(p));
        }
    }
    assert!(s.sample_block_cm([0; 3], &mut 0).is_err());
    assert!(s.sample_block_cm([i64::MAX; 3], &mut work).is_err());
}
