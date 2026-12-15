//! Validated physical recipes for standalone tree assets.

use serde::{Deserialize, Serialize};

use super::{ARBOR_VERSION, TreeError};

/// Botanical architecture family, separate from the legacy terrain species.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Species {
    /// English/pedunculate oak, Quercus robur.
    PedunculateOak,
    /// Coast redwood, Sequoia sempervirens.
    CoastRedwood,
}

/// Structural growth setting; this is not an estimate of calendar age.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Habit {
    /// A smaller tree with a comparatively continuous crown.
    Young,
    /// Broad lateral opportunity around an isolated tree.
    OpenGrown,
    /// Restricted lateral opportunity and an elevated live crown.
    Woodland,
    /// A large tree with optional structural damage and replacement growth.
    OldGrowth,
}

/// Physical inputs for one reproducible tree, independent of output spacing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeRecipe {
    /// Stable human-readable asset name; not a filesystem path.
    pub name: String,
    /// Botanical architecture to generate.
    pub species: Species,
    /// Growth setting used by the architecture rules.
    pub habit: Habit,
    /// Master seed; separate streams govern structure and foliage.
    #[serde(with = "seed_value")]
    pub seed: u64,
    /// Target total structural height in metres.
    pub height_m: f32,
    /// Target stem diameter at 1.3 m above the base, in metres.
    pub dbh_m: f32,
    /// Target crown width in metres; measured output is reported separately.
    pub crown_width_m: f32,
    /// Target start of the main live crown above the base, in metres.
    pub crown_base_m: f32,
    /// Individual leaf or needle length in metres, not spray length.
    pub leaf_length_m: f32,
    /// Individual leaf or needle width in metres, not spray width.
    pub leaf_width_m: f32,
    /// Foliage quantity multiplier; zero keeps the identical bare skeleton.
    pub foliage_density: f32,
    /// Structural damage control in [0, 1], not a measured biological age.
    pub damage: f32,
}

impl TreeRecipe {
    /// Reject nonfinite dimensions and inconsistent geometry before allocation.
    pub fn validate(&self) -> Result<(), TreeError> {
        let dimensions = [
            self.height_m,
            self.dbh_m,
            self.crown_width_m,
            self.crown_base_m,
            self.leaf_length_m,
            self.leaf_width_m,
            self.foliage_density,
            self.damage,
        ];
        if dimensions.iter().any(|v| !v.is_finite()) {
            return Err(TreeError::InvalidRecipe("all dimensions must be finite"));
        }
        if self.name.is_empty() || self.name.len() > 128 || self.name.chars().any(char::is_control)
        {
            return Err(TreeError::InvalidRecipe(
                "name must contain 1–128 non-control bytes",
            ));
        }
        if !(3.0..=150.0).contains(&self.height_m)
            || !(0.05..=12.0).contains(&self.dbh_m)
            || self.dbh_m >= self.height_m / 3.0
        {
            return Err(TreeError::InvalidRecipe(
                "height or DBH outside supported range",
            ));
        }
        if !(1.0..=100.0).contains(&self.crown_width_m)
            || self.crown_base_m < 0.2
            || self.crown_base_m >= self.height_m * 0.95
        {
            return Err(TreeError::InvalidRecipe("invalid crown dimensions"));
        }
        if !(0.002..=0.5).contains(&self.leaf_length_m)
            || !(0.0005..=0.25).contains(&self.leaf_width_m)
            || self.leaf_width_m > self.leaf_length_m
        {
            return Err(TreeError::InvalidRecipe("invalid physical leaf dimensions"));
        }
        if !(0.0..=3.0).contains(&self.foliage_density) || !(0.0..=1.0).contains(&self.damage) {
            return Err(TreeError::InvalidRecipe(
                "foliage density or damage outside range",
            ));
        }
        Ok(())
    }
}

/// Admission limits for one graph; exceeding a limit returns an error.
#[derive(Clone, Copy, Debug)]
pub struct GenerationLimits {
    /// Maximum number of branch records.
    pub max_branches: usize,
    /// Maximum number of centreline/radius points across all branches.
    pub max_points: usize,
    /// Maximum number of retained bud records.
    pub max_buds: usize,
    /// Maximum number of leaf or spray records.
    pub max_foliage: usize,
}

impl Default for GenerationLimits {
    fn default() -> Self {
        Self {
            max_branches: 25_000,
            max_points: 200_000,
            max_buds: 25_000,
            max_foliage: 500_000,
        }
    }
}

/// Versioned TOML list of specimen recipes, supplied by a content author.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeCatalogue {
    /// Generator interpretation required by these recipes.
    pub version: u32,
    /// Specimens in their stable output order.
    #[serde(rename = "specimen")]
    pub specimens: Vec<TreeRecipe>,
}

impl TreeCatalogue {
    /// Parse a bounded catalogue and validate every recipe and unique name.
    pub fn from_toml(text: &str) -> Result<Self, TreeError> {
        if text.len() > 16 * 1024 * 1024 {
            return Err(TreeError::Budget("catalogue input exceeds 16 MiB"));
        }
        let parsed: Self = toml::from_str(text).map_err(|e| TreeError::Catalogue(e.to_string()))?;
        if parsed.version != ARBOR_VERSION {
            return Err(TreeError::InvalidRecipe("unsupported arbor version"));
        }
        if parsed.specimens.is_empty() || parsed.specimens.len() > 10_000 {
            return Err(TreeError::InvalidRecipe(
                "catalogue must contain 1–10,000 specimens",
            ));
        }
        let mut names = std::collections::BTreeSet::new();
        for recipe in &parsed.specimens {
            recipe.validate()?;
            if !names.insert(&recipe.name) {
                return Err(TreeError::InvalidRecipe("duplicate specimen name"));
            }
        }
        Ok(parsed)
    }

    /// Expand templates in round-robin order into a bounded recipe catalogue.
    ///
    /// Height, DBH and crown dimensions vary together. These are authoring
    /// distributions, not biological allometry. No graph or voxel is allocated.
    pub fn variants(&self, count: usize, master_seed: u64) -> Result<Self, TreeError> {
        if self.version != ARBOR_VERSION || self.specimens.is_empty() {
            return Err(TreeError::InvalidRecipe(
                "unsupported or empty template catalogue",
            ));
        }
        if !(1..=10_000).contains(&count) {
            return Err(TreeError::Budget("variant count must be 1–10,000"));
        }
        for template in &self.specimens {
            template.validate()?;
        }
        let mut specimens = Vec::with_capacity(count);
        for index in 0..count {
            let template = &self.specimens[index % self.specimens.len()];
            let seed = mix(master_seed ^ template.seed ^ mix(index as u64));
            let value = |salt| ((mix(seed ^ salt) >> 40) as u32) as f32 / 16_777_216.0;
            let mut recipe = template.clone();
            recipe.name = format!("variant_{index:05}");
            recipe.seed = seed;
            recipe.height_m = (template.height_m * (0.85 + 0.3 * value(1))).clamp(3.0, 150.0);
            let scale = recipe.height_m / template.height_m;
            recipe.dbh_m = (template.dbh_m * scale * (0.9 + 0.2 * value(2)))
                .clamp(0.05, 12.0_f32.min(recipe.height_m * 0.3));
            recipe.crown_width_m =
                (template.crown_width_m * scale * (0.9 + 0.2 * value(3))).clamp(1.0, 100.0);
            recipe.crown_base_m = (template.crown_base_m * scale * (0.95 + 0.1 * value(4)))
                .clamp(0.2, recipe.height_m * 0.94);
            recipe.foliage_density =
                (template.foliage_density * (0.85 + 0.3 * value(5))).clamp(0.0, 3.0);
            recipe.validate()?;
            specimens.push(recipe);
        }
        Ok(Self {
            version: ARBOR_VERSION,
            specimens,
        })
    }
}

fn mix(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

mod seed_value {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("0x{value:016x}"))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value {
            Integer(u64),
            Text(String),
        }
        match Value::deserialize(deserializer)? {
            Value::Integer(value) => Ok(value),
            Value::Text(text) => {
                let value = if let Some(hex) = text.strip_prefix("0x") {
                    u64::from_str_radix(hex, 16)
                } else {
                    text.parse()
                };
                value.map_err(serde::de::Error::custom)
            }
        }
    }
}
