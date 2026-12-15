//! Physical leaves and needle-bearing shoots, attached after wood construction.

use glam::Vec3;

use super::{Builder, FOLIAGE_STREAM, Rng, TreeError, mix, perpendicular, rotate};
use crate::arbor::{Foliage, FoliageKind, Species};

pub(super) fn populate(builder: &mut Builder) -> Result<(), TreeError> {
    let recipe = builder.asset.recipe.clone();
    if recipe.foliage_density == 0.0 {
        return Ok(());
    }
    let mut has_children = vec![false; builder.asset.branches.len()];
    for branch in &builder.asset.branches {
        if let Some(parent) = branch.parent {
            has_children[parent.branch_id as usize] = true;
        }
    }
    for (index, &internal) in has_children.iter().enumerate() {
        let branch = &builder.asset.branches[index];
        if branch.dead
            || branch.order < 2
            || branch.points.last().is_some_and(|p| p.position.y < 0.0)
        {
            continue;
        }
        let length: f32 = branch
            .points
            .windows(2)
            .map(|points| points[0].position.distance(points[1].position))
            .sum();
        // Leaves occupy terminal axes; the unbranched distal part of an
        // internal shoot can also bear foliage. Older structural wood stays
        // bare rather than acquiring leaves by proximity to a crown volume.
        let start = if internal { 0.90 } else { 0.04 };
        let density = match recipe.species {
            Species::PedunculateOak => 43.0,
            Species::CoastRedwood => 48.0,
        };
        let count = libm::ceilf(length * (1.0 - start) * density * recipe.foliage_density) as usize;
        if count
            > builder
                .limits
                .max_foliage
                .saturating_sub(builder.asset.foliage.len())
        {
            return Err(TreeError::Budget("foliage records"));
        }
        let branch_id = branch.id;
        for ordinal in 0..count {
            let id = (u64::from(branch_id) << 32) | ordinal as u64;
            let mut rng = Rng::new(recipe.seed ^ FOLIAGE_STREAM ^ mix(id));
            let fraction =
                start + (1.0 - start) * (ordinal as f32 + rng.range(0.10, 0.90)) / count as f32;
            let (attachment, root, tangent) = builder.sample(branch_id, fraction)?;
            let normal = perpendicular(tangent);
            let (kind, axis, side, length_m, width_m, leaf_length_m, leaf_width_m) =
                match recipe.species {
                    Species::PedunculateOak => {
                        let around = rotate(
                            normal,
                            tangent,
                            ordinal as f32 * 2.399_963 + rng.range(-0.38, 0.38),
                        );
                        let axis = (around * 0.85
                            + tangent * rng.range(0.28, 0.65)
                            + Vec3::Y * rng.range(-0.08, 0.30))
                        .normalize_or(around);
                        let side = rotate(perpendicular(axis), axis, rng.range(-0.70, 0.70));
                        let size = rng.range(0.80, 1.20);
                        let length_m = recipe.leaf_length_m * size;
                        let width_m = recipe.leaf_width_m * size;
                        (
                            FoliageKind::OakLeaf,
                            axis,
                            side,
                            length_m,
                            width_m,
                            length_m,
                            width_m,
                        )
                    }
                    Species::CoastRedwood => {
                        let sign = if ordinal % 2 == 0 { 1.0 } else { -1.0 };
                        let lateral = Vec3::Y.cross(tangent).normalize_or(normal);
                        let axis = (tangent * rng.range(0.50, 0.85)
                            + lateral * (sign * rng.range(0.65, 1.05))
                            + Vec3::Y * rng.range(-0.16, 0.14))
                        .normalize_or(tangent);
                        let side = rotate(
                            Vec3::Y.cross(axis).normalize_or(perpendicular(axis)),
                            axis,
                            rng.range(-0.22, 0.22),
                        );
                        let size = rng.range(0.80, 1.20);
                        let leaf_length = recipe.leaf_length_m * size;
                        let leaf_width = recipe.leaf_width_m * size;
                        let shoot_length = rng.range(0.16, 0.27).max(leaf_length * 4.5).min(2.0);
                        let shoot_width = (leaf_length * rng.range(1.75, 2.15)).min(shoot_length);
                        (
                            FoliageKind::RedwoodSpray,
                            axis,
                            side,
                            shoot_length,
                            shoot_width,
                            leaf_length,
                            leaf_width,
                        )
                    }
                };
            builder.asset.foliage.push(Foliage {
                id,
                attachment,
                kind,
                centre: root.position + axis * (length_m * 0.5),
                axis,
                side,
                length_m,
                width_m,
                leaf_length_m,
                leaf_width_m,
                shade: rng.count(0, 15) as u8,
            });
        }
    }
    Ok(())
}
