//! Broad competing scaffold axes and an irregular bounded oak crown.

use glam::Vec3;

use super::{BranchPoint, Builder, Curve, TreeError, buttresses, horizontal, perpendicular};
use crate::arbor::Habit;
use crate::math::{cos, sin};

pub(super) fn grow(builder: &mut Builder) -> Result<(), TreeError> {
    let recipe = builder.asset.recipe.clone();
    let crown_height = recipe.height_m - recipe.crown_base_m;
    let stem_height = (recipe.crown_base_m + crown_height * 0.36).max(1.5);
    let mut rng = builder.rng(0);
    let bend = horizontal(rng.unit() * std::f32::consts::TAU);
    let stem_radius = recipe.dbh_m * 0.5;
    let taper = |y: f32| {
        let t = (y / stem_height).clamp(0.0, 1.0);
        (1.0 - 0.70 * libm::powf(t, 0.9))
            * (1.0 + 0.5 * libm::expf(-y / (0.45 + recipe.dbh_m * 0.4)))
    };
    let normalization = taper(1.3);
    let mut heights = vec![0.0, 0.3, 1.3];
    heights.extend((1..18).map(|i| stem_height * i as f32 / 18.0));
    heights.push(stem_height);
    heights.sort_by(f32::total_cmp);
    heights.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
    let points = heights
        .into_iter()
        .map(|y| {
            let t = y / stem_height;
            BranchPoint {
                position: Vec3::Y * y + bend * (stem_radius * 0.65 * sin(t * 2.2) * t),
                radius_m: stem_radius * taper(y) / normalization,
            }
        })
        .collect();
    builder.append(None, 0, false, points, true)?;
    buttresses(builder, 1.7)?;

    let main_count = match recipe.habit {
        Habit::Young => rng.count(6, 8),
        Habit::Woodland => rng.count(7, 9),
        Habit::OpenGrown | Habit::OldGrowth => rng.count(9, 12),
    };
    let angle0 = rng.unit() * std::f32::consts::TAU;
    for i in 0..main_count {
        let f = i as f32 / (main_count - 1) as f32;
        let attach_y = if i + 1 == main_count {
            stem_height
        } else {
            recipe.crown_base_m + (stem_height - recipe.crown_base_m) * f
        };
        let parent = at_height(builder, attach_y)?;
        let start = builder
            .asset
            .attachment_position(parent)
            .ok_or(TreeError::InvalidGraph("oak scaffold attachment"))?;
        let azimuth = angle0 + i as f32 * 2.399_963 + rng.range(-0.32, 0.32);
        let outward = horizontal(azimuth);
        let crown_fraction = if i + 1 == main_count {
            0.84
        } else {
            0.23 + 0.48 * f + rng.range(-0.06, 0.06)
        };
        let endpoint_y = recipe.crown_base_m + crown_height * crown_fraction;
        let radial_scale = libm::sqrtf(
            (1.0 - (2.0 * crown_fraction - 1.0) * (2.0 * crown_fraction - 1.0)).max(0.0),
        );
        let reach = recipe.crown_width_m * 0.5 * radial_scale * rng.range(0.55, 0.75);
        let end = outward * reach + Vec3::Y * endpoint_y;
        let delta = end - start;
        let length = delta.length();
        let side = Vec3::Y.cross(outward) * rng.range(-0.12, 0.12) * length;
        let droop = if recipe.habit == Habit::Woodland {
            0.035
        } else {
            0.10
        };
        let parent_radius = radius_at_attachment(builder, parent)?;
        let radius = parent_radius * rng.range(0.58, 0.73);
        let id = builder.curve(
            parent,
            1,
            false,
            Curve {
                first: start + delta * 0.28 + side - Vec3::Y * (length * droop),
                second: start + delta * 0.72 + side * 0.7 - Vec3::Y * (length * droop * 0.45),
                end,
                base_radius: radius,
                tip_radius: (radius * 0.065).max(0.004),
                segments: 9,
            },
        )?;
        children(builder, id, 2)?;
    }
    Ok(())
}

fn children(builder: &mut Builder, parent_id: u32, order: u8) -> Result<(), TreeError> {
    let mut rng = builder.rng(0x6f61_6b00_0000 | u64::from(parent_id));
    let parent = &builder.asset.branches[parent_id as usize];
    let parent_length: f32 = parent
        .points
        .windows(2)
        .map(|p| p[1].position.distance(p[0].position))
        .sum();
    let count = match order {
        2 => rng.count(6, 9),
        3 => rng.count(5, 8),
        _ => rng.count(5, 7),
    };
    let phase = rng.unit() * std::f32::consts::TAU;
    for i in 0..count {
        let f = 0.21 + 0.77 * (i as f32 + rng.range(0.15, 0.85)) / count as f32;
        let (attachment, root, tangent) = builder.sample(parent_id, f)?;
        let side = perpendicular(tangent);
        let normal = tangent.cross(side).normalize_or(Vec3::Y);
        // Fork around the parent axis in three dimensions. Rotation only
        // around world-up leaves upright parents with nearly parallel shoots.
        let azimuth = phase + i as f32 * 2.399_963 + rng.range(-0.55, 0.55);
        let lateral = side * cos(azimuth) + normal * sin(azimuth);
        let angle = match order {
            2 => rng.range(0.58, 1.19),
            3 => rng.range(0.68, 1.42),
            _ => rng.range(0.62, 1.48),
        };
        let outward = Vec3::new(root.position.x, 0.0, root.position.z).normalize_or(Vec3::X);
        let direction = (tangent * cos(angle)
            + lateral * sin(angle)
            + outward * 0.06
            + Vec3::Y * rng.range(0.02, 0.16))
        .normalize_or(Vec3::Y);
        let fraction = match order {
            2 => rng.range(0.38, 0.63),
            3 => rng.range(0.36, 0.58),
            _ => rng.range(0.34, 0.52),
        };
        let intended_length = (parent_length * fraction).max(0.12);
        let length =
            crown_reach(builder, root.position, direction, intended_length) * rng.range(0.86, 1.0);
        let end = root.position + direction * length;
        let delta = end - root.position;
        if length < 0.055 {
            continue;
        }
        let bowed = side * (length * rng.range(-0.12, 0.12));
        let base_radius = (root.radius_m * rng.range(0.40, 0.59)).max(0.0015);
        let tip_radius = (base_radius * if order == 4 { 0.12 } else { 0.19 }).max(0.0007);
        let dead = order == 2
            && builder.asset.recipe.damage > 0.0
            && rng.unit() < builder.asset.recipe.damage * 0.10;
        let id = builder.curve(
            attachment,
            order,
            dead,
            Curve {
                first: root.position + delta * 0.30 + bowed,
                second: root.position + delta * 0.72 + bowed * 0.55 - Vec3::Y * (length * 0.03),
                end,
                base_radius,
                tip_radius,
                segments: if order == 2 { 7 } else { 5 },
            },
        )?;
        if order < 4 && !dead {
            children(builder, id, order + 1)?;
        }
    }
    Ok(())
}

fn crown_reach(builder: &Builder, root: Vec3, direction: Vec3, requested: f32) -> f32 {
    let recipe = &builder.asset.recipe;
    let centre = Vec3::Y * ((recipe.height_m + recipe.crown_base_m) * 0.5);
    let radii = Vec3::new(
        recipe.crown_width_m * 0.5,
        (recipe.height_m - recipe.crown_base_m) * 0.5,
        recipe.crown_width_m * 0.5,
    );
    let origin = (root - centre) / radii;
    let ray = direction / radii;
    let a = ray.length_squared();
    let b = 2.0 * origin.dot(ray);
    let c = origin.length_squared() - 0.985 * 0.985;
    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        return 0.0;
    }
    let exit = (-b + libm::sqrtf(discriminant)) / (2.0 * a);
    requested.min(exit.max(0.0))
}

fn at_height(builder: &Builder, y: f32) -> Result<super::Attachment, TreeError> {
    let points = &builder.asset.branches[0].points;
    for (segment, pair) in points.windows(2).enumerate() {
        if pair[1].position.y >= y {
            let t = ((y - pair[0].position.y) / (pair[1].position.y - pair[0].position.y))
                .clamp(0.0, 1.0);
            return Ok(super::Attachment {
                branch_id: 0,
                segment: segment as u32,
                t,
            });
        }
    }
    Err(TreeError::InvalidGraph("oak attachment beyond stem"))
}

fn radius_at_attachment(
    builder: &Builder,
    attachment: super::Attachment,
) -> Result<f32, TreeError> {
    let points = &builder.asset.branches[attachment.branch_id as usize].points;
    let a = points
        .get(attachment.segment as usize)
        .ok_or(TreeError::InvalidGraph("oak radius attachment"))?
        .radius_m;
    let b = points
        .get(attachment.segment as usize + 1)
        .ok_or(TreeError::InvalidGraph("oak radius attachment"))?
        .radius_m;
    Ok(a + (b - a) * attachment.t)
}
