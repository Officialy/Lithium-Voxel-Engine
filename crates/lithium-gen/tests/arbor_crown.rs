//! Public geometry regressions for branch-shaped oak crowns.
use glam::Vec3;
use lithium_gen::arbor::{GenerationLimits, Habit, TreeCatalogue, generate};

fn woodland() -> lithium_gen::arbor::TreeRecipe {
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))
    .unwrap();
    let mut recipe = catalogue
        .specimens
        .into_iter()
        .find(|r| r.name == "woodland_oak")
        .unwrap();
    recipe.foliage_density = 0.0;
    recipe
}

#[test]
fn woodland_tips_are_not_all_trimmed_to_one_ellipsoid() {
    let recipe = woodland();
    let tree = generate(&recipe, GenerationLimits::default()).unwrap();
    let mut parents = vec![false; tree.branches.len()];
    for b in &tree.branches {
        if let Some(a) = b.parent {
            parents[a.branch_id as usize] = true;
        }
    }
    let centre = Vec3::Y * ((recipe.height_m + recipe.crown_base_m) * 0.5);
    let radii = Vec3::new(
        recipe.crown_width_m,
        recipe.height_m - recipe.crown_base_m,
        recipe.crown_width_m,
    ) * 0.5;
    let tips: Vec<_> = tree
        .branches
        .iter()
        .filter(|b| {
            b.order >= 2 && b.points.last().unwrap().position.y > 0.0 && !parents[b.id as usize]
        })
        .map(|b| ((b.points.last().unwrap().position - centre) / radii).length_squared())
        .collect();
    let outside = tips.iter().filter(|&&v| v > 1.02 * 1.02).count();
    let interior = tips.iter().filter(|&&v| v < 0.75 * 0.75).count();
    // Detect a shared trim while requiring a populated interior.
    assert!(tips.len() > 200);
    assert!(
        outside * 20 > tips.len(),
        "only {outside}/{} terminal tips escaped the shared ellipsoid",
        tips.len()
    );
    assert!(interior * 4 > tips.len());
}

#[test]
fn narrow_and_wide_inputs_keep_finite_connected_crown_geometry() {
    for (height, width, base, habit) in [
        (3.0, 1.0, 0.2, Habit::Young),
        (150.0, 1.0, 100.0, Habit::Woodland),
        (150.0, 100.0, 0.2, Habit::OpenGrown),
        (8.0, 28.0, 1.5, Habit::OpenGrown),
    ] {
        let mut recipe = woodland();
        recipe.height_m = height;
        recipe.crown_width_m = width;
        recipe.crown_base_m = base;
        recipe.dbh_m = 0.2;
        recipe.habit = habit;
        recipe.seed = 731;
        let asset = generate(&recipe, GenerationLimits::default()).unwrap();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for branch in &asset.branches[1..] {
            assert_eq!(
                branch.points[0].position,
                asset.attachment_position(branch.parent.unwrap()).unwrap()
            );
            if branch.order == 1 && branch.points[0].position.y == 0.0 {
                continue;
            }
            for p in &branch.points {
                assert!(p.position.is_finite() && p.radius_m.is_finite());
                lo = lo.min(p.position);
                hi = hi.max(p.position);
            }
        }
        assert!((0.90 * height..=1.10 * height).contains(&hi.y));
        assert!((hi.x - lo.x).max(hi.z - lo.z) <= width * 1.35);
    }
}
