//! Acceptance checks for physical, reproducible standalone botanical assets.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use glam::Vec3;
use lithium_gen::arbor::{
    ARBOR_VERSION, FoliageKind, GenerationLimits, Species, TreeAsset, TreeCatalogue, TreeError,
    generate,
};

const SPECIMENS: &str = include_str!("../../lithium-content/pack/arbor-specimens.toml");

fn catalogue() -> TreeCatalogue {
    TreeCatalogue::from_toml(SPECIMENS).expect("the botanical fixture catalogue is valid")
}

fn assets() -> &'static [TreeAsset] {
    static ASSETS: OnceLock<Vec<TreeAsset>> = OnceLock::new();
    ASSETS.get_or_init(|| {
        catalogue()
            .specimens
            .iter()
            .map(|recipe| {
                generate(recipe, GenerationLimits::default())
                    .unwrap_or_else(|error| panic!("{}: {error}", recipe.name))
            })
            .collect()
    })
}

#[test]
fn six_content_recipes_cover_both_species_in_physical_units() {
    let catalogue = catalogue();
    assert_eq!(catalogue.version, ARBOR_VERSION);
    assert_eq!(catalogue.specimens.len(), 6);
    assert_eq!(
        catalogue
            .specimens
            .iter()
            .filter(|recipe| recipe.species == Species::PedunculateOak)
            .count(),
        3
    );
    assert_eq!(
        catalogue
            .specimens
            .iter()
            .filter(|recipe| recipe.species == Species::CoastRedwood)
            .count(),
        3
    );
    for recipe in catalogue.specimens {
        recipe.validate().expect("every fixture validates");
        match recipe.species {
            Species::PedunculateOak => {
                assert!((0.05..=0.15).contains(&recipe.leaf_length_m));
                assert!((0.02..=0.10).contains(&recipe.leaf_width_m));
            }
            Species::CoastRedwood => {
                assert!((0.01..=0.03).contains(&recipe.leaf_length_m));
                assert!(recipe.leaf_width_m < 0.01);
            }
        }
    }
}

#[test]
fn every_specimen_has_a_connected_graph_with_bounded_geometry() {
    let limits = GenerationLimits::default();
    for asset in assets() {
        asset.validate().expect("generated graph validates");
        assert!(
            asset.branches.len() > 8,
            "{} has no crown",
            asset.recipe.name
        );
        assert!(!asset.buds.is_empty(), "{} has no buds", asset.recipe.name);
        assert!(
            !asset.foliage.is_empty(),
            "{} has no foliage",
            asset.recipe.name
        );
        assert!(asset.branches.len() <= limits.max_branches);
        assert!(
            asset
                .branches
                .iter()
                .map(|branch| branch.points.len())
                .sum::<usize>()
                <= limits.max_points
        );
        assert!(asset.buds.len() <= limits.max_buds);
        assert!(asset.foliage.len() <= limits.max_foliage);
        assert!(asset.branches[0].parent.is_none());
        assert_eq!(asset.branches[0].points[0].position, Vec3::ZERO);

        for branch in &asset.branches[1..] {
            let parent = branch.parent.expect("every non-root branch has a parent");
            assert!(parent.branch_id < branch.id);
            assert!(asset.branches[parent.branch_id as usize].order < branch.order);
            assert_eq!(
                branch.points[0].position,
                asset
                    .attachment_position(parent)
                    .expect("parent attachment exists"),
                "{} branch {} must start exactly on its parent",
                asset.recipe.name,
                branch.id
            );
        }

        let (lo, hi) = asset.bounds();
        assert!(lo.is_finite() && hi.is_finite());
        assert!(lo.cmplt(hi).all());
        for branch in &asset.branches {
            for point in &branch.points {
                assert!(point.position.cmpge(lo).all());
                assert!(point.position.cmple(hi).all());
            }
        }
    }
}

fn stem_diameter_at(asset: &TreeAsset, height_m: f32) -> f32 {
    let segment = asset.branches[0]
        .points
        .windows(2)
        .find(|points| points[0].position.y <= height_m && height_m <= points[1].position.y)
        .expect("root trunk crosses breast height");
    let fraction =
        (height_m - segment[0].position.y) / (segment[1].position.y - segment[0].position.y);
    2.0 * (segment[0].radius_m + fraction * (segment[1].radius_m - segment[0].radius_m))
}

#[test]
fn whole_tree_dimensions_follow_the_physical_recipe() {
    for asset in assets() {
        let recipe = &asset.recipe;
        let height = asset
            .branches
            .iter()
            .flat_map(|branch| &branch.points)
            .map(|point| point.position.y)
            .fold(0.0_f32, f32::max);
        let height_ratio = height / recipe.height_m;
        assert!(
            (0.90..=1.10).contains(&height_ratio),
            "{} structural height {height} m versus target {} m",
            recipe.name,
            recipe.height_m
        );
        let measured_dbh = stem_diameter_at(asset, 1.3);
        assert!(
            (measured_dbh - recipe.dbh_m).abs() <= (recipe.dbh_m * 0.05).max(0.01),
            "{} DBH {measured_dbh} m versus target {} m",
            recipe.name,
            recipe.dbh_m
        );
        let (lo, hi) = asset.bounds();
        let crown_width = (hi.x - lo.x).max(hi.z - lo.z);
        let crown_ratio = crown_width / recipe.crown_width_m;
        assert!(
            (0.60..=1.35).contains(&crown_ratio),
            "{} crown {crown_width} m versus target {} m",
            recipe.name,
            recipe.crown_width_m
        );
    }
}

#[test]
fn leaves_and_sprays_keep_physical_dimensions_and_attachments() {
    for asset in assets() {
        for foliage in &asset.foliage {
            let attached = asset
                .attachment_position(foliage.attachment)
                .expect("foliage references a valid branch");
            let base = foliage.centre - foliage.axis * (foliage.length_m * 0.5);
            assert!(
                base.distance(attached) <= 0.0001,
                "{} foliage {} is detached",
                asset.recipe.name,
                foliage.id
            );
            let leaf_length_ratio = foliage.leaf_length_m / asset.recipe.leaf_length_m;
            let leaf_width_ratio = foliage.leaf_width_m / asset.recipe.leaf_width_m;
            assert!((0.75..=1.25).contains(&leaf_length_ratio));
            assert!((0.75..=1.25).contains(&leaf_width_ratio));
            match asset.recipe.species {
                Species::PedunculateOak => {
                    assert_eq!(foliage.kind, FoliageKind::OakLeaf);
                    assert!(foliage.length_m < 0.20, "oak leaf is a coarse canopy plate");
                    assert!((foliage.length_m - foliage.leaf_length_m).abs() < 1e-6);
                    assert!((foliage.width_m - foliage.leaf_width_m).abs() < 1e-6);
                }
                Species::CoastRedwood => {
                    assert_eq!(foliage.kind, FoliageKind::RedwoodSpray);
                    assert!(
                        foliage.leaf_width_m < 0.01,
                        "needle width must remain subcell"
                    );
                    assert!(foliage.length_m > 3.0 * foliage.leaf_length_m);
                    assert!(foliage.width_m > 3.0 * foliage.leaf_width_m);
                }
            }
        }
    }
}

#[test]
fn foliage_density_does_not_change_branch_or_bud_identity() {
    for leafy in assets() {
        let mut recipe = leafy.recipe.clone();
        recipe.foliage_density = 0.0;
        let limits = GenerationLimits {
            max_foliage: 0,
            ..GenerationLimits::default()
        };
        let bare = generate(&recipe, limits).expect("bare tree needs no foliage admission");
        assert!(bare.foliage.is_empty());
        assert_eq!(bare.branches, leafy.branches);
        assert_eq!(bare.buds, leafy.buds);
        assert_eq!(bare.skeleton_hash(), leafy.skeleton_hash());
        assert_ne!(bare.stable_hash(), leafy.stable_hash());
    }
}

#[test]
fn changing_a_seed_changes_woody_structure_for_both_species() {
    for index in [0, 3] {
        let original = &assets()[index];
        let mut recipe = original.recipe.clone();
        recipe.seed ^= 0x85de_73b1_24ac_9f02;
        let changed =
            generate(&recipe, GenerationLimits::default()).expect("changed seed generates");
        assert_ne!(original.skeleton_hash(), changed.skeleton_hash());
        assert_ne!(original.stable_hash(), changed.stable_hash());
    }
}

#[test]
fn independent_parallel_generation_matches_serial_order() {
    let recipes = catalogue().specimens;
    let expected: Vec<_> = assets().iter().map(TreeAsset::stable_hash).collect();
    for workers in [2, 4] {
        let mut actual = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for worker in 0..workers {
                let recipes = &recipes;
                handles.push(scope.spawn(move || {
                    recipes
                        .iter()
                        .enumerate()
                        .rev()
                        .filter(|(index, _)| index % workers == worker)
                        .map(|(index, recipe)| {
                            let asset = generate(recipe, GenerationLimits::default())
                                .expect("parallel tree generates");
                            (index, asset.stable_hash())
                        })
                        .collect::<Vec<_>>()
                }));
            }
            handles
                .into_iter()
                .flat_map(|handle| handle.join().expect("tree worker completed"))
                .collect::<Vec<_>>()
        });
        actual.sort_by_key(|&(index, _)| index);
        assert_eq!(
            actual.into_iter().map(|(_, hash)| hash).collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn recipe_roundtrips_preserve_full_seed_range_and_reject_wrong_versions() {
    let mut source = catalogue();
    for (recipe, seed) in source.specimens.iter_mut().zip([
        0,
        1,
        i64::MAX as u64,
        1_u64 << 63,
        u64::MAX - 1,
        u64::MAX,
    ]) {
        recipe.seed = seed;
    }
    let encoded = toml::to_string(&source).expect("all u64 seeds have a TOML representation");
    let decoded = TreeCatalogue::from_toml(&encoded).expect("seed catalogue parses");
    assert_eq!(source.specimens, decoded.specimens);
    for version in [1, ARBOR_VERSION + 1] {
        source.version = version;
        let encoded =
            toml::to_string(&source).expect("unsupported version serializes for the negative case");
        assert!(matches!(
            TreeCatalogue::from_toml(&encoded),
            Err(TreeError::InvalidRecipe(_))
        ));
    }
}

#[test]
fn invalid_recipes_and_duplicate_names_are_rejected() {
    let source = catalogue();
    let mut nonfinite = source.specimens[0].clone();
    nonfinite.height_m = f32::NAN;
    assert!(matches!(
        generate(&nonfinite, GenerationLimits::default()),
        Err(TreeError::InvalidRecipe(_))
    ));
    let mut invalid_crown = source.specimens[0].clone();
    invalid_crown.crown_base_m = invalid_crown.height_m;
    assert!(matches!(
        generate(&invalid_crown, GenerationLimits::default()),
        Err(TreeError::InvalidRecipe(_))
    ));
    let mut duplicate = source;
    duplicate.specimens[1].name = duplicate.specimens[0].name.clone();
    let encoded = toml::to_string(&duplicate).expect("duplicate names still serialize");
    assert!(matches!(
        TreeCatalogue::from_toml(&encoded),
        Err(TreeError::InvalidRecipe(_))
    ));
}

#[test]
fn every_generation_limit_refuses_insufficient_capacity_explicitly() {
    let recipe = &catalogue().specimens[0];
    for limits in [
        GenerationLimits {
            max_branches: 0,
            ..GenerationLimits::default()
        },
        GenerationLimits {
            max_points: 1,
            ..GenerationLimits::default()
        },
        GenerationLimits {
            max_buds: 0,
            ..GenerationLimits::default()
        },
        GenerationLimits {
            max_foliage: 0,
            ..GenerationLimits::default()
        },
    ] {
        assert!(
            matches!(generate(recipe, limits), Err(TreeError::Budget(_))),
            "insufficient capacity must not return a partial tree: {limits:?}"
        );
    }
}

#[test]
fn graph_validation_rejects_disconnected_or_cyclic_parent_links() {
    let mut disconnected = assets()[0].clone();
    disconnected.branches[1].points[0].position += Vec3::X;
    assert!(matches!(
        disconnected.validate(),
        Err(TreeError::InvalidGraph(_))
    ));
    let mut cyclic = assets()[0].clone();
    cyclic.branches[1]
        .parent
        .as_mut()
        .expect("branch has a parent")
        .branch_id = 1;
    assert!(matches!(cyclic.validate(), Err(TreeError::InvalidGraph(_))));
}

#[test]
fn ten_thousand_manifests_are_bounded_deterministic_and_serializable() {
    let templates = catalogue();
    let expanded = templates
        .variants(10_000, 0x0123_4567_89ab_cdef)
        .expect("catalogue budget fits");
    let repeated = templates
        .variants(10_000, 0x0123_4567_89ab_cdef)
        .expect("same catalogue regenerates");
    assert_eq!(expanded.specimens, repeated.specimens);
    assert_eq!(expanded.specimens.len(), 10_000);
    let names: BTreeSet<_> = expanded
        .specimens
        .iter()
        .map(|recipe| &recipe.name)
        .collect();
    assert_eq!(names.len(), 10_000);
    assert!(
        expanded
            .specimens
            .iter()
            .all(|recipe| recipe.validate().is_ok())
    );
    let prefix = templates
        .variants(17, 0x0123_4567_89ab_cdef)
        .expect("small catalogue fits");
    assert_eq!(&expanded.specimens[..17], prefix.specimens);
    let changed = templates
        .variants(17, 0xfedc_ba98_7654_3210)
        .expect("different seed fits");
    assert_ne!(prefix.specimens, changed.specimens);
    let encoded =
        toml::to_string(&expanded).expect("10,000 variants serialize without seed overflow");
    let decoded = TreeCatalogue::from_toml(&encoded).expect("10,000 variants fit the parser bound");
    assert_eq!(expanded.specimens, decoded.specimens);
    assert!(matches!(
        templates.variants(0, 1),
        Err(TreeError::Budget(_))
    ));
    assert!(matches!(
        templates.variants(10_001, 1),
        Err(TreeError::Budget(_))
    ));
}
