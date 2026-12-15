//! Engine-side electrical admission for CPU leader growth against exact voxels.
//!
//! Electrical material semantics are authored separately from acoustic loss.
//! The immutable snapshot is traced before candidate selection; unknown regions,
//! missing profiles and work exhaustion refuse a step instead of inventing air.
//! A contact receipt retains exact cell/entry-face authority separately from the
//! field-grid target used to impose the prescribed conductor voltage.

#[cfg(test)]
mod tests;

use lithium_atmosphere::lightning::growth::{
    AttachmentContact, CandidateConstraint, CandidateSegment, ConstraintFailure,
    ConstraintIdentity, SegmentDecision,
};
use lithium_core::{
    centimetres::WorldVoxel,
    cm_ray::{ExactRay, RayOrigin},
    cm_store::RegistryKey,
    cm_tree::{Query, TreeSnapshot},
};
use std::sync::atomic::{AtomicU64, Ordering};

static PROFILE_ID: AtomicU64 = AtomicU64::new(1);

/// Explicit electrical role; no conductivity is inferred from colour or sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ElectricalMaterial {
    /// Impenetrable geometry for this air-channel growth model.
    Insulator,
    /// Conductive target held at this prescribed potential in volts.
    Grounded {
        /// Authored conductor potential, also required at the candidate field node.
        potential_v: f64,
    },
}

/// Registry-bound fixed-size material profile. Air is implicit; other IDs bind explicitly.
pub struct ElectricalProfile {
    registry: RegistryKey,
    owner: u64,
    revision: u64,
    materials: [Option<ElectricalMaterial>; 256],
}

/// Invalid profile or candidate-adapter admission.
#[derive(Debug, thiserror::Error)]
pub enum ElectricalError {
    /// Invalid finite value, ownership, registry, identity or budget.
    #[error("electrical adapter admission failed: {0}")]
    Admission(&'static str),
    /// Bounded receipt reservation failed.
    #[error("electrical contact receipt allocation failed")]
    Allocation,
}

impl ElectricalProfile {
    /// Create an immutable-owner identity; its registry is never subsequently changed.
    pub fn new(registry: RegistryKey) -> Result<Self, ElectricalError> {
        let mut owner = PROFILE_ID.load(Ordering::Relaxed);
        loop {
            let next = owner
                .checked_add(1)
                .ok_or(ElectricalError::Admission("profile identity exhausted"))?;
            match PROFILE_ID.compare_exchange_weak(
                owner,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(current) => owner = current,
            }
        }
        Ok(Self {
            registry,
            owner,
            revision: 0,
            materials: [None; 256],
        })
    }

    /// Bind a non-air material. Revision changes only after validated mutation.
    pub fn set(&mut self, material: u8, role: ElectricalMaterial) -> Result<(), ElectricalError> {
        if material == 0
            || matches!(role, ElectricalMaterial::Grounded { potential_v } if !potential_v.is_finite())
        {
            return Err(ElectricalError::Admission(
                "air role or non-finite conductor potential",
            ));
        }
        if self.materials[usize::from(material)] != Some(role) {
            let next = self
                .revision
                .checked_add(1)
                .ok_or(ElectricalError::Admission("profile revision exhausted"))?;
            self.materials[usize::from(material)] = Some(role);
            self.revision = next;
        }
        Ok(())
    }
}

/// Hard work/receipt limits for a complete prepared discharge.
#[derive(Clone, Copy, Debug)]
pub struct ElectricalBudget {
    /// Maximum candidate classifications; every query reserves its entire allowance.
    pub segments: usize,
    /// Total conservative tree-probe allowance across classifications.
    pub total_probes: usize,
    /// Per-segment exact ray traversal cap.
    pub probes_per_segment: usize,
    /// Maximum distinct retained contacts, reserved before growth.
    pub contacts: usize,
}

impl Default for ElectricalBudget {
    fn default() -> Self {
        Self {
            segments: 262_144,
            total_probes: 134_217_728,
            probes_per_segment: 512,
            contacts: 256,
        }
    }
}

/// Retained geometry authority for an admitted fixed-potential field target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoxelAttachment {
    /// Stable index used by the growth graph's contact receipt.
    pub contact_id: u64,
    /// Exact intersected one-centimetre voxel.
    pub cell_cm: [i64; 3],
    /// Exact entry-face axes; edge/corner entries may set multiple components.
    pub entry_faces: [i8; 3],
    /// Bound material role.
    pub material: u8,
    /// Event-local surface position; the selected face component is exact.
    pub position_m: [f64; 3],
    /// Prescribed conductor potential in volts.
    pub potential_v: f64,
}

/// Immutable snapshot/profile query owner plus bounded preparation counters.
pub struct ElectricalConstraint<'a> {
    snapshot: &'a TreeSnapshot,
    profile: &'a ElectricalProfile,
    identity: ConstraintIdentity,
    budget: ElectricalBudget,
    segments: usize,
    probes: usize,
    contacts: Vec<VoxelAttachment>,
}

impl<'a> ElectricalConstraint<'a> {
    /// Bind an explicit scene identity, exact snapshot and independent electrical table.
    pub fn new(
        scene_id: u64,
        snapshot: &'a TreeSnapshot,
        profile: &'a ElectricalProfile,
        budget: ElectricalBudget,
    ) -> Result<Self, ElectricalError> {
        if scene_id == 0
            || snapshot.registry() != profile.registry
            || budget.segments == 0
            || budget.probes_per_segment == 0
            || budget.contacts == 0
            || budget.contacts > 4096
            || budget.probes_per_segment > 65_536
            || budget.segments > 1_048_576
        {
            return Err(ElectricalError::Admission(
                "scene/profile binding or bounded query limits",
            ));
        }
        let mut contacts = Vec::new();
        contacts
            .try_reserve_exact(budget.contacts)
            .map_err(|_| ElectricalError::Allocation)?;
        Ok(Self {
            snapshot,
            profile,
            identity: ConstraintIdentity([
                scene_id,
                snapshot.revision(),
                profile.owner,
                profile.revision,
            ]),
            budget,
            segments: 0,
            probes: 0,
            contacts,
        })
    }

    /// Exact contact associated with a selected growth receipt.
    pub fn contact(&self, id: u64) -> Option<&VoxelAttachment> {
        usize::try_from(id).ok().and_then(|i| self.contacts.get(i))
    }
    /// Actual candidate classifications and conservatively reserved tree probes.
    pub fn work(&self) -> (usize, usize) {
        (self.segments, self.probes)
    }

    fn classify_voxels(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure> {
        let next = self
            .probes
            .checked_add(self.budget.probes_per_segment)
            .ok_or(ConstraintFailure::BudgetExhausted)?;
        if self.segments >= self.budget.segments || next > self.budget.total_probes {
            return Err(ConstraintFailure::BudgetExhausted);
        }
        self.segments += 1;
        self.probes = next;
        let from = origin(segment.anchor_cm, segment.from_m)?;
        // Validate the endpoint too: world exits must never look like an open candidate.
        let to = origin(segment.anchor_cm, segment.to_m)?;
        let displacement = std::array::from_fn(|i| (segment.to_m[i] - segment.from_m[i]) * 100.0);
        let ray =
            ExactRay::segment(from, displacement).map_err(|_| ConstraintFailure::InvalidContact)?;
        // The bounded point lookup can visit at most one root, every tree level
        // and a leaf. Reserve it separately from the half-open segment walk.
        let endpoint_work = lithium_core::cm_scale::REGION_DEPTH as usize + 3;
        let allowance = self
            .budget
            .probes_per_segment
            .checked_sub(endpoint_work)
            .ok_or(ConstraintFailure::BudgetExhausted)?;
        let hit = match self.snapshot.raycast(&ray, allowance) {
            Query::Ready(None) => {
                return match self.snapshot.voxel(to.cell()) {
                    Query::Ready(0) => Ok(if segment.attachment_potential_v.is_some() {
                        SegmentDecision::Blocked
                    } else {
                        SegmentDecision::Clear
                    }),
                    Query::Ready(id) => {
                        self.profile.materials[usize::from(id)]
                            .ok_or(ConstraintFailure::UnboundMaterial)?;
                        Ok(SegmentDecision::Blocked)
                    }
                    Query::Pending(_) => Err(ConstraintFailure::Unavailable),
                    Query::BudgetExceeded => Err(ConstraintFailure::BudgetExhausted),
                };
            }
            Query::Ready(Some(hit)) => hit,
            Query::Pending(_) => return Err(ConstraintFailure::Unavailable),
            Query::BudgetExceeded => return Err(ConstraintFailure::BudgetExhausted),
        };
        let role = self.profile.materials[usize::from(hit.material)]
            .ok_or(ConstraintFailure::UnboundMaterial)?;
        let ElectricalMaterial::Grounded { potential_v } = role else {
            return Ok(SegmentDecision::Blocked);
        };
        // A voxel conductor without a matching admitted electrical target is a
        // blocker. This reference does not silently assign new boundary voltages.
        if segment.attachment_potential_v != Some(potential_v) {
            return Ok(SegmentDecision::Blocked);
        }
        let faces = hit
            .faces
            .ok_or(ConstraintFailure::InvalidContact)?
            .normals();
        let axis = faces
            .iter()
            .position(|&n| n != 0)
            .ok_or(ConstraintFailure::InvalidContact)?;
        let plane = hit.cell.cm()[axis] + i64::from(faces[axis] > 0);
        let local_plane_cm = plane
            .checked_sub(segment.anchor_cm[axis])
            .ok_or(ConstraintFailure::InvalidContact)? as f64;
        let t = (local_plane_cm - segment.from_m[axis] * 100.0) / displacement[axis];
        if !t.is_finite() || !(0.0..1.0).contains(&t) {
            return Err(ConstraintFailure::InvalidContact);
        }
        let mut position_m =
            std::array::from_fn(|i| segment.from_m[i] + (segment.to_m[i] - segment.from_m[i]) * t);
        for i in 0..3 {
            if faces[i] != 0 {
                let plane = hit.cell.cm()[i] + i64::from(faces[i] > 0);
                position_m[i] = plane
                    .checked_sub(segment.anchor_cm[i])
                    .ok_or(ConstraintFailure::InvalidContact)?
                    as f64
                    / 100.0;
            }
        }
        let mut receipt = VoxelAttachment {
            contact_id: 0,
            cell_cm: hit.cell.cm(),
            entry_faces: faces,
            material: hit.material,
            position_m,
            potential_v,
        };
        let id = self.contacts.iter().position(|old| {
            old.cell_cm == receipt.cell_cm
                && old.entry_faces == receipt.entry_faces
                && old.position_m == receipt.position_m
                && old.potential_v == receipt.potential_v
        });
        let id = if let Some(id) = id {
            id
        } else {
            if self.contacts.len() >= self.budget.contacts {
                return Err(ConstraintFailure::BudgetExhausted);
            }
            receipt.contact_id = self.contacts.len() as u64;
            self.contacts.push(receipt);
            self.contacts.len() - 1
        };
        Ok(SegmentDecision::Contact(AttachmentContact {
            position_m,
            potential_v,
            contact_id: id as u64,
        }))
    }
}

impl CandidateConstraint for ElectricalConstraint<'_> {
    fn identity(&self) -> ConstraintIdentity {
        self.identity
    }
    fn classify(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure> {
        self.classify_voxels(segment)
    }
}

fn origin(anchor: [i64; 3], local_m: [f64; 3]) -> Result<RayOrigin, ConstraintFailure> {
    let cm = local_m.map(|v| v * 100.0);
    if cm.iter().any(|v| !v.is_finite() || v.abs() > 1_000_000.0) {
        return Err(ConstraintFailure::InvalidContact);
    }
    let integer = cm.map(|v| v.floor() as i64);
    let mut cell = [0; 3];
    for i in 0..3 {
        cell[i] = anchor[i]
            .checked_add(integer[i])
            .ok_or(ConstraintFailure::InvalidContact)?;
    }
    let cell = WorldVoxel::new(cell).map_err(|_| ConstraintFailure::Unavailable)?;
    RayOrigin::new(cell, std::array::from_fn(|i| cm[i] - integer[i] as f64))
        .map_err(|_| ConstraintFailure::InvalidContact)
}
