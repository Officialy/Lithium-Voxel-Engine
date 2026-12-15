//! Neighbour-aware growth and repeatable branch removals on graph v3.
use super::{GenerationLimits, TreeAsset, TreeError, TreeRecipe, grow};
use glam::Vec3;
use lithium_core::centimetres::WorldVoxel;
use serde::{Deserialize, Serialize};

/// Base position in world centimetres and a recipe before competition.
#[derive(Clone, Debug)]
pub struct Planting {
    /// Soil contact for the trunk.
    pub base: WorldVoxel,
    /// Original recipe, shared with the isolated generator.
    pub recipe: TreeRecipe,
}

pub(super) struct Crown {
    axis: Vec3,
    distance: f32,
    top: f32,
    radius: f32,
    bottom: f32,
}

/// Generate one site using immutable neighbouring crowns. Input order and
/// global translation leave the local geometry unchanged. Bound the candidate
/// list spatially before calling this function for a larger forest.
pub fn grow_in_stand(
    sites: &[Planting],
    index: usize,
    limits: GenerationLimits,
) -> Result<TreeAsset, TreeError> {
    if sites.len() > 256 {
        return Err(TreeError::Budget("stand neighbourhood"));
    }
    let site = sites
        .get(index)
        .ok_or(TreeError::InvalidRecipe("missing planting"))?;
    site.recipe.validate()?;
    let mut crowns = vec![];
    let mut bases = std::collections::BTreeSet::new();
    for (i, other) in sites.iter().enumerate() {
        other.recipe.validate()?;
        let [x, y, z] = other.base.cm();
        if !bases.insert((x, z)) {
            return Err(TreeError::InvalidRecipe("duplicate planting"));
        }
        if i == index {
            continue;
        }
        let [a, b, c] = site.base.cm();
        let horizontal = Vec3::new((x - a) as f32, 0., (z - c) as f32) * 0.01;
        let distance = horizontal.length();
        let radius = other.recipe.crown_width_m * 0.5;
        let offset = (y - b) as f32 * 0.01;
        if distance < radius + site.recipe.crown_width_m * 0.5
            && offset + other.recipe.height_m > site.recipe.crown_base_m
        {
            crowns.push(Crown {
                axis: horizontal / distance,
                distance,
                top: offset + other.recipe.height_m,
                radius,
                bottom: offset + other.recipe.crown_base_m,
            });
        }
    }
    grow::grow_with(&site.recipe, limits, &crowns)
}

pub(super) fn compete(asset: &mut TreeAsset, crowns: &[Crown]) -> Result<(), TreeError> {
    // Use maximum pressure instead of summing in insertion order. Work from
    // the unmodified endpoints. Children reattach to the deformed parent.
    let reach = asset.recipe.crown_width_m * 0.5;
    let mut roots = vec![false; asset.branches.len()];
    for i in 1..asset.branches.len() {
        let parent = asset.branches[i]
            .parent
            .ok_or(TreeError::InvalidGraph("missing stand parent"))?;
        let start = asset
            .attachment_position(parent)
            .ok_or(TreeError::InvalidGraph("invalid stand parent"))?;
        let branch = &mut asset.branches[i];
        roots[i] = roots[parent.branch_id as usize]
            || (parent.branch_id == 0 && branch.points[0].position.y == 0.);
        if roots[i] {
            continue;
        }
        let origin = branch.points[0].position;
        let end = branch
            .points
            .last()
            .ok_or(TreeError::InvalidGraph("missing tip"))?
            .position;
        let dir = Vec3::new(end.x, 0., end.z).normalize_or_zero();
        let mut pressure = 0f32;
        for c in crowns {
            let toward = dir.dot(c.axis).max(0.);
            let overlap = ((reach + c.radius - c.distance) / (reach * 0.85)).clamp(0., 1.);
            let above = ((c.top - end.y) / (c.top - c.bottom).max(1.) * 1.8).clamp(0., 1.);
            let shade = if end.y < c.bottom { 0.72 } else { 1.0 };
            pressure = pressure.max(toward * toward * overlap * above * shade);
        }
        if pressure == 0. && start == origin {
            continue;
        }
        let scale = 1. - 0.55 * pressure;
        for p in &mut branch.points {
            let d = p.position - origin;
            p.position = start
                + Vec3::new(
                    d.x * scale,
                    d.y + pressure * 0.12 * Vec3::new(d.x, 0., d.z).length(),
                    d.z * scale,
                );
        }
        if pressure > 0.63 && branch.order >= 3 {
            branch.dead = true;
        }
    }
    // Suppressed terminal wood remains as dead twigs without live descendants.
    for i in 1..asset.branches.len() {
        if let Some(parent) = asset.branches[i].parent
            && asset.branches[parent.branch_id as usize].dead
        {
            asset.branches[i].dead = true;
        }
    }
    asset.buds.retain_mut(|bud| {
        let branch = &asset.branches[bud.attachment.branch_id as usize];
        let p = &branch.points;
        bud.direction = (p[p.len() - 1].position - p[p.len() - 2].position).normalize_or(Vec3::Y);
        !branch.dead
    });
    Ok(())
}

/// Persist only original branch IDs and the original complete geometry digest.
/// Apply all cuts in one replay, never to an already reindexed graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchCuts {
    /// Lowercase hexadecimal asset hash before any cuts.
    pub original: String,
    /// Non-root branches to remove with all descendants.
    pub branches: Vec<u32>,
}
impl BranchCuts {
    /// Reject stale or invalid cuts before changing a private copy.
    pub fn replay(&self, source: &TreeAsset) -> Result<TreeAsset, TreeError> {
        source.validate()?;
        if self.original != format!("{:016x}", source.stable_hash())
            || self.branches.len() > source.branches.len()
        {
            return Err(TreeError::InvalidGraph("stale or oversized branch edit"));
        }
        let mut removed = vec![false; source.branches.len()];
        for &id in &self.branches {
            if id == 0 || id as usize >= removed.len() || removed[id as usize] {
                return Err(TreeError::InvalidGraph("invalid cut"));
            }
            removed[id as usize] = true;
        }
        let mut out = source.clone();
        let mut remap = vec![0u32; removed.len()];
        let mut next = 0;
        out.branches.retain_mut(|b| {
            let i = b.id as usize;
            if let Some(a) = &mut b.parent {
                if removed[a.branch_id as usize] {
                    removed[i] = true;
                }
                a.branch_id = remap[a.branch_id as usize];
            }
            if removed[i] {
                return false;
            }
            b.id = next;
            remap[i] = next;
            next += 1;
            true
        });
        let keep = |a: &mut super::Attachment| {
            let i = a.branch_id as usize;
            a.branch_id = remap[i];
            !removed[i]
        };
        out.foliage.retain_mut(|l| keep(&mut l.attachment));
        out.buds.retain_mut(|b| keep(&mut b.attachment));
        out.validate()?;
        Ok(out)
    }
}
