//! Bounded architectural tree construction, independent of voxel resolution.

use glam::Vec3;

use super::{
    Attachment, Branch, BranchPoint, Bud, GenerationLimits, Species, TreeAsset, TreeError,
    TreeRecipe,
};
use crate::math::{cos, sin};

#[path = "foliage.rs"]
mod foliage;
#[path = "growth_oak.rs"]
mod oak;
#[path = "growth_redwood.rs"]
mod redwood;

const STRUCTURE_STREAM: u64 = 0x7363_6166_666f_6c64;
const FOLIAGE_STREAM: u64 = 0x666f_6c69_6167_6521;

/// Generate a connected, physically sized oak or coast-redwood asset.
///
/// This architectural model uses keyed stochastic branches and shoots; it is
/// not a light competition or physiological growth simulation. All admission
/// limits are checked before the corresponding append. A refused generation
/// returns no partial asset. Foliage density does not affect wood or buds.
pub fn generate(recipe: &TreeRecipe, limits: GenerationLimits) -> Result<TreeAsset, TreeError> {
    grow_with(recipe, limits, &[])
}

pub(super) fn grow_with(
    recipe: &TreeRecipe,
    limits: GenerationLimits,
    neighbours: &[super::stand::Crown],
) -> Result<TreeAsset, TreeError> {
    recipe.validate()?;
    let mut builder = Builder {
        asset: TreeAsset {
            recipe: recipe.clone(),
            branches: Vec::new(),
            buds: Vec::new(),
            foliage: Vec::new(),
        },
        limits,
        points: 0,
    };
    match recipe.species {
        Species::PedunculateOak => oak::grow(&mut builder)?,
        Species::CoastRedwood => redwood::grow(&mut builder)?,
    }
    // Append root forks after crown construction so their number cannot
    // perturb the keyed canopy streams. No buds on below-ground tips.
    let roots: Vec<_> = builder
        .asset
        .branches
        .iter()
        .filter(|b| b.order == 1 && b.points[0].position == Vec3::ZERO)
        .map(|b| b.id)
        .collect();
    for id in roots {
        let mut rng = builder.rng(0x666f_726b_0000 | u64::from(id));
        for sign in [-1., 1.] {
            let (parent, start, tangent) = builder.sample(id, rng.range(0.50, 0.84))?;
            let side = Vec3::Y.cross(tangent);
            let length = recipe.dbh_m * rng.range(0.38, 0.82);
            let end = start.position + (tangent * 0.7 + side * sign * 0.65) * length;
            let end = Vec3::new(end.x, -0.30 * length, end.z);
            builder.append(
                Some(parent),
                2,
                false,
                vec![
                    BranchPoint {
                        position: start.position,
                        radius_m: start.radius_m * 0.58,
                    },
                    BranchPoint {
                        position: start.position.lerp(end, 0.47) + side * length * 0.11,
                        radius_m: start.radius_m * 0.34,
                    },
                    BranchPoint {
                        position: end,
                        radius_m: 0.003,
                    },
                ],
                false,
            )?;
        }
    }
    if !neighbours.is_empty() {
        super::stand::compete(&mut builder.asset, neighbours)?;
    }
    foliage::populate(&mut builder)?;
    builder.asset.validate()?;
    Ok(builder.asset)
}

struct Builder {
    asset: TreeAsset,
    limits: GenerationLimits,
    points: usize,
}

impl Builder {
    fn rng(&self, identity: u64) -> Rng {
        Rng::new(self.asset.recipe.seed ^ mix(identity) ^ STRUCTURE_STREAM)
    }

    fn append(
        &mut self,
        parent: Option<Attachment>,
        order: u8,
        dead: bool,
        points: Vec<BranchPoint>,
        keep_bud: bool,
    ) -> Result<u32, TreeError> {
        if self.asset.branches.len() >= self.limits.max_branches {
            return Err(TreeError::Budget("branch records"));
        }
        let next_points = self
            .points
            .checked_add(points.len())
            .ok_or(TreeError::Budget("centreline points"))?;
        if next_points > self.limits.max_points {
            return Err(TreeError::Budget("centreline points"));
        }
        if keep_bud && self.asset.buds.len() >= self.limits.max_buds {
            return Err(TreeError::Budget("bud records"));
        }
        let id = u32::try_from(self.asset.branches.len())
            .map_err(|_| TreeError::Budget("branch identity"))?;
        if points.len() < 2 {
            return Err(TreeError::InvalidGraph("generated branch has no segment"));
        }
        if keep_bud {
            let segment = points.len() - 2;
            let direction =
                (points[segment + 1].position - points[segment].position).normalize_or(Vec3::Y);
            self.asset.buds.push(Bud {
                id: u64::from(id),
                attachment: Attachment {
                    branch_id: id,
                    segment: segment as u32,
                    t: 1.0,
                },
                direction,
            });
        }
        self.points = next_points;
        self.asset.branches.push(Branch {
            id,
            parent,
            order,
            dead,
            points,
        });
        Ok(id)
    }

    /// Sample by polyline segment parameter; the returned attachment and root
    /// use exactly the same interpolation as the public graph query.
    fn sample(
        &self,
        branch_id: u32,
        fraction: f32,
    ) -> Result<(Attachment, BranchPoint, Vec3), TreeError> {
        let branch = self
            .asset
            .branches
            .get(branch_id as usize)
            .ok_or(TreeError::InvalidGraph("missing generated parent"))?;
        let scaled = fraction.clamp(0.0, 1.0) * (branch.points.len() - 1) as f32;
        let segment = (scaled as usize).min(branch.points.len() - 2);
        let t = scaled - segment as f32;
        let a = branch.points[segment];
        let b = branch.points[segment + 1];
        Ok((
            Attachment {
                branch_id,
                segment: segment as u32,
                t,
            },
            BranchPoint {
                position: a.position + (b.position - a.position) * t,
                radius_m: a.radius_m + (b.radius_m - a.radius_m) * t,
            },
            (b.position - a.position).normalize_or(Vec3::Y),
        ))
    }

    fn curve(
        &mut self,
        parent: Attachment,
        order: u8,
        dead: bool,
        curve: Curve,
    ) -> Result<u32, TreeError> {
        let start = self
            .asset
            .attachment_position(parent)
            .ok_or(TreeError::InvalidGraph(
                "missing generated curve attachment",
            ))?;
        let mut points = Vec::with_capacity(curve.segments + 1);
        for step in 0..=curve.segments {
            let t = step as f32 / curve.segments as f32;
            let u = 1.0 - t;
            let position = start * (u * u * u)
                + curve.first * (3.0 * u * u * t)
                + curve.second * (3.0 * u * t * t)
                + curve.end * (t * t * t);
            let radius_m =
                curve.tip_radius + (curve.base_radius - curve.tip_radius) * libm::powf(u, 1.12);
            let radius_m = if curve.base_radius > 0.023 {
                let u2 = u * u;
                let u4 = u2 * u2;
                let u8 = u4 * u4;
                radius_m * (1.0 + 0.24 * (u8 * u4))
            } else {
                radius_m
            };
            points.push(BranchPoint {
                position,
                radius_m: radius_m.max(0.0005),
            });
        }
        self.append(Some(parent), order, dead, points, !dead)
    }
}

struct Curve {
    first: Vec3,
    second: Vec3,
    end: Vec3,
    base_radius: f32,
    tip_radius: f32,
    segments: usize,
}

/// Separate per-axis streams make foliage edits unable to rearrange wood.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        ((mix(self.0) >> 40) as u32) as f32 * (1.0 / 16_777_216.0)
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    fn count(&mut self, low: usize, high: usize) -> usize {
        low + ((high - low + 1) as f32 * self.unit()) as usize
    }
}

fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn horizontal(angle: f32) -> Vec3 {
    Vec3::new(cos(angle), 0.0, sin(angle))
}

fn perpendicular(direction: Vec3) -> Vec3 {
    let axis = if direction.y.abs() < 0.9 {
        Vec3::Y
    } else {
        Vec3::X
    };
    direction.cross(axis).normalize_or(Vec3::Z)
}

fn rotate(vector: Vec3, axis: Vec3, angle: f32) -> Vec3 {
    let c = cos(angle);
    let s = sin(angle);
    vector * c + axis.cross(vector) * s + axis * axis.dot(vector) * (1.0 - c)
}

/// Root flare is a short set of connected tapered buttress axes. It does not
/// attempt to simulate the underground root network.
fn buttresses(builder: &mut Builder, strength: f32) -> Result<(), TreeError> {
    let mut rng = builder.rng(0x6275_7474_7265_7373);
    let dbh = builder.asset.recipe.dbh_m;
    let count = rng.count(5, 8);
    let angle = rng.unit() * std::f32::consts::TAU;
    for i in 0..count {
        let (parent, start, _) = builder.sample(0, 0.0)?;
        let outward = horizontal(
            angle + i as f32 * std::f32::consts::TAU / count as f32 + rng.range(-0.18, 0.18),
        );
        let reach = dbh * strength * rng.range(0.7, 1.15);
        let end = outward * reach + Vec3::Y * 0.015;
        let radius = (dbh * rng.range(0.16, 0.29)).max(0.025);
        builder.curve(
            parent,
            1,
            false,
            Curve {
                first: start.position
                    + outward * (reach * 0.12)
                    + Vec3::Y * (dbh * rng.range(0.15, 0.45)),
                second: outward * (reach * 0.62) + Vec3::Y * (dbh * 0.08),
                end,
                base_radius: radius,
                tip_radius: (radius * 0.08).max(0.003),
                segments: 6,
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arbor::Habit;

    fn recipe(species: Species) -> TreeRecipe {
        TreeRecipe {
            name: "fixture".into(),
            species,
            habit: Habit::Young,
            seed: 101,
            height_m: 8.0,
            dbh_m: 0.25,
            crown_width_m: 6.0,
            crown_base_m: 2.0,
            leaf_length_m: 0.10,
            leaf_width_m: 0.06,
            foliage_density: 0.25,
            damage: 0.0,
        }
    }

    #[test]
    fn foliage_density_preserves_wood_and_buds() {
        let mut inputs = recipe(Species::PedunculateOak);
        let leafy = generate(&inputs, GenerationLimits::default()).unwrap();
        inputs.foliage_density = 0.0;
        let bare = generate(&inputs, GenerationLimits::default()).unwrap();
        assert_eq!(leafy.skeleton_hash(), bare.skeleton_hash());
        assert!(!leafy.foliage.is_empty());
        assert!(bare.foliage.is_empty());
    }

    #[test]
    fn seeds_change_geometry_and_repeated_generation_is_exact() {
        let mut inputs = recipe(Species::PedunculateOak);
        let first = generate(&inputs, GenerationLimits::default()).unwrap();
        let repeat = generate(&inputs, GenerationLimits::default()).unwrap();
        assert_eq!(first.stable_hash(), repeat.stable_hash());
        inputs.seed += 1;
        let different = generate(&inputs, GenerationLimits::default()).unwrap();
        assert_ne!(first.skeleton_hash(), different.skeleton_hash());
    }

    #[test]
    fn generation_refuses_each_exhausted_output_budget() {
        let inputs = recipe(Species::PedunculateOak);
        for limits in [
            GenerationLimits {
                max_branches: 1,
                ..Default::default()
            },
            GenerationLimits {
                max_points: 1,
                ..Default::default()
            },
            GenerationLimits {
                max_buds: 0,
                ..Default::default()
            },
            GenerationLimits {
                max_foliage: 0,
                ..Default::default()
            },
        ] {
            assert!(matches!(
                generate(&inputs, limits),
                Err(TreeError::Budget(_))
            ));
        }
    }

    #[test]
    fn fractional_stem_height_keeps_the_terminal_fork_attached() {
        let inputs = TreeRecipe {
            name: "fractional_stem".into(),
            species: Species::PedunculateOak,
            habit: Habit::Young,
            seed: 0xfdcc_7f2d_f2b8_6398,
            height_m: 8.217_092,
            dbh_m: 0.267_382_98,
            crown_width_m: 6.310_845_4,
            crown_base_m: 1.555_626_9,
            leaf_length_m: 0.1,
            leaf_width_m: 0.055,
            foliage_density: 1.131_191_5,
            damage: 0.0,
        };
        let asset = generate(&inputs, GenerationLimits::default()).unwrap();
        let stem_height = inputs.crown_base_m + (inputs.height_m - inputs.crown_base_m) * 0.36;
        assert_eq!(
            asset.branches[0].points.last().unwrap().position.y,
            stem_height
        );
        let terminal_fork = asset
            .branches
            .iter()
            .rfind(|branch| branch.parent.is_some_and(|parent| parent.branch_id == 0))
            .unwrap();
        assert_eq!(
            terminal_fork.points[0].position,
            asset.branches[0].points.last().unwrap().position
        );
    }

    #[test]
    fn oak_forks_and_redwood_keeps_a_tall_central_axis() {
        let oak = generate(
            &recipe(Species::PedunculateOak),
            GenerationLimits::default(),
        )
        .unwrap();
        let mut inputs = recipe(Species::CoastRedwood);
        inputs.leaf_length_m = 0.02;
        inputs.leaf_width_m = 0.002;
        let redwood = generate(&inputs, GenerationLimits::default()).unwrap();
        let oak_height = oak.branches[0].points.last().unwrap().position.y;
        let redwood_height = redwood.branches[0].points.last().unwrap().position.y;
        assert!(oak_height < inputs.height_m * 0.75);
        assert!((redwood_height - inputs.height_m).abs() < 0.001);
        assert!(oak.branches.iter().any(|b| b.order >= 4));
        assert!(
            redwood
                .foliage
                .iter()
                .all(|f| f.kind == super::super::FoliageKind::RedwoodSpray)
        );
    }
}
