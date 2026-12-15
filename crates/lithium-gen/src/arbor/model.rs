//! Connected local branch graphs and explicit foliage ownership.

use std::collections::BTreeSet;

use glam::Vec3;

use super::{ARBOR_VERSION, TreeError, TreeRecipe};

/// An exact interpolation on one existing parent branch segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attachment {
    /// Stable branch ID, also its position in the graph's branch vector.
    pub branch_id: u32,
    /// Index of the segment's first point.
    pub segment: u32,
    /// Fraction from the first point to the second, inclusive [0, 1].
    pub t: f32,
}

/// One sample on a piecewise curved woody axis, in local metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BranchPoint {
    /// Position relative to the tree's base.
    pub position: Vec3,
    /// Outer woody radius in metres, including the bark shell.
    pub radius_m: f32,
}

/// A continuous axis attached to an earlier axis, or the root trunk.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    /// Stable insertion ID; parents always precede their children.
    pub id: u32,
    /// Parent attachment, absent only for the root trunk.
    pub parent: Option<Attachment>,
    /// Branching depth; zero denotes the root trunk.
    pub order: u8,
    /// Whether the axis is dead wood, independent of its presence.
    pub dead: bool,
    /// Centreline and radius samples, with at least two distinct points.
    pub points: Vec<BranchPoint>,
}

/// A retained growth site attached to a woody axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bud {
    /// Stable bud identity, independent of foliage density.
    pub id: u64,
    /// Ownership and position on the woody graph.
    pub attachment: Attachment,
    /// Unit outward growth direction.
    pub direction: Vec3,
}

/// What one foliage record represents physically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoliageKind {
    /// A single lobed broadleaf.
    OakLeaf,
    /// A needle-bearing shoot; needle dimensions are retained separately.
    RedwoodSpray,
}

/// An oriented leaf or spray whose base is attached to the branch graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foliage {
    /// Stable foliage identity within the asset.
    pub id: u64,
    /// The supporting branch and position.
    pub attachment: Attachment,
    /// Leaf versus needle-bearing spray semantics.
    pub kind: FoliageKind,
    /// Centre of the oriented envelope in local metres.
    pub centre: Vec3,
    /// Unit direction from the envelope's base to its tip.
    pub axis: Vec3,
    /// Unit width direction, perpendicular to the axis.
    pub side: Vec3,
    /// Envelope length in metres.
    pub length_m: f32,
    /// Envelope width in metres.
    pub width_m: f32,
    /// Physical individual leaf/needle length in metres.
    pub leaf_length_m: f32,
    /// Physical individual leaf/needle width in metres.
    pub leaf_width_m: f32,
    /// Stable appearance variant; this is not an engine material ID.
    pub shade: u8,
}

/// Standalone procedural asset. Validate after any manual graph mutation.
#[derive(Clone, Debug)]
pub struct TreeAsset {
    /// Inputs and persistent specimen identity.
    pub recipe: TreeRecipe,
    /// Connected, parent-before-child woody graph.
    pub branches: Vec<Branch>,
    /// Retained growth sites.
    pub buds: Vec<Bud>,
    /// Physically sized leaf and spray records.
    pub foliage: Vec<Foliage>,
}

impl TreeAsset {
    /// Position of a valid attachment, without silently clamping it.
    pub fn attachment_position(&self, attachment: Attachment) -> Option<Vec3> {
        if !attachment.t.is_finite() || !(0.0..=1.0).contains(&attachment.t) {
            return None;
        }
        let branch = self.branches.get(attachment.branch_id as usize)?;
        let segment = attachment.segment as usize;
        let a = branch.points.get(segment)?.position;
        let b = branch.points.get(segment.checked_add(1)?)?.position;
        Some(a + (b - a) * attachment.t)
    }

    /// Check finite geometry, rooted topology, unique IDs and foliage ownership.
    pub fn validate(&self) -> Result<(), TreeError> {
        self.recipe.validate()?;
        if self.branches.is_empty() {
            return Err(TreeError::InvalidGraph("missing root trunk"));
        }
        for (index, branch) in self.branches.iter().enumerate() {
            if branch.id as usize != index || branch.points.len() < 2 {
                return Err(TreeError::InvalidGraph("branch IDs or point count"));
            }
            for point in &branch.points {
                if !point.position.is_finite()
                    || point.position.abs().max_element() > 1_000.0
                    || !point.radius_m.is_finite()
                    || !(0.0001..=20.0).contains(&point.radius_m)
                {
                    return Err(TreeError::InvalidGraph(
                        "nonfinite or unbounded branch geometry",
                    ));
                }
            }
            if branch
                .points
                .windows(2)
                .any(|p| p[0].position.distance_squared(p[1].position) < 1e-12)
            {
                return Err(TreeError::InvalidGraph("zero-length branch segment"));
            }
            match branch.parent {
                None if index == 0 && branch.order == 0 => {}
                Some(parent) if (parent.branch_id as usize) < index => {
                    let position = self
                        .attachment_position(parent)
                        .ok_or(TreeError::InvalidGraph("invalid parent attachment"))?;
                    if position.distance_squared(branch.points[0].position) > 1e-8 {
                        return Err(TreeError::InvalidGraph("child branch is disconnected"));
                    }
                    if branch.order <= self.branches[parent.branch_id as usize].order {
                        return Err(TreeError::InvalidGraph("branch order must increase"));
                    }
                }
                _ => {
                    return Err(TreeError::InvalidGraph(
                        "parent must precede child; exactly one root",
                    ));
                }
            }
        }
        let mut bud_ids = BTreeSet::new();
        for bud in &self.buds {
            if !bud_ids.insert(bud.id)
                || self.attachment_position(bud.attachment).is_none()
                || !unit(bud.direction)
            {
                return Err(TreeError::InvalidGraph("invalid or duplicate bud"));
            }
        }
        let mut foliage_ids = BTreeSet::new();
        for leaf in &self.foliage {
            let attachment = self
                .attachment_position(leaf.attachment)
                .ok_or(TreeError::InvalidGraph("invalid foliage attachment"))?;
            if !foliage_ids.insert(leaf.id)
                || !leaf.centre.is_finite()
                || !unit(leaf.axis)
                || !unit(leaf.side)
                || leaf.axis.dot(leaf.side).abs() > 0.001
                || [
                    leaf.length_m,
                    leaf.width_m,
                    leaf.leaf_length_m,
                    leaf.leaf_width_m,
                ]
                .iter()
                .any(|v| !v.is_finite() || *v <= 0.0 || *v > 2.0)
                || leaf.width_m > leaf.length_m
                || leaf.leaf_width_m > leaf.leaf_length_m
            {
                return Err(TreeError::InvalidGraph(
                    "invalid foliage envelope or identity",
                ));
            }
            let base = leaf.centre - leaf.axis * (0.5 * leaf.length_m);
            if base.distance_squared(attachment) > 1e-6 {
                return Err(TreeError::InvalidGraph("foliage base is disconnected"));
            }
        }
        Ok(())
    }

    /// Bounds of the woody radii and foliage envelopes in local metres.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for branch in &self.branches {
            for point in &branch.points {
                let r = Vec3::splat(point.radius_m);
                lo = lo.min(point.position - r);
                hi = hi.max(point.position + r);
            }
        }
        for leaf in &self.foliage {
            let half = leaf.axis.abs() * (0.5 * leaf.length_m)
                + leaf.side.abs() * (0.5 * leaf.width_m)
                + Vec3::splat(0.005);
            lo = lo.min(leaf.centre - half);
            hi = hi.max(leaf.centre + half);
        }
        (lo, hi)
    }

    /// Deterministic non-cryptographic digest of woody structure and buds.
    pub fn skeleton_hash(&self) -> u64 {
        let mut hash = Digest::new();
        hash.word(ARBOR_VERSION as u64);
        hash.word(self.branches.len() as u64);
        for branch in &self.branches {
            hash.word(branch.id as u64);
            hash.word(branch.order as u64);
            hash.word(branch.dead as u64);
            match branch.parent {
                Some(parent) => {
                    hash.word(1);
                    hash.attachment(parent);
                }
                None => hash.word(0),
            }
            hash.word(branch.points.len() as u64);
            for point in &branch.points {
                hash.vector(point.position);
                hash.float(point.radius_m);
            }
        }
        hash.word(self.buds.len() as u64);
        for bud in &self.buds {
            hash.word(bud.id);
            hash.attachment(bud.attachment);
            hash.vector(bud.direction);
        }
        hash.0
    }

    /// Deterministic non-cryptographic digest of the graph and foliage geometry.
    pub fn stable_hash(&self) -> u64 {
        let mut hash = Digest::new();
        hash.word(self.skeleton_hash());
        hash.word(self.foliage.len() as u64);
        for leaf in &self.foliage {
            hash.word(leaf.id);
            hash.attachment(leaf.attachment);
            hash.word(match leaf.kind {
                FoliageKind::OakLeaf => 0,
                FoliageKind::RedwoodSpray => 1,
            });
            hash.vector(leaf.centre);
            hash.vector(leaf.axis);
            hash.vector(leaf.side);
            for value in [
                leaf.length_m,
                leaf.width_m,
                leaf.leaf_length_m,
                leaf.leaf_width_m,
            ] {
                hash.float(value);
            }
            hash.word(leaf.shade as u64);
        }
        hash.0
    }

    /// Owned geometry vector capacities, excluding allocator and recipe-string overhead.
    pub fn geometry_bytes(&self) -> usize {
        self.branches.capacity() * size_of::<Branch>()
            + self
                .branches
                .iter()
                .map(|b| b.points.capacity() * size_of::<BranchPoint>())
                .sum::<usize>()
            + self.buds.capacity() * size_of::<Bud>()
            + self.foliage.capacity() * size_of::<Foliage>()
    }
}

fn unit(value: Vec3) -> bool {
    value.is_finite() && (value.length_squared() - 1.0).abs() < 0.002
}

struct Digest(u64);

impl Digest {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn word(&mut self, word: u64) {
        for byte in word.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn float(&mut self, value: f32) {
        self.word(value.to_bits() as u64);
    }
    fn vector(&mut self, value: Vec3) {
        for v in value.to_array() {
            self.float(v);
        }
    }
    fn attachment(&mut self, value: Attachment) {
        self.word(value.branch_id as u64);
        self.word(value.segment as u64);
        self.float(value.t);
    }
}
