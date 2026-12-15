//! A dominant bole, irregular lateral tiers and flattened branchlet fans.

use glam::Vec3;

use super::{
    Attachment, BranchPoint, Builder, Curve, TreeError, buttresses, horizontal, perpendicular,
};
use crate::arbor::Habit;
use crate::math::sin;

pub(super) fn grow(builder: &mut Builder) -> Result<(), TreeError> {
    let recipe = builder.asset.recipe.clone();
    let mut rng = builder.rng(0);
    let replacement = recipe.habit == Habit::OldGrowth && recipe.damage > 0.25;
    let stem_height = if replacement {
        (recipe.height_m * 0.89)
            .max(recipe.crown_base_m + (recipe.height_m - recipe.crown_base_m) * 0.60)
    } else {
        recipe.height_m
    };
    let radius = recipe.dbh_m * 0.5;
    let bend = horizontal(rng.unit() * std::f32::consts::TAU);
    let taper = |y: f32| {
        let t = (y / recipe.height_m).clamp(0.0, 1.0);
        (0.004 + 0.996 * libm::powf(1.0 - t, 0.88))
            * (1.0 + 0.55 * libm::expf(-y / (0.7 + recipe.dbh_m * 0.55)))
    };
    let normalization = taper(1.3);
    let mut heights = vec![0.0, 0.3, 1.3];
    heights.extend((1..36).map(|i| stem_height * i as f32 / 36.0));
    heights.push(stem_height);
    heights.sort_by(f32::total_cmp);
    heights.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
    let points = heights
        .into_iter()
        .map(|y| {
            let t = y / recipe.height_m;
            BranchPoint {
                position: Vec3::Y * y + bend * (recipe.dbh_m * 0.21 * sin(t * 2.7) * t),
                radius_m: (radius * taper(y) / normalization).max(0.002),
            }
        })
        .collect();
    builder.append(None, 0, false, points, true)?;
    buttresses(builder, 1.9)?;

    // A few old attachment scars keep the clear bole distinct from a young
    // tree without filling it with a regular ladder of living branches.
    if recipe.crown_base_m > 5.0 {
        let count = rng.count(4, 8);
        for i in 0..count {
            let y = recipe.crown_base_m * (0.22 + 0.68 * i as f32 / count as f32);
            let (attachment, start, parent_radius) = at_height(builder, 0, y)?;
            let direction = horizontal(rng.unit() * std::f32::consts::TAU);
            let length = recipe.dbh_m * rng.range(0.72, 1.18);
            let end = start + direction * length + Vec3::Y * (length * rng.range(-0.2, 0.2));
            let base_radius = (parent_radius * rng.range(0.10, 0.18)).max(0.012);
            builder.curve(
                attachment,
                1,
                true,
                Curve {
                    first: start + direction * (length * 0.3),
                    second: start + (end - start) * 0.7,
                    end,
                    base_radius,
                    tip_radius: base_radius * 0.65,
                    segments: 3,
                },
            )?;
        }
    }

    laterals(builder, 0, 1, recipe.crown_base_m, stem_height * 0.988)?;
    if replacement {
        let attach_y = recipe.crown_base_m + (stem_height - recipe.crown_base_m) * 0.58;
        let (attachment, start, parent_radius) = at_height(builder, 0, attach_y)?;
        let direction = horizontal(rng.unit() * std::f32::consts::TAU);
        let end = Vec3::Y * recipe.height_m + direction * (recipe.crown_width_m * 0.085);
        let height = end.y - start.y;
        let leader = builder.curve(
            attachment,
            1,
            false,
            Curve {
                first: start
                    + direction * (recipe.crown_width_m * 0.07)
                    + Vec3::Y * (height * 0.23),
                second: end - Vec3::Y * (height * 0.32)
                    + direction * (recipe.crown_width_m * 0.025),
                end,
                base_radius: parent_radius * 0.47,
                tip_radius: 0.009,
                segments: 12,
            },
        )?;
        laterals(
            builder,
            leader,
            2,
            attach_y + height * 0.29,
            recipe.height_m * 0.993,
        )?;
    }
    Ok(())
}

fn laterals(
    builder: &mut Builder,
    parent: u32,
    order: u8,
    low: f32,
    high: f32,
) -> Result<(), TreeError> {
    let recipe = builder.asset.recipe.clone();
    let mut rng = builder.rng(0x7469_6572_0000 | u64::from(parent));
    let spacing = if recipe.habit == Habit::Young {
        0.32
    } else {
        0.47
    };
    // Persist a shaded sector through successive tiers. Recession is
    // strongest near the crown base and weakens toward the leader.
    let shade = horizontal(builder.rng(0x7368_6164_6500).unit() * std::f32::consts::TAU);
    let count = (((high - low) / spacing) as usize).max(5);
    let angle0 = rng.unit() * std::f32::consts::TAU;
    for i in 0..count {
        let f = (i as f32 + rng.range(0.12, 0.88)) / count as f32;
        let y = low + (high - low) * f;
        let crown_fraction =
            ((y - recipe.crown_base_m) / (recipe.height_m - recipe.crown_base_m)).clamp(0.0, 1.0);
        let (attachment, start, parent_radius) = at_height(builder, parent, y)?;
        let azimuth = angle0 + i as f32 * 2.399_963 + rng.range(-0.36, 0.36);
        let outward = horizontal(azimuth);
        let side = Vec3::Y.cross(outward);
        let width = recipe.crown_width_m * 0.5 * libm::powf(1.0 - crown_fraction, 0.68);
        let overlap = outward.dot(shade).max(0.0);
        let exposure = 1.0 - 0.34 * (overlap * overlap) * (1.0 - crown_fraction);
        let reach = (exposure * width * rng.range(0.78, 1.01)).max(0.16);
        let rise = reach * (0.04 + 0.40 * crown_fraction + rng.range(-0.08, 0.12));
        let end = start + outward * reach + Vec3::Y * rise;
        let sweep = side * (reach * rng.range(-0.18, 0.18));
        let droop = reach * (0.09 + 0.12 * (1.0 - crown_fraction));
        let base_radius = (parent_radius * rng.range(0.13, 0.23)).max(0.0035);
        let dead =
            recipe.damage > 0.0 && crown_fraction < 0.55 && rng.unit() < recipe.damage * 0.12;
        let child = builder.curve(
            attachment,
            order,
            dead,
            Curve {
                first: start + outward * (reach * 0.24) - Vec3::Y * droop + sweep * 0.6,
                second: start + outward * (reach * 0.70) + sweep - Vec3::Y * (droop * 0.55),
                end,
                base_radius,
                tip_radius: (base_radius * 0.045).max(0.0008),
                segments: 8,
            },
        )?;
        if !dead {
            branchlets(builder, child, order + 1, 0)?;
        }
    }
    Ok(())
}

fn branchlets(
    builder: &mut Builder,
    parent_id: u32,
    order: u8,
    depth: u8,
) -> Result<(), TreeError> {
    let mut rng = builder.rng(0x6661_6e73_0000 | u64::from(parent_id));
    let parent = &builder.asset.branches[parent_id as usize];
    let parent_length: f32 = parent
        .points
        .windows(2)
        .map(|p| p[1].position.distance(p[0].position))
        .sum();
    let count = if depth == 0 {
        rng.count(8, 12)
    } else {
        rng.count(6, 9)
    };
    for i in 0..count {
        let f = 0.22 + 0.76 * (i as f32 + rng.range(0.15, 0.85)) / count as f32;
        let (attachment, root, tangent) = builder.sample(parent_id, f)?;
        let side = Vec3::Y.cross(tangent).normalize_or(perpendicular(tangent));
        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
        let direction = (tangent * rng.range(0.55, 0.85)
            + side * (sign * rng.range(0.60, 1.10))
            + Vec3::Y * rng.range(-0.48, 0.15))
        .normalize_or(tangent);
        let fraction = if depth == 0 {
            rng.range(0.29, 0.44)
        } else {
            rng.range(0.34, 0.57)
        };
        let length = (parent_length * fraction * (1.13 - f * 0.38)).max(0.075);
        let mut end = root.position + direction * length;
        end.y = end.y.min(builder.asset.recipe.height_m * 0.997);
        let delta = end - root.position;
        if delta.length() < 0.02 {
            continue;
        }
        let bow = -Vec3::Y * (length * rng.range(0.08, 0.22));
        let base_radius = (root.radius_m * rng.range(0.27, 0.43)).max(0.0010);
        let child = builder.curve(
            attachment,
            order,
            false,
            Curve {
                first: root.position + delta * 0.28 + bow,
                second: root.position + delta * 0.72 + bow * 0.65,
                end,
                base_radius,
                tip_radius: (base_radius * 0.12).max(0.0005),
                segments: 5,
            },
        )?;
        if depth == 0 {
            branchlets(builder, child, order + 1, 1)?;
        }
    }
    Ok(())
}

fn at_height(
    builder: &Builder,
    branch_id: u32,
    y: f32,
) -> Result<(Attachment, Vec3, f32), TreeError> {
    let branch = builder
        .asset
        .branches
        .get(branch_id as usize)
        .ok_or(TreeError::InvalidGraph("redwood parent axis"))?;
    for (segment, points) in branch.points.windows(2).enumerate() {
        if points[1].position.y >= y {
            let t = ((y - points[0].position.y) / (points[1].position.y - points[0].position.y))
                .clamp(0.0, 1.0);
            return Ok((
                Attachment {
                    branch_id,
                    segment: segment as u32,
                    t,
                },
                points[0].position + (points[1].position - points[0].position) * t,
                points[0].radius_m + (points[1].radius_m - points[0].radius_m) * t,
            ));
        }
    }
    Err(TreeError::InvalidGraph("redwood attachment beyond stem"))
}
