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
fn cylinder_cells_match_independent_closed_box_reference() {
    let asset = cylinder();
    let sampler = VoxelSampler::new(&asset).unwrap();
    for z in -13..13 {
        for x in -13..13 {
            // A cell touches the cylinder when its closest x/z point lies
            // inside the circle. Appearance still uses its centre sample.
            let xf = (x as f64 + 0.5) / 100.0;
            let zf = (z as f64 + 0.5) / 100.0;
            let d2 = xf * xf + zf * zf;
            let dx = (x as f64 / 100.0).max(-(x as f64 + 1.0) / 100.0).max(0.0);
            let dz = (z as f64 / 100.0).max(-(z as f64 + 1.0) / 100.0).max(0.0);
            let r = f64::from(asset.branches[0].points[0].radius_m);
            let expected = if dx * dx + dz * dz > r * r {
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
fn tapered_sweep_preserves_centre_classification_and_covers_its_caps() {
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
                // The appearance rule uses the closest centreline parameter;
                // points beyond either endpoint use its spherical cap.
                let vertical = yf - height;
                let d2 = xf * xf + zf * zf + vertical * vertical;
                let actual = sampler.sample_cm([x, y, z]);
                if d2 <= core * core {
                    assert_eq!(actual, 1, "{x}, {y}, {z}");
                } else if d2 <= radius * radius {
                    assert_eq!(actual, 2, "{x}, {y}, {z}");
                } else {
                    assert_ne!(actual, 1, "{x}, {y}, {z}");
                }
            }
        }
    }
    assert_eq!(sampler.sample_cm([0, -11, 0]), 2);
    assert_eq!(sampler.sample_cm([0, -12, 0]), 0);
    assert_eq!(sampler.sample_cm([0, 302, 0]), 2);
    assert_eq!(sampler.sample_cm([0, 303, 0]), 0);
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
fn narrow_diagonal_twig_keeps_face_contacts_between_sample_planes() {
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

    fn face_connected(crop: &VoxelCrop) {
        let start = crop.cells.iter().position(|&v| v == 1 || v == 2).unwrap();
        let mut seen = vec![false; crop.cells.len()];
        let mut queue = vec![start];
        seen[start] = true;
        let [nx, ny, nz] = crop.dimensions.map(|v| v as usize);
        while let Some(i) = queue.pop() {
            let [x, y, z] = [i % nx, (i / nx) % ny, i / (nx * ny)];
            for (axis, coordinate) in [x, y, z].into_iter().enumerate() {
                let extent = [nx, ny, nz][axis];
                let stride = [1, nx, nx * ny][axis];
                for next in [
                    coordinate.checked_sub(1).map(|_| i - stride),
                    (coordinate + 1 < extent).then_some(i + stride),
                ]
                .into_iter()
                .flatten()
                {
                    if !seen[next] && matches!(crop.cells[next], 1 | 2) {
                        seen[next] = true;
                        queue.push(next);
                    }
                }
            }
        }
        assert_eq!(
            seen.into_iter().filter(|&v| v).count(),
            crop.cells.iter().filter(|&&v| v == 1 || v == 2).count()
        );
    }

    // The axis lies 5 mm from both neighbouring cell-centre planes. Physical
    // cell overlap preserves its thin cross-section on either side of y=1 m.
    let asset = fixture(1.0);
    let sampler = VoxelSampler::new(&asset).unwrap();
    let covered = sampler
        .rasterize_crop([12, 99, 12], [18, 2, 18], 648)
        .unwrap();
    assert!(covered.non_air_count() > 18);
    face_connected(&covered);
    assert_eq!(sampler.sample_cm([35, 99, 30]), 3);

    // Moving onto a sample plane does not remove the face-connected cover.
    let aligned_asset = fixture(1.005);
    let aligned_sampler = VoxelSampler::new(&aligned_asset).unwrap();
    let aligned = aligned_sampler
        .rasterize_crop([12, 100, 12], [18, 1, 18], 324)
        .unwrap();
    assert!(aligned.non_air_count() > 18);
    face_connected(&aligned);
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
        let cell = Cell::new(coordinate);
        let reference = sampler.primitives.iter().fold(0, |value, primitive| {
            combine(value, sampler.primitive_class(primitive, cell))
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

#[test]
fn foliage_broad_phase_retains_endpoint_touches_after_cancellation() {
    let axis = Vec3::new(0.8, 0.6, 0.0);
    let side = Vec3::new(0.6, -0.8, 0.0);
    let centre = Vec3::new(-0.989_999_83, 0.0, 0.0);
    let base = centre - axis;
    let mut asset = cylinder();
    asset.branches[0].points = vec![
        BranchPoint {
            position: base - Vec3::Y * 0.01,
            radius_m: 0.0001,
        },
        BranchPoint {
            position: base,
            radius_m: 0.0001,
        },
    ];
    asset.foliage.push(Foliage {
        id: 1,
        attachment: Attachment {
            branch_id: 0,
            segment: 0,
            t: 1.0,
        },
        kind: FoliageKind::RedwoodSpray,
        centre,
        axis,
        side,
        length_m: 2.0,
        width_m: 0.666_666_03,
        leaf_length_m: 2.0,
        leaf_width_m: 1.255_555_6,
        shade: 0,
    });
    let sampler = VoxelSampler::new(&asset).unwrap();
    let primitive = sampler
        .primitives
        .iter()
        .find(|p| matches!(p.shape, Shape::Foliage { .. }))
        .unwrap();
    let Shape::Foliage {
        axis, side, normal, ..
    } = primitive.shape
    else {
        unreachable!();
    };
    let leaf = &asset.foliage[0];
    let half = axis.abs() * (leaf.length_m * 0.5)
        + side.abs() * (leaf.width_m * 0.5)
        + normal.abs() * HALF_CELL_M;
    let narrow = Bounds {
        lo: (centre - half).to_array().map(f32::next_down).into(),
        hi: (centre + half).to_array().map(f32::next_up).into(),
    };
    let cell = Cell::new([1, 33, 0]);
    // A pre-summed f32 bound is below the +1 cm plane; the same feather's
    // sequential endpoint additions put its tip above that plane.
    assert!(!narrow.touches(cell));
    assert_eq!(sampler.primitive_class(primitive, cell), 4);
    assert_eq!(sampler.sample_cm([1, 33, 0]), 4);
}

#[test]
fn baked_world_matches_cells_across_signed_seams_and_honours_limits() {
    use lithium_core::centimetres::WorldVoxel;
    use lithium_core::cm_store::RegistryKey;
    use lithium_core::cm_tree::{
        ExportError, ExportLimits, Query, REGION_GENERATION_WORK, TreeLimits,
    };

    let mut asset = cylinder();
    add_leaf(&mut asset, FoliageKind::OakLeaf, 1.99, 1);
    add_leaf(&mut asset, FoliageKind::RedwoodSpray, 2.03, 2);
    let sampler = VoxelSampler::new(&asset).unwrap();
    let limits = BakeLimits {
        storage: TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 4096,
            branches: 4096,
            regions: 4,
            edits: 0,
        },
        region_work: 4 * REGION_GENERATION_WORK,
        sample_work: 50_000_000,
    };
    let key = RegistryKey([72; 32]);
    let base = WorldVoxel::new([-515, -200, 99]).unwrap();
    let map = [11, 23, 37, 65];
    let baked = sampler.bake_cm(base, key, map, limits).unwrap();
    assert_eq!(baked.window().regions(), [2, 2, 1]);
    assert_eq!(baked.snapshot().registry(), key);
    let mut counts = [0u64; 5];
    for z in -12..12 {
        for y in -12..312 {
            for x in -12..24 {
                let p = [x, y, z];
                let index = usize::from(sampler.sample_cm(p));
                counts[index] += 1;
                let want = if index == 0 { 0 } else { map[index - 1] };
                assert_eq!(
                    baked.snapshot().voxel(base.checked_offset(p).unwrap()),
                    Query::Ready(want)
                );
            }
        }
    }
    assert!(counts.iter().all(|&n| n > 0));
    assert_eq!(baked.occupied, counts[1..].iter().sum::<u64>());
    assert!(matches!(
        baked
            .snapshot()
            .voxel(WorldVoxel::new([512, 0, 0]).unwrap()),
        Query::Pending(_)
    ));
    let cap = ExportLimits {
        roots: 4,
        branches: 4096,
        leaves: 4096,
        child_refs: 4096,
        leaf_bytes: 1 << 20,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    let cancel = AtomicBool::new(false);
    let mut cache = RegionCache::new(&sampler, base, key, map, limits, 2).unwrap();
    let keys = [[-2, -1, 0], [-1, -1, 0], [-2, 0, 0], [-1, 0, 0]]
        .map(|k| lithium_core::centimetres::RegionKey::new(k).unwrap());
    for pair in keys.chunks(2) {
        assert_eq!(cache.prefetch(pair, &cancel).unwrap(), 2);
        assert_eq!(cache.prefetch(pair, &cancel).unwrap(), 0);
        for &k in pair {
            let (entry, hit) = cache.get(k, &cancel).unwrap();
            assert!(hit);
            let part = entry.export(cap).unwrap();
            let full = baked.snapshot().export_shared(entry.window(), cap).unwrap();
            assert_eq!(part.roots(), full.roots());
            assert_eq!(part.branches(), full.branches());
            assert_eq!(part.children(), full.children());
            assert_eq!(part.leaves(), full.leaves());
        }
    }
    cancel.store(true, Ordering::Relaxed);
    assert!(matches!(
        cache.prefetch(&keys[..2], &cancel),
        Err(BakeError::Cancelled)
    ));
    assert!(matches!(
        cache.get(keys[0], &cancel),
        Err(BakeError::Cancelled)
    ));
    cancel.store(false, Ordering::Relaxed);
    assert!(cache.get(keys[2], &cancel).unwrap().1);
    assert!(!cache.get(keys[0], &cancel).unwrap().1);
    assert!(!cache.get(keys[3], &cancel).unwrap().1);
    let export = baked.export(cap).unwrap();
    assert_eq!(export, baked.export(cap).unwrap());
    assert_eq!(
        baked.export(ExportLimits {
            leaf_bytes: 0,
            ..cap
        }),
        Err(ExportError::LeafByteBudget)
    );
    for too_small in [
        BakeLimits {
            region_work: limits.region_work - 1,
            ..limits
        },
        BakeLimits {
            sample_work: baked.sample_work - 1,
            ..limits
        },
    ] {
        assert!(matches!(
            sampler.bake_cm(base, key, map, too_small),
            Err(BakeError::Budget(_))
        ));
    }
    assert!(matches!(
        sampler.bake_cm(base, key, [0; 4], limits),
        Err(BakeError::Material)
    ));
    let tiny = BakeLimits {
        storage: TreeLimits {
            leaf_entries: 0,
            ..limits.storage
        },
        ..limits
    };
    assert!(matches!(
        sampler.bake_cm(base, key, map, tiny),
        Err(BakeError::Storage(_))
    ));
}

#[test]
fn sculpted_stems_keep_the_back_wall_and_have_species_specific_relief() {
    let mut trunk = cylinder();
    trunk.recipe.dbh_m = 0.8;
    trunk.recipe.seed = 0;
    for point in &mut trunk.branches[0].points {
        point.radius_m = 0.4;
    }
    let sample = |tree: &TreeAsset| {
        let solid = VoxelSampler::new(tree).unwrap();
        let relief = VoxelSampler::new(tree).unwrap().with_bark_relief();
        let mut removed = vec![];
        for y in 48..80 {
            for x in -25..25 {
                for z in 20..42 {
                    let p = [x, y, z];
                    if solid.sample_cm(p) == 2 && relief.sample_cm(p) == 0 {
                        removed.push(p)
                    }
                }
            }
        }
        removed
    };
    let oak = sample(&trunk);
    trunk.recipe.species = Species::CoastRedwood;
    trunk.recipe.leaf_length_m = 0.02;
    trunk.recipe.leaf_width_m = 0.002;
    let redwood = sample(&trunk);
    assert!(!oak.is_empty() && !redwood.is_empty());
    assert_ne!(oak, redwood);
    trunk.recipe.damage = 0.8;
    let scar = VoxelSampler::new(&trunk).unwrap().with_bark_relief();
    assert_eq!(scar.sample_cm([0, 55, 25]), 0);
    assert_eq!(scar.sample_cm([0, 55, -25]), 1);
    assert_eq!(scar.sample_cm([0, 155, 25]), 1);
}
