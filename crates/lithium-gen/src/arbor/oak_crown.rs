//! A seeded proxy for unequal growing space around an oak.

use super::super::{Rng, horizontal};
use crate::arbor::{Habit, TreeRecipe};
use glam::Vec3;

pub(super) struct CrownSpace {
    restricted_direction: Vec3,
    restriction: f32,
    offset: Vec3,
    bottom: f32,
    top: f32,
    radius_squared: f32,
}

impl CrownSpace {
    pub(super) fn new(recipe: &TreeRecipe, rng: &mut Rng) -> Self {
        let restricted_direction = horizontal(rng.range(0.0, std::f32::consts::TAU));
        let restriction = match recipe.habit {
            Habit::Young => rng.range(0.08, 0.26),
            Habit::Woodland => rng.range(0.22, 0.52),
            Habit::OpenGrown | Habit::OldGrowth => rng.range(0.08, 0.34),
        };
        let offset = -restricted_direction * recipe.crown_width_m * rng.range(0.0, 0.045);
        let crown_height = recipe.height_m - recipe.crown_base_m;
        let radius = recipe.crown_width_m * 0.61;
        Self {
            restricted_direction,
            restriction,
            offset,
            bottom: (recipe.crown_base_m - crown_height * 0.10).max(0.25),
            top: recipe.height_m + crown_height * 0.035,
            radius_squared: radius * radius,
        }
    }

    pub(super) fn opportunity(&self, direction: Vec3) -> f32 {
        let facing = direction.dot(self.restricted_direction).max(0.0);
        1.0 - self.restriction * facing * facing
    }

    pub(super) fn offset(&self, fraction: f32) -> Vec3 {
        self.offset * fraction
    }

    /// This cylinder only decides admission. It never sets a shoot's length.
    pub(super) fn admits(&self, point: Vec3) -> bool {
        let delta = point - self.offset;
        point.y >= self.bottom
            && point.y <= self.top
            && delta.x * delta.x + delta.z * delta.z <= self.radius_squared
    }
}
