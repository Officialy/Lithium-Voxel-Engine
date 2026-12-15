use super::tests::{config, field, linear_field};
use super::*;

struct Probe {
    identity: ConstraintIdentity,
    calls: usize,
    fail_on: Option<(usize, ConstraintFailure)>,
    change_identity_on: Option<usize>,
}

impl Probe {
    fn clear() -> Self {
        Self {
            identity: ConstraintIdentity([11, 22, 33, 44]),
            calls: 0,
            fail_on: None,
            change_identity_on: None,
        }
    }
}

impl CandidateConstraint for Probe {
    fn identity(&self) -> ConstraintIdentity {
        self.identity
    }

    fn classify(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure> {
        self.calls += 1;
        if self.change_identity_on == Some(self.calls) {
            self.identity.0[0] += 1;
        }
        if let Some((call, reason)) = self.fail_on
            && self.calls == call
        {
            return Err(reason);
        }
        AllClear.classify(segment)
    }
}

#[test]
fn all_clear_host_keeps_the_axial_reference_graph_field_and_random_stream() {
    let mut original = SequentialGrowth::new(field(9), config(9)).unwrap();
    let mut constrained =
        SequentialGrowth::new_with_neighborhood(field(9), config(9), CandidateNeighborhood::Axial6)
            .unwrap();
    let mut probe = Probe::clear();
    assert_eq!(
        original.run().unwrap(),
        constrained.run_constrained(&mut probe).unwrap()
    );
    assert_eq!(original.graph(), constrained.graph());
    assert_eq!(original.last_solve(), constrained.last_solve());
    assert_eq!(original.rng.0, constrained.rng.0);
    assert_eq!(
        original.candidate_capacity(),
        constrained.candidate_capacity()
    );
    assert!(probe.calls > 24);
    for z in 0..9 {
        for y in 0..9 {
            for x in 0..9 {
                assert_eq!(
                    original.field().potential_v([x, y, z]).unwrap(),
                    constrained.field().potential_v([x, y, z]).unwrap()
                );
            }
        }
    }
}

#[test]
fn unavailable_budget_and_unbound_material_refuse_the_entire_frontier_before_rng() {
    for failure in [
        ConstraintFailure::Unavailable,
        ConstraintFailure::BudgetExhausted,
        ConstraintFailure::UnboundMaterial,
    ] {
        let mut growth = SequentialGrowth::new(field(7), config(7)).unwrap();
        let before = growth.graph().clone();
        let rng_before = growth.rng.0;
        let mut probe = Probe {
            fail_on: Some((3, failure)),
            ..Probe::clear()
        };
        let stopped = growth.step_constrained(&mut probe).unwrap();
        assert!(
            matches!(stopped, GrowthStep::Stopped(GrowthStop::ConstraintRefused {
            reason, ..
        }) if reason == failure)
        );
        assert_eq!(probe.calls, 3);
        assert_eq!(growth.graph(), &before);
        assert_eq!(growth.rng.0, rng_before);
        assert!(growth.candidates.is_empty());
        assert_eq!(growth.step_constrained(&mut probe).unwrap(), stopped);
        assert_eq!(probe.calls, 3);
    }
}

#[test]
fn changing_host_identity_during_or_between_steps_refuses_without_new_randomness() {
    let mut during = SequentialGrowth::new(field(7), config(7)).unwrap();
    let mut probe = Probe {
        change_identity_on: Some(2),
        ..Probe::clear()
    };
    let rng_before = during.rng.0;
    assert!(matches!(
        during.step_constrained(&mut probe).unwrap(),
        GrowthStep::Stopped(GrowthStop::ConstraintRefused {
            reason: ConstraintFailure::IdentityChanged,
            ..
        })
    ));
    assert_eq!(during.graph().nodes().len(), 1);
    assert_eq!(during.rng.0, rng_before);

    let mut between = SequentialGrowth::new(field(7), config(7)).unwrap();
    let mut probe = Probe::clear();
    assert_eq!(
        between.step_constrained(&mut probe).unwrap(),
        GrowthStep::Added(NodeId(1))
    );
    let graph_before = between.graph().clone();
    let rng_before = between.rng.0;
    let calls_before = probe.calls;
    probe.identity.0[3] += 1;
    assert!(matches!(
        between.step_constrained(&mut probe).unwrap(),
        GrowthStep::Stopped(GrowthStop::ConstraintRefused {
            reason: ConstraintFailure::IdentityChanged,
            ..
        })
    ));
    assert_eq!(between.graph(), &graph_before);
    assert_eq!(between.rng.0, rng_before);
    assert_eq!(probe.calls, calls_before);
}

struct Surface {
    position_m: [f64; 3],
    voltage: f64,
}

impl CandidateConstraint for Surface {
    fn identity(&self) -> ConstraintIdentity {
        ConstraintIdentity([7, 8, 9, 10])
    }
    fn classify(
        &mut self,
        segment: &CandidateSegment,
    ) -> Result<SegmentDecision, ConstraintFailure> {
        Ok(if segment.attachment_potential_v.is_some() {
            SegmentDecision::Contact(AttachmentContact {
                position_m: self.position_m,
                potential_v: self.voltage,
                contact_id: 73,
            })
        } else {
            SegmentDecision::Clear
        })
    }
}

fn near_ground() -> (FieldGrid, GrowthConfig) {
    let mut settings = config(7);
    settings.seed_cell = [3, 1, 3];
    settings.max_nodes = 2;
    settings.threshold_v_per_m = 0.5;
    settings.attachment_cells = vec![[3, 0, 3]];
    (linear_field(7), settings)
}

#[test]
fn surface_contact_geometry_is_separate_from_the_prescribed_field_sample() {
    let (field, settings) = near_ground();
    let mut growth = SequentialGrowth::new(field, settings).unwrap();
    let mut surface = Surface {
        position_m: [3.0, 0.2, 3.0],
        voltage: 0.0,
    };
    assert!(matches!(
        growth.run_constrained(&mut surface).unwrap(),
        GrowthStop::Attached {
            node: NodeId(1),
            cell: [3, 0, 3],
            potential_v: 0.0
        }
    ));
    let receipt = growth.attachment().unwrap();
    assert_eq!(receipt.contact.contact_id, 73);
    assert_eq!(receipt.constraint_identity, surface.identity());
    assert_eq!(growth.graph().nodes()[1].position_m, [3.0, 0.2, 3.0]);
    assert_eq!(
        growth.field().position_m(receipt.cell).unwrap(),
        [3.0, 0.0, 3.0]
    );
    assert_eq!(
        growth.graph().distances_from(receipt.node).unwrap(),
        [0.8, 0.0]
    );
    assert_eq!(growth.last_solve_node_count(), Some(2));
    assert!(growth.last_solve().unwrap().converged);
}

#[test]
fn malformed_contact_geometry_and_voltage_are_refused_before_selection() {
    for (position_m, voltage) in [
        ([3.1, 0.2, 3.0], 0.0),  // not on segment
        ([3.0, -0.1, 3.0], 0.0), // beyond electrical target
        ([3.0, 1.0, 3.0], 0.0),  // zero physical edge
        ([3.0, 0.2, 3.0], 1.0),  // incompatible target voltage
        ([3.0, f64::NAN, 3.0], 0.0),
    ] {
        let (field, settings) = near_ground();
        let mut growth = SequentialGrowth::new(field, settings).unwrap();
        let rng_before = growth.rng.0;
        let mut surface = Surface {
            position_m,
            voltage,
        };
        assert!(matches!(
            growth.run_constrained(&mut surface).unwrap(),
            GrowthStop::ConstraintRefused {
                reason: ConstraintFailure::InvalidContact,
                ..
            }
        ));
        assert_eq!(growth.rng.0, rng_before);
        assert_eq!(growth.graph().nodes().len(), 1);
        assert!(growth.attachment().is_none());
    }
}

#[test]
fn accepted_contact_is_not_published_as_attached_when_final_field_cannot_converge() {
    let (mut field, mut settings) = near_ground();
    assert!(
        field
            .solve(SolveConfig {
                max_iterations: 3000,
                tolerance_v: 1e-12
            })
            .unwrap()
            .converged
    );
    settings.solve = SolveConfig {
        max_iterations: 0,
        tolerance_v: 1e-8,
    };
    let mut growth = SequentialGrowth::new(field, settings).unwrap();
    assert!(matches!(growth.run().unwrap(),
        GrowthStop::FieldNotConverged { iterations: 0, residual_v } if residual_v > 0.01));
    assert_eq!(growth.graph().nodes().len(), 2);
    assert_eq!(growth.attachment().unwrap().node, NodeId(1));
    assert_eq!(growth.last_solve_node_count(), Some(2));
    assert!(!growth.last_solve().unwrap().converged);
}
