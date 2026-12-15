//! Host geometry admission without world, material-registry or engine dependencies.

use super::{Cell, NodeId};

/// Stable host binding of the snapshot, material registry and electrical profile.
///
/// The host chooses the four words and must change at least one whenever any
/// authoritative input changes. A single growth event cannot switch identities.
/// The all-zero value is reserved by convention for the unvalidated laboratory.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ConstraintIdentity(pub [u64; 4]);

/// A driven, electrically admitted candidate in the event-local metre frame.
///
/// Classification must cover the entire straight segment, including diagonal
/// intersections and the endpoint. Testing endpoint occupancy alone is not a
/// valid implementation. Unknown space and exhausted query work are refusals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandidateSegment {
    /// Integer-centimetre world anchor shared by both local positions.
    pub anchor_cm: [i64; 3],
    /// Existing physical graph node from which the candidate grows.
    pub parent: NodeId,
    /// Electrical sample belonging to the parent node.
    pub from_cell: Cell,
    /// Proposed electrical sample; distinct from an accepted contact position.
    pub to_cell: Cell,
    /// Accepted parent position in local metres.
    pub from_m: [f64; 3],
    /// Proposed field-sample position in local metres.
    pub to_m: [f64; 3],
    /// Prescribed target voltage, only for an explicitly admitted attachment cell.
    pub attachment_potential_v: Option<f64>,
}

/// Host-validated physical terminal point on an admitted electrical target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttachmentContact {
    /// First accepted surface contact on the candidate segment, in local metres.
    pub position_m: [f64; 3],
    /// Surface voltage; must equal the admitted field target's voltage.
    pub potential_v: f64,
    /// Host receipt retaining exact voxel cell, intersection faces and geometry.
    pub contact_id: u64,
}

/// Accepted geometry and its independent electrical-grid association.
///
/// A receipt can exist after an unconverged post-contact solve. Only an
/// `Attached` stopping reason authorizes publication of the return pulse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcceptedAttachment {
    /// Physical terminal graph node; return-current origin after convergence.
    pub node: NodeId,
    /// Prescribed-potential field cell used by the discrete electrical solve.
    pub cell: Cell,
    /// Immutable host state under which the contact was admitted.
    pub constraint_identity: ConstraintIdentity,
    /// Exact host receipt and surface position used by the graph.
    pub contact: AttachmentContact,
}

/// Known geometric result for one candidate; uncertainty is returned as an error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SegmentDecision {
    /// Entire segment is known clear; valid only for a free-air field candidate.
    Clear,
    /// Known obstruction makes this candidate physically inadmissible.
    Blocked,
    /// First physical contact agrees with an explicitly admitted field target.
    Contact(AttachmentContact),
}

/// Reasons to refuse the entire frontier before selection or graph mutation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ConstraintFailure {
    /// At least part of a candidate traverses unavailable world data.
    #[error("candidate geometry is unavailable")]
    Unavailable,
    /// A host's bounded segment-query or retained-contact capacity is exhausted.
    #[error("candidate geometry budget is exhausted")]
    BudgetExhausted,
    /// A touched material lacks an explicit electrical interpretation.
    #[error("candidate material has no electrical binding")]
    UnboundMaterial,
    /// Snapshot, registry or profile identity changed during this event.
    #[error("candidate constraint identity changed")]
    IdentityChanged,
    /// A contact does not lie on its segment or match an admitted voltage target.
    #[error("candidate contact does not match its admitted electrical target")]
    InvalidContact,
}

/// Bounded host interface for admitting whole physical candidate segments.
///
/// Implementations must enforce explicit work and contact-storage limits. Every
/// positively driven, electrically admissible frontier candidate is classified
/// before the RNG draw. An error refuses the whole step: unknown candidates are
/// never silently removed from the probability distribution. Returned contact
/// IDs must remain valid for the event's lifetime under the supplied identity.
pub trait CandidateConstraint {
    /// Identity of immutable geometry and material/electrical inputs.
    fn identity(&self) -> ConstraintIdentity;

    /// Classify the complete segment within the host's explicit query budget.
    fn classify(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure>;
}

/// Legacy laboratory admission: clear air and synthetic field-centre contacts.
///
/// This adapter provides no voxel validation. Its axial path preserves the
/// original candidate order, weights and RNG draws exactly.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllClear;

impl CandidateConstraint for AllClear {
    fn identity(&self) -> ConstraintIdentity {
        ConstraintIdentity::default()
    }

    fn classify(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure> {
        Ok(match segment.attachment_potential_v {
            Some(potential_v) => SegmentDecision::Contact(AttachmentContact {
                position_m: segment.to_m,
                potential_v,
                contact_id: 0,
            }),
            None => SegmentDecision::Clear,
        })
    }
}

pub(super) fn validate_contact(
    segment: &CandidateSegment,
    contact: AttachmentContact,
) -> Result<(), ConstraintFailure> {
    if segment.attachment_potential_v != Some(contact.potential_v)
        || !contact.potential_v.is_finite()
        || contact.position_m.iter().any(|v| !v.is_finite())
    {
        return Err(ConstraintFailure::InvalidContact);
    }
    let delta: [f64; 3] = std::array::from_fn(|i| segment.to_m[i] - segment.from_m[i]);
    let length = delta[0].hypot(delta[1]).hypot(delta[2]);
    if !length.is_finite() || length <= 0.0 {
        return Err(ConstraintFailure::InvalidContact);
    }
    let direction = delta.map(|v| v / length);
    let offset: [f64; 3] = std::array::from_fn(|i| contact.position_m[i] - segment.from_m[i]);
    let along: f64 = (0..3).map(|i| offset[i] * direction[i]).sum();
    let tolerance = 64.0 * f64::EPSILON * length.max(1.0);
    if !along.is_finite()
        || along <= 0.0
        || along > length + tolerance
        || (0..3).any(|i| (offset[i] - along * direction[i]).abs() > tolerance)
    {
        return Err(ConstraintFailure::InvalidContact);
    }
    Ok(())
}
