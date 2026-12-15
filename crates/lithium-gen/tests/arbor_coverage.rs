//! Public acceptance checks for native-centimetre woody coverage.

use glam::Vec3;
use lithium_gen::arbor::{
    Attachment, Branch, BranchPoint, GenerationLimits, Habit, Species, TreeAsset, TreeCatalogue,
    TreeRecipe, VoxelCrop, VoxelSampler, generate,
};

fn point(position: Vec3, radius_m: f32) -> BranchPoint {
    BranchPoint { position, radius_m }
}

fn fixture(points: Vec<BranchPoint>) -> TreeAsset {
    TreeAsset {
        recipe: TreeRecipe {
            name: "coverage_fixture".into(),
            species: Species::PedunculateOak,
            habit: Habit::Young,
            seed: 19,
            height_m: 3.0,
            dbh_m: 0.2,
            crown_width_m: 1.0,
            crown_base_m: 1.0,
            leaf_length_m: 0.10,
            leaf_width_m: 0.055,
            foliage_density: 0.0,
            damage: 0.0,
        },
        branches: vec![Branch {
            id: 0,
            parent: None,
            order: 0,
            dead: false,
            points,
        }],
        buds: Vec::new(),
        foliage: Vec::new(),
    }
}

fn woody(class: u8) -> bool {
    matches!(class, 1 | 2)
}

fn complete_crop(asset: &TreeAsset) -> VoxelCrop {
    let sampler = VoxelSampler::new(asset).expect("bounded fixture is valid");
    let (lo, hi) = sampler.bounds();
    let min = lo
        .to_array()
        .map(|v| (f64::from(v) * 100.0).floor() as i64 - 2);
    let end = hi
        .to_array()
        .map(|v| (f64::from(v) * 100.0).ceil() as i64 + 2);
    let dimensions = std::array::from_fn(|i| {
        u32::try_from(end[i] - min[i]).expect("bounded fixture fits a crop dimension")
    });
    sampler
        .rasterize_crop(min, dimensions, 32_768)
        .expect("complete small fixture fits the cell budget")
}

/// Six face neighbours match the engine's structural support relation.
fn assert_one_wood_component(crop: &VoxelCrop) {
    let count = crop.cells.iter().filter(|&&cell| woody(cell)).count();
    assert!(count > 0, "the complete fixture disappeared");
    let first = crop
        .cells
        .iter()
        .position(|&cell| woody(cell))
        .expect("fixture contains wood");
    let [nx, ny, nz] = crop.dimensions.map(|n| n as usize);
    let plane = nx * ny;
    let mut visited = vec![false; crop.cells.len()];
    let mut queue = vec![first];
    visited[first] = true;
    let mut cursor = 0;
    while cursor < queue.len() {
        let i = queue[cursor];
        cursor += 1;
        let x = i % nx;
        let y = i / nx % ny;
        let z = i / plane;
        assert!(
            x > 0 && x + 1 < nx && y > 0 && y + 1 < ny && z > 0 && z + 1 < nz,
            "a supposedly complete fixture touches the crop boundary"
        );
        for next in [i - 1, i + 1, i - nx, i + nx, i - plane, i + plane] {
            if !visited[next] && woody(crop.cells[next]) {
                visited[next] = true;
                queue.push(next);
            }
        }
    }
    assert_eq!(queue.len(), count, "wood has a detached face component");
}

#[test]
fn thin_wood_is_face_connected_at_every_millimetre_phase() {
    let directions = [
        Vec3::new(0.06, 0.0, 0.0),
        Vec3::new(0.06, 0.04, -0.02),
        Vec3::new(-0.03, 0.06, 0.05),
    ];
    for z in 0..10 {
        for y in 0..10 {
            for x in 0..10 {
                let start = Vec3::new(x as f32, y as f32, z as f32) / 1_000.0 - Vec3::splat(0.03);
                for direction in directions {
                    // 0.2 mm diameter is the smallest accepted authored wood.
                    let asset =
                        fixture(vec![point(start, 0.0001), point(start + direction, 0.0001)]);
                    assert_one_wood_component(&complete_crop(&asset));
                }
            }
        }
    }
}

#[test]
fn closed_face_edge_and_corner_contacts_keep_their_incident_cells() {
    for z in [0.0, 0.005] {
        let asset = fixture(vec![
            point(Vec3::new(0.0, -0.025, z), 0.0001),
            point(Vec3::new(0.0, 0.025, z), 0.0001),
        ]);
        let sampler = VoxelSampler::new(&asset).unwrap();
        for y in -2..2 {
            for x in [-1, 0] {
                assert!(woody(sampler.sample_cm([x, y, 0])));
                if z == 0.0 {
                    assert!(woody(sampler.sample_cm([x, y, -1])));
                }
            }
            assert_eq!(sampler.sample_cm([-2, y, 0]), 0);
            assert_eq!(sampler.sample_cm([1, y, 0]), 0);
        }
        assert_one_wood_component(&complete_crop(&asset));
    }

    let asset = fixture(vec![
        point(Vec3::splat(0.005), 0.0001),
        point(Vec3::splat(0.025), 0.0001),
    ]);
    let sampler = VoxelSampler::new(&asset).unwrap();
    for corner in [1, 2] {
        for z in corner - 1..=corner {
            for y in corner - 1..=corner {
                for x in corner - 1..=corner {
                    assert!(woody(sampler.sample_cm([x, y, z])));
                }
            }
        }
    }
    assert_one_wood_component(&complete_crop(&asset));
}

#[test]
fn valid_attachment_tolerance_does_not_split_wood_at_a_grid_corner() {
    let mut asset = fixture(vec![
        point(Vec3::splat(-0.04), 0.0001),
        point(Vec3::splat(-0.000025), 0.0001),
    ]);
    asset.branches.push(Branch {
        id: 1,
        parent: Some(Attachment {
            branch_id: 0,
            segment: 0,
            t: 1.0,
        }),
        order: 1,
        dead: false,
        points: vec![
            point(Vec3::splat(0.000025), 0.0001),
            point(Vec3::new(0.04, 0.03, 0.05), 0.0001),
        ],
    });
    asset.validate().expect("86.6 micrometre gap is admitted");
    let geometry_hash = asset.stable_hash();
    assert_one_wood_component(&complete_crop(&asset));
    assert_eq!(asset.stable_hash(), geometry_hash);
    assert!(
        asset
            .branches
            .iter()
            .flat_map(|branch| &branch.points)
            .all(|point| point.radius_m == 0.0001),
        "coverage must preserve authored radii"
    );
}

fn binary_taper() -> TreeAsset {
    fixture(vec![
        point(Vec3::new(-0.0625, -0.03125, -0.015625), 0.0078125),
        point(Vec3::new(0.125, 0.0625, 0.09375), 0.001953125),
    ])
}

#[test]
fn reversing_and_splitting_a_linear_taper_preserve_occupied_cells() {
    let original = binary_taper();
    let mut reversed = original.clone();
    reversed.branches[0].points.reverse();
    let mut split = original.clone();
    let [a, b] = [
        original.branches[0].points[0],
        original.branches[0].points[1],
    ];
    split.branches[0].points.insert(
        1,
        point(
            (a.position + b.position) * 0.5,
            (a.radius_m + b.radius_m) * 0.5,
        ),
    );
    let samplers = [&original, &reversed, &split]
        .map(|asset| VoxelSampler::new(asset).expect("equivalent taper is valid"));
    for z in -5..13 {
        for y in -6..10 {
            for x in -10..16 {
                let occupied = samplers.each_ref().map(|s| woody(s.sample_cm([x, y, z])));
                assert_eq!(occupied[0], occupied[1], "reversed at {x},{y},{z}");
                assert_eq!(occupied[0], occupied[2], "split at {x},{y},{z}");
            }
        }
    }
    for asset in [&original, &reversed, &split] {
        assert_one_wood_component(&complete_crop(asset));
    }
}

#[test]
fn integer_translations_and_axis_permutations_preserve_occupied_cells() {
    let original = binary_taper();
    let shift = Vec3::new(-1.25, 2.5, -3.75);
    let mut translated = original.clone();
    let mut permuted = original.clone();
    for point in &mut translated.branches[0].points {
        point.position += shift;
    }
    for point in &mut permuted.branches[0].points {
        let [x, y, z] = point.position.to_array();
        point.position = Vec3::new(z, x, y);
    }
    let a = VoxelSampler::new(&original).unwrap();
    let b = VoxelSampler::new(&translated).unwrap();
    let c = VoxelSampler::new(&permuted).unwrap();
    for z in -5..13 {
        for y in -6..10 {
            for x in -10..16 {
                let expected = woody(a.sample_cm([x, y, z]));
                assert_eq!(expected, woody(b.sample_cm([x - 125, y + 250, z - 375])));
                assert_eq!(expected, woody(c.sample_cm([z, x, y])));
            }
        }
    }
}

#[test]
fn submillimetre_wood_survives_near_the_local_geometry_limits() {
    let original = fixture(vec![
        point(Vec3::new(-0.0625, -0.03125, -0.015625), 0.0001),
        point(Vec3::new(0.125, 0.0625, 0.09375), 0.0001),
    ]);
    let near = VoxelSampler::new(&original).unwrap();
    for metres in [-999, 999] {
        let mut distant = original.clone();
        for point in &mut distant.branches[0].points {
            point.position += Vec3::splat(metres as f32);
        }
        let far = VoxelSampler::new(&distant).unwrap();
        for z in -4..12 {
            for y in -5..9 {
                for x in -9..15 {
                    let shifted = [x, y, z].map(|q| q + i64::from(metres) * 100);
                    assert_eq!(
                        woody(near.sample_cm([x, y, z])),
                        woody(far.sample_cm(shifted))
                    );
                }
            }
        }
        assert_one_wood_component(&complete_crop(&distant));
    }
}

#[test]
fn partitioned_queries_match_whole_crops_with_two_and_four_workers() {
    let asset = binary_taper();
    let sampler = VoxelSampler::new(&asset).unwrap();
    let whole = sampler
        .rasterize_crop([-12, -12, -12], [32, 32, 32], 32_768)
        .unwrap();
    for workers in [2, 4] {
        let width = 32 / workers;
        let chunks = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|part| {
                    let sampler = &sampler;
                    scope.spawn(move || {
                        sampler
                            .rasterize_crop(
                                [-12 + i64::from(part * width), -12, -12],
                                [width, 32, 32],
                                32_768,
                            )
                            .unwrap()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().expect("crop worker completes"))
                .collect::<Vec<_>>()
        });
        for z in 0..32 {
            for y in 0..32 {
                for x in 0..32 {
                    assert_eq!(
                        whole.get([x, y, z]),
                        chunks[(x / width) as usize].get([x % width, y, z]),
                        "worker count {workers}, cell {x},{y},{z}"
                    );
                }
            }
        }
    }
}

fn assert_foliage_reaches_own_wood(crop: &VoxelCrop, name: &str, leaf: usize) {
    let [nx, ny, nz] = crop.dimensions.map(|n| n as usize);
    let plane = nx * ny;
    let mut visited = vec![false; crop.cells.len()];
    let mut queue = Vec::new();
    for (index, &cell) in crop.cells.iter().enumerate() {
        if woody(cell) {
            queue.push(index);
            visited[index] = true;
        }
    }
    assert!(
        !queue.is_empty(),
        "{name} leaf {leaf} has no sampled support"
    );
    let mut cursor = 0;
    while cursor < queue.len() {
        let i = queue[cursor];
        cursor += 1;
        let x = (i % nx) as i64;
        let y = (i / nx % ny) as i64;
        let z = (i / plane) as i64;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let [a, b, c] = [x + dx, y + dy, z + dz];
                    if a < 0 || b < 0 || c < 0 || a >= nx as i64 || b >= ny as i64 || c >= nz as i64
                    {
                        continue;
                    }
                    let next = a as usize + nx * b as usize + plane * c as usize;
                    if !visited[next] && matches!(crop.cells[next], 3 | 4) {
                        visited[next] = true;
                        queue.push(next);
                    }
                }
            }
        }
    }
    let mut foliage = 0;
    for (i, &cell) in crop.cells.iter().enumerate() {
        if !matches!(cell, 3 | 4) {
            continue;
        }
        foliage += 1;
        let [x, y, z] = [i % nx, i / nx % ny, i / plane];
        assert!(
            x > 0 && x + 1 < nx && y > 0 && y + 1 < ny && z > 0 && z + 1 < nz,
            "{name} leaf {leaf} foliage reaches the crop boundary"
        );
        assert!(
            visited[i],
            "{name} leaf {leaf} has unsupported cell {x},{y},{z}"
        );
    }
    assert!(foliage > 0, "{name} leaf {leaf} disappeared");
}

#[test]
fn redwood_feather_fragments_reach_their_own_supporting_segment() {
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))
    .expect("fixture catalogue validates");
    // These samples expose oblique rib gaps and detached distal feather cells.
    let cases: [(usize, &[usize]); 3] = [
        (3, &[1_537, 2_489, 8_494, 16_256]),
        (4, &[3_858, 9_003, 12_004, 15_434, 42_445, 48_019]),
        (5, &[23_553, 24_674, 104_868, 109_915]),
    ];
    for (specimen, indices) in cases {
        let recipe = &catalogue.specimens[specimen];
        let asset = generate(recipe, GenerationLimits::default()).unwrap();
        for &index in indices {
            let leaf = asset.foliage[index];
            let parent = &asset.branches[leaf.attachment.branch_id as usize];
            let segment = leaf.attachment.segment as usize;
            let mut isolated = fixture(parent.points[segment..segment + 2].to_vec());
            isolated.recipe = recipe.clone();
            isolated.branches[0].dead = parent.dead;
            isolated.foliage.push(lithium_gen::arbor::Foliage {
                attachment: Attachment {
                    branch_id: 0,
                    segment: 0,
                    t: leaf.attachment.t,
                },
                ..leaf
            });
            let sampler = VoxelSampler::new(&isolated).unwrap();
            // A two-cell margin encloses the full oriented foliage envelope.
            let axis = leaf.axis.normalize();
            let side = (leaf.side - axis * axis.dot(leaf.side)).normalize();
            let half = axis.abs() * (0.5 * leaf.length_m).max(0.005)
                + side.abs() * (0.5 * leaf.width_m).max(0.005)
                + axis.cross(side).abs() * 0.005
                + Vec3::splat(0.02);
            let min = (leaf.centre - half)
                .to_array()
                .map(|v| (f64::from(v) * 100.0).floor() as i64);
            let end = (leaf.centre + half)
                .to_array()
                .map(|v| (f64::from(v) * 100.0).ceil() as i64);
            let dimensions = std::array::from_fn(|i| u32::try_from(end[i] - min[i]).unwrap());
            let crop = sampler.rasterize_crop(min, dimensions, 32_768).unwrap();
            assert_foliage_reaches_own_wood(&crop, &recipe.name, index);
        }
    }
}
