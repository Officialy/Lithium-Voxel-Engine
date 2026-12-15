//! Reproducible synthetic twigs whose full foliage fits in each crop.

use glam::Vec3;
use lithium_gen::arbor::{
    Attachment, Branch, BranchPoint, Foliage, FoliageKind, Habit, Species, TreeAsset, TreeRecipe,
};

type Fixture = (&'static str, TreeAsset, [i64; 3], [u32; 3]);

pub(super) fn all() -> Vec<Fixture> {
    vec![
        (
            "oak_between_planes",
            twig(1.0, FoliageKind::OakLeaf),
            [-5, 95, -5],
            [60, 12, 50],
        ),
        (
            "oak_on_centres",
            twig(1.005, FoliageKind::OakLeaf),
            [-5, 95, -5],
            [60, 12, 50],
        ),
        (
            "redwood_between_planes",
            twig(1.0, FoliageKind::RedwoodSpray),
            [-5, 95, -5],
            [60, 12, 50],
        ),
        (
            "redwood_on_centres",
            twig(1.005, FoliageKind::RedwoodSpray),
            [-5, 95, -5],
            [60, 12, 50],
        ),
    ]
}

fn twig(height: f32, kind: FoliageKind) -> TreeAsset {
    let tip = Vec3::new(0.3, height, 0.3);
    let length = if kind == FoliageKind::OakLeaf {
        0.12
    } else {
        0.20
    };
    let width = if kind == FoliageKind::OakLeaf {
        0.08
    } else {
        0.04
    };
    TreeAsset {
        recipe: TreeRecipe {
            name: "support_fixture".into(),
            species: Species::PedunculateOak,
            habit: Habit::Young,
            seed: 17,
            height_m: 3.0,
            dbh_m: 0.05,
            crown_width_m: 1.0,
            crown_base_m: 1.0,
            leaf_length_m: 0.12,
            leaf_width_m: 0.08,
            foliage_density: 1.0,
            damage: 0.0,
        },
        branches: vec![
            Branch {
                id: 0,
                parent: None,
                order: 0,
                dead: false,
                points: vec![
                    BranchPoint {
                        position: Vec3::ZERO,
                        radius_m: 0.02,
                    },
                    BranchPoint {
                        position: Vec3::Y * 3.0,
                        radius_m: 0.02,
                    },
                ],
            },
            Branch {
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
            },
        ],
        buds: Vec::new(),
        foliage: vec![Foliage {
            id: 1,
            attachment: Attachment {
                branch_id: 1,
                segment: 0,
                t: 1.0,
            },
            kind,
            centre: tip + Vec3::X * (length * 0.5),
            axis: Vec3::X,
            side: Vec3::Z,
            length_m: length,
            width_m: width,
            leaf_length_m: if kind == FoliageKind::OakLeaf {
                length
            } else {
                0.02
            },
            leaf_width_m: if kind == FoliageKind::OakLeaf {
                width
            } else {
                0.002
            },
            shade: 0,
        }],
    }
}
