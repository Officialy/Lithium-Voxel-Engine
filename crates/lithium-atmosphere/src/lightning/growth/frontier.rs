use super::constraints::validate_contact;
use super::{
    Boundary, Candidate, CandidateConstraint, CandidateSegment, ConstraintFailure, GrowthError,
    GrowthStop, LeaderPolarity, SegmentDecision, SequentialGrowth, cell_index,
};

impl SequentialGrowth {
    pub(super) fn collect_frontier(
        &mut self,
        constraint: &mut impl CandidateConstraint,
    ) -> Result<Option<GrowthStop>, GrowthError> {
        self.candidates.clear();
        self.last_constraint_queries = 0;
        let dimensions = self.field.dimensions();
        let mut boundary_limited = false;
        let mut geometry_blocked = false;
        for node in self.graph.nodes() {
            let cell = self.cells[node.id.index()];
            let potential = self.field.potential_v(cell)?;
            for (next, length_in_cells) in self.neighborhood.neighbors(cell, dimensions) {
                let next_index = cell_index(next, dimensions);
                if self.occupied[next_index].is_some() {
                    continue;
                }
                // A target touches exactly one owned cell in this mode's
                // neighbourhood. This forbids hidden diagonal mergers too and
                // bounds distinct candidates by the field's cell count.
                let adjacent = self
                    .neighborhood
                    .neighbors(next, dimensions)
                    .filter(|&(n, _)| self.occupied[cell_index(n, dimensions)].is_some())
                    .count();
                if adjacent != 1 {
                    continue;
                }
                for polarity in [LeaderPolarity::Positive, LeaderPolarity::Negative] {
                    if !self.allows_polarity(node.polarity, polarity) {
                        continue;
                    }
                    let length_m = self.field.spacing_m() * length_in_cells;
                    let drive = polarity.sign() * (potential - self.field.potential_v(next)?)
                        / length_m
                        - self.config.threshold_v_per_m;
                    if !drive.is_finite() {
                        return Err(GrowthError::NonFiniteWeight);
                    }
                    if drive <= 0.0 {
                        continue;
                    }
                    let attachment_potential_v = match self.field.boundary(next)? {
                        Boundary::Free => None,
                        Boundary::FixedPotential(v) if self.attachment[next_index] => Some(v),
                        Boundary::FixedPotential(_) => {
                            boundary_limited = true;
                            continue;
                        }
                        Boundary::FloatingConductor => continue,
                    };
                    let log_weight = self.config.exponent
                        * (drive.ln() - self.config.reference_field_v_per_m.ln());
                    if !log_weight.is_finite() {
                        return Err(GrowthError::NonFiniteWeight);
                    }
                    let segment = CandidateSegment {
                        anchor_cm: self.config.anchor_cm,
                        parent: node.id,
                        from_cell: cell,
                        to_cell: next,
                        from_m: node.position_m,
                        to_m: self.field.position_m(next)?,
                        attachment_potential_v,
                    };
                    self.last_constraint_queries += 1;
                    let decision = constraint.classify(&segment);
                    let decision = if Some(constraint.identity()) != self.constraint_identity {
                        Err(ConstraintFailure::IdentityChanged)
                    } else {
                        decision
                    };
                    let admitted = match decision {
                        Ok(SegmentDecision::Clear) if attachment_potential_v.is_none() => Ok(None),
                        Ok(SegmentDecision::Clear) => Err(ConstraintFailure::InvalidContact),
                        Ok(SegmentDecision::Blocked) => {
                            geometry_blocked = true;
                            continue;
                        }
                        Ok(SegmentDecision::Contact(contact)) => {
                            validate_contact(&segment, contact).map(|()| Some(contact))
                        }
                        Err(reason) => Err(reason),
                    };
                    let contact = match admitted {
                        Ok(contact) => contact,
                        Err(reason) => {
                            self.candidates.clear();
                            return Ok(Some(GrowthStop::ConstraintRefused {
                                reason,
                                parent: node.id,
                                cell: next,
                            }));
                        }
                    };
                    // The unique-parent guard and signed drive above prove
                    // this bound. Keep a refusal if that invariant ever changes.
                    if self.candidates.len() == self.candidates.capacity() {
                        self.candidates.clear();
                        return Ok(Some(GrowthStop::ConstraintRefused {
                            reason: ConstraintFailure::BudgetExhausted,
                            parent: node.id,
                            cell: next,
                        }));
                    }
                    self.candidates.push(Candidate {
                        cell: next,
                        parent: node.id,
                        polarity,
                        log_weight,
                        contact,
                    });
                }
            }
        }
        Ok(self.candidates.is_empty().then_some(if geometry_blocked {
            GrowthStop::GeometryBlocked
        } else if boundary_limited {
            GrowthStop::BoundaryLimited
        } else {
            GrowthStop::Stalled
        }))
    }
}
