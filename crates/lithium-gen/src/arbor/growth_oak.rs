//! Broad competing scaffold axes and an irregular bounded oak crown.

use glam::Vec3;

use super::{BranchPoint, Builder, Curve, TreeError, buttresses, horizontal, perpendicular};
use crate::arbor::Habit;
use crate::math::{cos, sin};

#[path = "oak_crown.rs"]
mod crown;
use crown::CrownSpace;

pub(super) fn grow(builder: &mut Builder) -> Result<(), TreeError> {
    let recipe = builder.asset.recipe.clone();
    let crown_height = recipe.height_m - recipe.crown_base_m;
    let stem_height = (recipe.crown_base_m + crown_height * 0.36).max(1.5);
    let mut rng = builder.rng(0);
    let bend = horizontal(rng.unit() * std::f32::consts::TAU);
    let mut crown_rng = builder.rng(0x6372_6f77_6e72_6f6f);
    let space = CrownSpace::new(&recipe, &mut crown_rng);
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
            recipe.crown_base_m
                + (stem_height - recipe.crown_base_m)
                    * (f + rng.range(-0.035, 0.035)).clamp(0.0, 1.0)
        };
        let parent = at_height(builder, attach_y)?;
        let start = builder
            .asset
            .attachment_position(parent)
            .ok_or(TreeError::InvalidGraph("oak scaffold attachment"))?;
        let azimuth = angle0 + i as f32 * 2.399_963 + rng.range(-0.48, 0.48);
        let outward = horizontal(azimuth);
        let vigour = (space.opportunity(outward) * rng.range(0.82, 1.12)).clamp(0.40, 1.12);
        let crown_fraction = if i + 1 == main_count {
            rng.range(0.935, 0.96)
        } else {
            0.24 + 0.60 * f + rng.range(-0.075, 0.075)
        };
        let endpoint_y = recipe.crown_base_m + crown_height * crown_fraction;
        let radial_fraction = if i + 1 == main_count {
            rng.range(0.16, 0.34)
        } else {
            rng.range(0.58, 0.84)
        };
        let reach = recipe.crown_width_m * 0.5 * radial_fraction * (0.55 + 0.45 * vigour);
        let end = outward * reach + space.offset(crown_fraction) + Vec3::Y * endpoint_y;
        let delta = end - start;
        let length = delta.length();
        let side = Vec3::Y.cross(outward)
            * rng.range(-0.12, 0.12)
            * length.min(recipe.crown_width_m * 0.8);
        let droop = if recipe.habit == Habit::Woodland {
            0.035
        } else {
            0.10
        };
        let sag = (length * droop).min(crown_height * 0.08);
        let parent_radius = radius_at_attachment(builder, parent)?;
        let radius = parent_radius * rng.range(0.58, 0.73) * libm::sqrtf(vigour);
        let id = builder.curve(
            parent,
            1,
            false,
            Curve {
                first: start + delta * 0.28 + side - Vec3::Y * sag,
                second: start + delta * 0.72 + side * 0.7 - Vec3::Y * (sag * 0.45),
                end,
                base_radius: radius,
                tip_radius: (radius * 0.065).max(0.004),
                segments: 9,
            },
        )?;
        children(builder, &space, id, 2, vigour)?;
    }
    Ok(())
}

fn children(
    builder: &mut Builder,
    space: &CrownSpace,
    parent_id: u32,
    order: u8,
    inherited_vigour: f32,
) -> Result<(), TreeError> {
    let mut rng = builder.rng(0x6f61_6b00_0000 | u64::from(parent_id));
    let parent = &builder.asset.branches[parent_id as usize];
    let parent_length: f32 = parent
        .points
        .windows(2)
        .map(|p| p[1].position.distance(p[0].position))
        .sum();
    let requested_count = match order {
        2 => rng.count(6, 9),
        3 => rng.count(5, 8),
        _ => rng.count(8, 12),
    };
    let count = (requested_count as f32 * (0.62 + inherited_vigour * 0.38)) as usize;
    let phase = rng.unit() * std::f32::consts::TAU;
    for i in 0..count {
        let start = if order == 2 { 0.25 } else { 0.40 };
        let f = start + (0.98 - start) * (i as f32 + rng.range(0.10, 0.90)) / count as f32;
        let (attachment, root, tangent) = builder.sample(parent_id, f)?;
        let side = perpendicular(tangent);
        let normal = tangent.cross(side).normalize_or(Vec3::Y);
        // Fork around the parent axis in three dimensions. Rotation only
        // around world-up leaves upright parents with nearly parallel shoots.
        let azimuth = phase + i as f32 * 2.399_963 + rng.range(-0.70, 0.70);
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
        let opportunity = space.opportunity(outward);
        let vigour = (inherited_vigour * rng.range(0.86, 1.13))
            .min(0.55 + opportunity * 0.55)
            .clamp(0.35, 1.10);
        let fraction = match order {
            2 => rng.range(0.30, 0.53),
            3 => rng.range(0.35, 0.58),
            _ => rng.range(0.39, 0.61),
        };
        let available = if order == 2 {
            parent_length.min(builder.asset.recipe.crown_width_m * 0.62)
        } else {
            parent_length
        };
        let length = (available * fraction * (0.55 + vigour * 0.45)).max(0.06);
        let end = root.position + direction * length;
        let delta = end - root.position;
        let bowed = side * (length * rng.range(-0.12, 0.12));
        let first = root.position + delta * 0.30 + bowed;
        let second = root.position + delta * 0.72 + bowed * 0.55 - Vec3::Y * (length * 0.03);
        // The Bezier lies in the convex hull of its controls. Reject a whole
        // shoot if it exceeds the guard to avoid piling up tips on one surface.
        if ![root.position, first, second, end]
            .into_iter()
            .all(|p| space.admits(p))
        {
            continue;
        }
        let base_radius = (root.radius_m * rng.range(0.40, 0.59) * libm::sqrtf(vigour)).max(0.0015);
        let tip_radius = (base_radius * if order == 4 { 0.12 } else { 0.19 }).max(0.0007);
        let dead = order == 2
            && builder.asset.recipe.damage > 0.0
            && rng.unit() < builder.asset.recipe.damage * 0.10;
        let id = builder.curve(
            attachment,
            order,
            dead,
            Curve {
                first,
                second,
                end,
                base_radius,
                tip_radius,
                segments: if order == 2 { 7 } else { 5 },
            },
        )?;
        if order < 4 && !dead {
            children(builder, space, id, order + 1, vigour)?;
        }
    }
    Ok(())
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
