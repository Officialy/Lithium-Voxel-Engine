//! Independent layout and graph checks for the mixed woodland fixture.
use lithium_core::centimetres::WORLD_LIMIT_CM;
use lithium_gen::arbor::{Species, TreeCatalogue, Woodland, grow_in_stand};
use std::collections::BTreeMap;

fn catalogue() -> TreeCatalogue {
    TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))
    .unwrap()
}

#[test]
fn tiled_and_whole_layouts_match_with_signed_unaligned_seams() {
    let w = Woodland::new(&catalogue(), 20261215).unwrap();
    let all = w.sites([-6400; 2], [6400; 2]).unwrap();
    let mut tiled = BTreeMap::new();
    for z in [-6400, 1023, 6400].windows(2).rev() {
        for x in [-6400, -1, 6400].windows(2).rev() {
            for s in w.sites([x[0], z[0]], [x[1], z[1]]).unwrap() {
                assert!(tiled.insert(s.base, s.recipe).is_none());
            }
        }
    }
    assert_eq!(all.len(), tiled.len());
    for species in [Species::PedunculateOak, Species::CoastRedwood] {
        assert!(all.iter().any(|s| s.recipe.species == species));
    }
    for (i, s) in all.iter().enumerate() {
        assert_eq!(tiled[&s.base], s.recipe);
        let [x, y, z] = s.base.cm();
        assert_eq!(y, w.soil(x, z));
        assert!((x - w.trail_x(z)).abs() >= 175);
        for other in &all[..i] {
            let [a, _, b] = other.base.cm();
            let (dx, dz) = (a - x, b - z);
            assert!(dx * dx + dz * dz >= 390 * 390);
        }
    }
}

#[test]
fn border_competitors_affect_the_same_tree_with_only_one_cell_loaded() {
    let w = Woodland::new(&catalogue(), 20261215).unwrap();
    let all = w.sites([-6400; 2], [6400; 2]).unwrap();
    // Compare a small independent neighbourhood with all potential
    // competitors in a 50 m reference box, including outside the plot.
    for site in all.iter().filter(|s| {
        let [x, _, z] = s.base.cm();
        x.abs() > 6000 || z.abs() > 6000
    }) {
        let [x, _, z] = site.base.cm();
        let cell = w.sites([x, z], [x + 1, z + 1]).unwrap();
        assert_eq!(cell.len(), 1);
        let local = w.neighbours(&cell[0]).unwrap();
        if !local.iter().any(|s| {
            let [a, _, b] = s.base.cm();
            !(-6400..6400).contains(&a) || !(-6400..6400).contains(&b)
        }) {
            continue;
        }
        let reference = w.sites([x - 2500, z - 2500], [x + 2500, z + 2500]).unwrap();
        let i = reference.iter().position(|s| s.base == site.base).unwrap();
        let expected = grow_in_stand(&reference, i, Default::default()).unwrap();
        let actual = w.grow(&cell[0], Default::default()).unwrap();
        assert_eq!(expected.stable_hash(), actual.stable_hash());
        return;
    }
    panic!("fixture lacks a cross-border competitor");
}

#[test]
fn field_is_bounded_and_handles_signed_world_edges() {
    let mut recipes = catalogue();
    let w = Woodland::new(&recipes, 9).unwrap();
    assert!(w.sites([0; 2], [12801, 1]).is_err());
    assert!(w.sites([1, 0], [1, 1]).is_err());
    assert!(w.sites([i64::MIN; 2], [i64::MAX; 2]).is_err());
    let mut visited = 0;
    for start in [-WORLD_LIMIT_CM, WORLD_LIMIT_CM + 1 - 3200] {
        for site in w.sites([start; 2], [start + 3200; 2]).unwrap() {
            assert_eq!(w.neighbours(&site).unwrap()[0].base, site.base);
            visited += 1;
        }
    }
    assert!(visited > 0);
    recipes.specimens.pop();
    assert!(Woodland::new(&recipes, 9).is_err());
}

#[test]
fn placement_depends_on_seed_but_not_template_order() {
    let mut recipes = catalogue();
    let sample = |c: &TreeCatalogue, seed| {
        Woodland::new(c, seed)
            .unwrap()
            .sites([-1500; 2], [1500; 2])
            .unwrap()
            .into_iter()
            .map(|p| (p.base, p.recipe))
            .collect::<Vec<_>>()
    };
    let a = sample(&recipes, 8);
    assert_ne!(a, sample(&recipes, 9));
    recipes.specimens.reverse();
    assert_eq!(a, sample(&recipes, 8));
}
