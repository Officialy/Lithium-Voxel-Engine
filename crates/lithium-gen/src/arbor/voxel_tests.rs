use super::*;
use crate::arbor::{Attachment, Branch, BranchPoint, Habit, Species, TreeRecipe};

fn cylinder() -> TreeAsset {
    TreeAsset {
        recipe: TreeRecipe {
            name: "voxel_fixture".into(),
            species: Species::PedunculateOak,
            habit: Habit::Young,
            seed: 17,
            height_m: 3.0,
            dbh_m: 0.2,
            crown_width_m: 1.0,
            crown_base_m: 1.0,
            leaf_length_m: 0.12,
            leaf_width_m: 0.08,
            foliage_density: 1.0,
            damage: 0.0,
        },
        branches: vec![Branch {
            id: 0,
            parent: None,
            order: 0,
            dead: false,
            points: vec![
                BranchPoint {
                    position: Vec3::ZERO,
                    radius_m: 0.1,
                },
                BranchPoint {
                    position: Vec3::Y * 3.0,
                    radius_m: 0.1,
                },
            ],
        }],
        buds: Vec::new(),
        foliage: Vec::new(),
    }
}

fn add_leaf(asset: &mut TreeAsset, kind: FoliageKind, height: f32, id: u64) {
    let length = 0.20;
    asset.foliage.push(Foliage {
        id,
        attachment: Attachment {
            branch_id: 0,
            segment: 0,
            t: height / 3.0,
        },
        kind,
        centre: Vec3::new(length * 0.5, height, 0.0),
        axis: Vec3::X,
        side: Vec3::Z,
        length_m: length,
        width_m: 0.10,
        leaf_length_m: if kind == FoliageKind::OakLeaf {
            length
        } else {
            0.04
        },
        leaf_width_m: if kind == FoliageKind::OakLeaf {
            0.10
        } else {
            0.002
        },
        shade: 0,
    });
}

#[test]
fn cylinder_cells_match_independent_radial_reference() {
    let asset = cylinder();
    let sampler = VoxelSampler::new(&asset).unwrap();
    for z in -13..13 {
        for x in -13..13 {
            // Away from the rounded caps, the section is an exact circle.
            let xf = (x as f64 + 0.5) / 100.0;
            let zf = (z as f64 + 0.5) / 100.0;
            let d2 = xf * xf + zf * zf;
            let expected = if d2 > 0.1 * 0.1 {
                0
            } else if d2 <= 0.088 * 0.088 {
                1
            } else {
                2
            };
            assert_eq!(sampler.sample_cm([x, 150, z]), expected, "{x}, {z}");
        }
    }
    assert_eq!(sampler.sample_cm([i64::MAX, 0, 0]), 0);
    assert_eq!(sampler.sample_cm([i64::MIN, 0, 0]), 0);
}

#[test]
fn taper_and_rounded_caps_match_independent_sections() {
    let mut asset = cylinder();
    asset.branches[0].points[1].radius_m = 0.025;
    let sampler = VoxelSampler::new(&asset).unwrap();
    let base_radius = f64::from(asset.branches[0].points[0].radius_m);
    let tip_radius = f64::from(asset.branches[0].points[1].radius_m);
    for y in [-11, -8, -1, 0, 42, 149, 250, 299, 300, 301, 303] {
        let yf = (y as f64 + 0.5) / 100.0;
        let height = yf.clamp(0.0, 3.0);
        let radius = base_radius + height / 3.0 * (tip_radius - base_radius);
        let core = (radius - (radius * 0.12).clamp(0.005, 0.08)).max(0.0);
        for z in -12..12 {
            for x in -12..12 {
                let xf = (x as f64 + 0.5) / 100.0;
                let zf = (z as f64 + 0.5) / 100.0;
                // Interior planes are circles with linearly varying radii;
                // planes beyond either endpoint are sections of its sphere.
                let vertical = yf - height;
                let d2 = xf * xf + zf * zf + vertical * vertical;
                let expected = if d2 > radius * radius {
                    0
                } else if d2 <= core * core {
                    1
                } else {
                    2
                };
                assert_eq!(sampler.sample_cm([x, y, z]), expected, "{x}, {y}, {z}");
            }
        }
    }
}

#[test]
fn cropped_regions_have_identical_negative_and_positive_seams() {
    let asset = cylinder();
    let sampler = VoxelSampler::new(&asset).unwrap();
    let whole = sampler
        .rasterize_crop([-12, 100, -12], [24, 3, 24], 2_000)
        .unwrap();
    let left = sampler
        .rasterize_crop([-12, 100, -12], [12, 3, 24], 1_000)
        .unwrap();
    let right = sampler
        .rasterize_crop([0, 100, -12], [12, 3, 24], 1_000)
        .unwrap();
    for z in 0..24 {
        for y in 0..3 {
            for x in 0..24 {
                let partition = if x < 12 {
                    left.get([x, y, z])
                } else {
                    right.get([x - 12, y, z])
                };
                assert_eq!(whole.get([x, y, z]), partition);
            }
        }
    }
    assert_eq!(
        whole.non_air_count(),
        left.non_air_count() + right.non_air_count()
    );
    assert_eq!(whole.get([24, 0, 0]), None);
    assert_eq!(whole.get([0, 3, 0]), None);
    assert_eq!(whole.get([0, 0, 24]), None);
    assert_eq!(
        whole,
        sampler
            .rasterize_crop([-12, 100, -12], [24, 3, 24], 2_000)
            .unwrap()
    );
    assert_ne!(left.stable_hash(), right.stable_hash());
}

#[test]
fn refusal_happens_before_crop_or_index_allocation() {
    let asset = cylinder();
    let sampler = VoxelSampler::new(&asset).unwrap();
    assert!(matches!(
        VoxelSampler::new_with_limit(&asset, 0),
        Err(TreeError::Budget(_))
    ));
    assert!(matches!(
        sampler.rasterize_crop([0; 3], [100; 3], 999_999),
        Err(TreeError::Budget(_))
    ));
    assert!(matches!(
        sampler.rasterize_crop([i64::MAX; 3], [1; 3], 1),
        Err(TreeError::Budget(_))
    ));
    assert!(matches!(
        sampler.rasterize_crop([0; 3], [u32::MAX; 3], usize::MAX),
        Err(TreeError::Budget(_))
    ));
    assert!(matches!(
        sampler.rasterize_crop([0; 3], [0, 1, 1], 1),
        Err(TreeError::InvalidRecipe(_))
    ));
}

#[test]
fn wood_wins_over_bark_at_junctions_and_over_foliage() {
    let mut asset = cylinder();
    add_leaf(&mut asset, FoliageKind::OakLeaf, 1.005, 1);
    asset.branches.push(Branch {
        id: 1,
        parent: Some(Attachment {
            branch_id: 0,
            segment: 0,
            t: 1.005 / 3.0,
        }),
        order: 1,
        dead: false,
        points: vec![
            BranchPoint {
                position: Vec3::Y * 1.005,
                radius_m: 0.06,
            },
            BranchPoint {
                position: Vec3::new(0.4, 1.005, 0.0),
                radius_m: 0.06,
            },
        ],
    });
    let sampler = VoxelSampler::new(&asset).unwrap();
    // At x = 9.5 cm the trunk is bark, but the lateral is inner wood.
    assert_eq!(sampler.sample_cm([9, 100, 0]), 1);
    assert_eq!(sampler.sample_cm([0, 100, 0]), 1);
}

#[test]
fn foliage_masks_have_holes_and_remain_thin() {
    let mut asset = cylinder();
    add_leaf(&mut asset, FoliageKind::OakLeaf, 1.005, 1);
    add_leaf(&mut asset, FoliageKind::RedwoodSpray, 2.005, 2);
    let sampler = VoxelSampler::new(&asset).unwrap();
    let oak = sampler
        .rasterize_crop([11, 100, -5], [10, 1, 10], 100)
        .unwrap();
    let spray = sampler
        .rasterize_crop([11, 200, -5], [10, 1, 10], 100)
        .unwrap();
    assert!(oak.cells.contains(&3));
    assert!(oak.cells.contains(&0));
    assert!(spray.cells.contains(&4));
    assert!(spray.cells.contains(&0));
    assert_eq!(sampler.sample_cm([15, 102, 0]), 0);
    assert_eq!(sampler.sample_cm([15, 202, 0]), 0);
}

#[test]
fn narrow_diagonal_twig_can_disappear_while_its_attached_leaf_remains() {
    fn fixture(height: f32) -> TreeAsset {
        let mut asset = cylinder();
        let tip = Vec3::new(0.3, height, 0.3);
        asset.branches.push(Branch {
            id: 1,
            parent: Some(Attachment {
                branch_id: 0,
                segment: 0,
                t: height / 3.0,
            }),
            order: 1,
            dead: false,
            points: vec![
                BranchPoint {
                    position: Vec3::Y * height,
                    radius_m: 0.002,
                },
                BranchPoint {
                    position: tip,
                    radius_m: 0.002,
                },
            ],
        });
        asset.foliage.push(Foliage {
            id: 1,
            attachment: Attachment {
                branch_id: 1,
                segment: 0,
                t: 1.0,
            },
            kind: FoliageKind::OakLeaf,
            centre: tip + Vec3::X * 0.06,
            axis: Vec3::X,
            side: Vec3::Z,
            length_m: 0.12,
            width_m: 0.08,
            leaf_length_m: 0.12,
            leaf_width_m: 0.08,
            shade: 0,
        });
        asset
    }

    // This plane lies 5 mm from both neighbouring centre-sample planes.
    // The graph is attached correctly, but its 2 mm radius reaches neither.
    let asset = fixture(1.0);
    let sampler = VoxelSampler::new(&asset).unwrap();
    let absent = sampler
        .rasterize_crop([12, 99, 12], [18, 2, 18], 648)
        .unwrap();
    assert_eq!(absent.non_air_count(), 0);
    assert_eq!(sampler.sample_cm([35, 99, 30]), 3);

    // A 5 mm translation places the same twig on a sample plane. Eighteen
    // diagonal cells now survive, but none share a face with another.
    let aligned_asset = fixture(1.005);
    let aligned_sampler = VoxelSampler::new(&aligned_asset).unwrap();
    let aligned = aligned_sampler
        .rasterize_crop([12, 100, 12], [18, 1, 18], 324)
        .unwrap();
    assert_eq!(aligned.non_air_count(), 18);
    for z in 0..18 {
        for x in 0..18 {
            assert_eq!(aligned.get([x, 0, z]), Some(if x == z { 2 } else { 0 }));
        }
    }
}

#[test]
fn spatial_index_matches_unpruned_primitive_union() {
    let mut asset = cylinder();
    for i in 0..40 {
        add_leaf(
            &mut asset,
            if i % 2 == 0 {
                FoliageKind::OakLeaf
            } else {
                FoliageKind::RedwoodSpray
            },
            0.05 + i as f32 * 0.07,
            i,
        );
    }
    let sampler = VoxelSampler::new(&asset).unwrap();
    assert_eq!(sampler.primitive_count(), 41);
    assert!(sampler.nodes.len() > 1);
    let mut random = 71u64;
    for _ in 0..10_000 {
        let mut coordinate = [0; 3];
        for (axis, value) in coordinate.iter_mut().enumerate() {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let range = if axis == 1 { 320 } else { 50 };
            *value = ((random >> 32) % range) as i64 - 10;
        }
        let point = Vec3::from_array(coordinate.map(|v| ((v as f64 + 0.5) / 100.0) as f32));
        let reference = sampler.primitives.iter().fold(0, |value, primitive| {
            combine(value, sampler.primitive_class(primitive, point))
        });
        assert_eq!(sampler.sample_cm(coordinate), reference, "{coordinate:?}");
    }
}

#[test]
fn malformed_asset_is_rejected_before_queries() {
    let mut asset = cylinder();
    asset.branches[0].points[1].position = Vec3::splat(f32::NAN);
    assert!(matches!(
        VoxelSampler::new(&asset),
        Err(TreeError::InvalidGraph(_))
    ));
}
