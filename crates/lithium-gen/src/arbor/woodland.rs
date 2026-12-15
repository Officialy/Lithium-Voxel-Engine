//! Bounded, position-keyed planting for offline mixed woodland studies.
//! A cell's candidate is compared with raw peers, never with a growing
//! list of accepted trees. This keeps a tile independent of query order.

use super::{
    ARBOR_VERSION, GenerationLimits, Habit, Planting, Species, TreeAsset, TreeCatalogue, TreeError,
    TreeRecipe, grow_in_stand,
};
use lithium_core::centimetres::{WORLD_LIMIT_CM, WorldVoxel};

const CELL: i64 = 400;
const MAX_SIDE: i64 = 12_800;
const MAX_WIDTH: i64 = 2400;
const TEMPLATES: [(Species, Habit); 6] = [
    (Species::PedunculateOak, Habit::Young),
    (Species::PedunculateOak, Habit::OpenGrown),
    (Species::PedunculateOak, Habit::Woodland),
    (Species::CoastRedwood, Habit::Young),
    (Species::CoastRedwood, Habit::Woodland),
    (Species::CoastRedwood, Habit::OldGrowth),
];

/// A deterministic planting field. The catalogue, master seed and signed
/// cell coordinate identify a recipe. No graph is kept by this object.
pub struct Woodland {
    seed: u64,
    templates: Vec<TreeRecipe>,
}

struct Candidate {
    x: i64,
    z: i64,
    rank: u64,
    spacing: i64,
    template: usize,
}

// SplitMix64 finalizer. Negative cell indices retain all their bits.
fn mix(x: u64) -> u64 {
    let x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn hash(seed: u64, x: i64, z: i64) -> u64 {
    mix(seed ^ mix((x as u64).wrapping_add(0x9e37_79b9_7f4a_7c15)) ^ mix(z as u64).rotate_left(29))
}

// Integer value noise, 0..=1023. Smoothstep within each lattice interval.
fn field(seed: u64, x: i64, z: i64, span: i64) -> i64 {
    let weight = |v: i64| {
        let t = v.rem_euclid(span) * 4096 / span;
        t * t * (12288 - 2 * t) / (4096 * 4096)
    };
    let (u, v) = (weight(x), weight(z));
    let (i, j) = (x.div_euclid(span), z.div_euclid(span));
    let lerp = |a, b, t| (a * (4096 - t) + b * t) / 4096;
    let at = |i, j| (hash(seed, i, j) >> 54) as i64;
    let row = |j| lerp(at(i, j), at(i + 1, j), u);
    lerp(row(j), row(j + 1), v)
}

impl Woodland {
    /// Bind one template per required species and habit, independent of their
    /// order in the input catalogue. The first matching recipe is selected.
    pub fn new(catalogue: &TreeCatalogue, seed: u64) -> Result<Self, TreeError> {
        if catalogue.version != ARBOR_VERSION || catalogue.specimens.len() > 10_000 {
            return Err(TreeError::InvalidRecipe("unsupported woodland catalogue"));
        }
        let mut templates = Vec::new();
        for (species, habit) in TEMPLATES {
            let recipe = catalogue
                .specimens
                .iter()
                .find(|r| r.species == species && r.habit == habit)
                .ok_or(TreeError::InvalidRecipe("missing woodland template"))?;
            recipe.validate()?;
            templates.push(recipe.clone());
        }
        Ok(Self { seed, templates })
    }

    /// Signed X centre of the winding trail at Z, both in centimetres.
    pub fn trail_x(&self, z: i64) -> i64 {
        (field(self.seed ^ 17, 0, z, 2630) - 512) * 3 / 2
            + (field(self.seed ^ 23, 0, z, 990) - 512) / 3
    }

    /// Trunk contact Y in centimetres for a terrain column. The caller
    /// supplies grass, surface layers and below-ground material.
    pub fn soil(&self, x: i64, z: i64) -> i64 {
        110 + field(self.seed ^ 75, x, z, 3750) / 4 + field(self.seed ^ 76, x, z, 850) / 16
    }

    fn candidate(&self, i: i64, j: i64) -> Option<Candidate> {
        let rank = hash(self.seed ^ 0xa45d, i, j);
        let offset = |s: u64| (mix(rank ^ s) % CELL as u64) as i64;
        let x = i * CELL + offset(1);
        let z = j * CELL + offset(2);
        let path = (x - self.trail_x(z)).abs();
        let cover = field(self.seed ^ 7, x, z, 2140);
        if path < 175 || cover < 184 || (mix(rank ^ 3) % 1024) as i64 > 339 + cover {
            return None;
        }
        let redwood = ((mix(rank ^ 4) % 1024) as i64) < field(self.seed ^ 8, x, z, 3070) * 3 / 4;
        let age = mix(rank ^ 5) % 100;
        let template = match (redwood, age) {
            (true, 0..=60) => 3,
            (true, 61..=94) => 4,
            (true, _) => 5,
            (false, 0..=47) => 0,
            (false, _) if cover < 406 || path < 430 => 1,
            (false, _) => 2,
        };
        let spacing = [390, 580, 490, 410, 540, 630][template];
        Some(Candidate {
            x,
            z,
            rank,
            spacing,
            template,
        })
    }

    fn survives(&self, c: &Candidate, i: i64, j: i64) -> bool {
        // Even the largest exclusion distance (630 cm) cannot bridge
        // the two complete 400 cm cells between indices three apart.
        for b in j - 2..=j + 2 {
            for a in i - 2..=i + 2 {
                if (i, j) == (a, b) {
                    continue;
                }
                if let Some(t) = self.candidate(a, b)
                    && (t.rank, a, b) < (c.rank, i, j)
                {
                    let dx = c.x - t.x;
                    let dz = c.z - t.z;
                    let radius = (c.spacing + t.spacing) / 2;
                    if dx * dx + dz * dz < radius * radius {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn planting(&self, c: Candidate) -> Result<Planting, TreeError> {
        let mut recipe = self.templates[c.template].clone();
        recipe.seed = mix(c.rank ^ recipe.seed);
        recipe.name = format!("wood_{:016x}", recipe.seed);
        let jitter = |s: u64| (mix(c.rank ^ s) >> 40) as f32 / 16_777_216.;
        let scale = [1.12, 0.78, 0.84, 0.92, 0.78, 0.78][c.template] * (0.75 + 0.5 * jitter(6));
        recipe.height_m = (recipe.height_m * scale).clamp(3., 150.);
        recipe.dbh_m = (recipe.dbh_m * scale * (0.9 + 0.2 * jitter(7)))
            .clamp(0.05, 12f32.min(recipe.height_m * 0.3));
        recipe.crown_base_m = (recipe.crown_base_m * scale).clamp(0.2, recipe.height_m * 0.94);
        recipe.crown_width_m = (recipe.crown_width_m * scale * (0.88 + 0.24 * jitter(8)))
            .clamp(1., MAX_WIDTH as f32 / 100.);
        recipe.validate()?;
        let base = WorldVoxel::new([c.x, self.soil(c.x, c.z), c.z])
            .map_err(|_| TreeError::InvalidRecipe("outside woodland"))?;
        Ok(Planting { recipe, base })
    }

    /// Query bases in a half-open XZ rectangle, ordered by Z cell then X
    /// cell. Each side must be 1..=12,800 cm. A two-cell thinning halo
    /// applies even across a tile edge. Crowns can extend beyond the query.
    pub fn sites(&self, min: [i64; 2], max: [i64; 2]) -> Result<Vec<Planting>, TreeError> {
        for k in 0..2 {
            if min[k] < -WORLD_LIMIT_CM
                || max[k] > WORLD_LIMIT_CM + 1
                || max[k] <= min[k]
                || max[k] - min[k] > MAX_SIDE
            {
                return Err(TreeError::Budget("woodland window"));
            }
        }
        let mut out = Vec::new();
        for j in min[1].div_euclid(CELL)..=(max[1] - 1).div_euclid(CELL) {
            for i in min[0].div_euclid(CELL)..=(max[0] - 1).div_euclid(CELL) {
                if let Some(c) = self.candidate(i, j)
                    && (min[0]..max[0]).contains(&c.x)
                    && (min[1]..max[1]).contains(&c.z)
                    && self.survives(&c, i, j)
                {
                    out.push(self.planting(c)?);
                }
            }
        }
        Ok(out)
    }

    /// Return the subject first and all possible competitors from the
    /// surrounding field. A one-centimetre pad covers floating-point ties.
    pub fn neighbours(&self, site: &Planting) -> Result<Vec<Planting>, TreeError> {
        site.recipe.validate()?;
        let [x, _, z] = site.base.cm();
        let reach = (site.recipe.crown_width_m * 50.) as i64 + MAX_WIDTH / 2 + 2;
        let mut result = vec![site.clone()];
        for other in self.sites(
            [x, z].map(|v| (v - reach).max(-WORLD_LIMIT_CM)),
            [x, z].map(|v| (v + reach + 1).min(WORLD_LIMIT_CM + 1)),
        )? {
            let [a, _, b] = other.base.cm();
            let (dx, dz) = (a - x, b - z);
            let r = ((other.recipe.crown_width_m + site.recipe.crown_width_m) * 50.) as i64 + 2;
            if (a, b) != (x, z) && dx * dx + dz * dz <= r * r {
                if result.len() >= 256 {
                    return Err(TreeError::Budget("stand neighbourhood"));
                }
                result.push(other);
            }
        }
        Ok(result)
    }

    /// Grow a single site with competition, including unloaded neighbours.
    pub fn grow(&self, site: &Planting, limits: GenerationLimits) -> Result<TreeAsset, TreeError> {
        grow_in_stand(&self.neighbours(site)?, 0, limits)
    }
}
