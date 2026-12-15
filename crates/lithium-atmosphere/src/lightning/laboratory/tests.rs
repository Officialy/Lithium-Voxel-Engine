use super::*;

#[test]
fn geometry_scale_keeps_the_voltage_problem_and_timestamps() {
    let full = DipoleDischarge::generate(DipoleConfig {
        max_nodes: 12,
        ..DipoleConfig::default()
    })
    .unwrap();
    let small = DipoleDischarge::generate(DipoleConfig {
        max_nodes: 12,
        ..DipoleConfig::centimetre(7)
    })
    .unwrap();
    // Equal voltage solutions retain their residual and iteration count, while
    // face capacitance (and therefore the remaining charge) scales with length.
    let scaled_report = SolveReport {
        floating_charge_c: full.final_field().floating_charge_c.map(|q| q / 128.0),
        ..full.final_field()
    };
    assert_eq!(scaled_report, small.final_field());
    assert_eq!(full.graph().nodes().len(), small.graph().nodes().len());
    for (a, b) in full.graph().nodes().iter().zip(small.graph().nodes()) {
        assert_eq!(a.parent, b.parent);
        assert_eq!(a.birth_time_us, b.birth_time_us);
        assert_eq!(a.polarity, b.polarity);
        assert_eq!(a.position_m[0] / 128.0, b.position_m[0]);
        assert_eq!((a.position_m[1] - 300.0) / 128.0 + 0.5, b.position_m[1]);
        assert_eq!(a.position_m[2] / 128.0, b.position_m[2]);
    }
    assert_eq!(
        full.pulse(30_000.0).unwrap().onset_time_us,
        small.pulse(30_000.0).unwrap().onset_time_us
    );
    assert_eq!(full.growth().last_solve_node_count(), Some(12));
}

#[test]
fn explicit_all_clear_axial_dipole_matches_the_legacy_factory() {
    let config = DipoleConfig {
        max_nodes: 12,
        ..DipoleConfig::centimetre(7)
    };
    let original = DipoleDischarge::generate(config).unwrap();
    let explicit =
        DipoleDischarge::generate_constrained(config, CandidateNeighborhood::Axial6, &mut AllClear)
            .unwrap();
    assert_eq!(original.graph(), explicit.graph());
    assert_eq!(original.stop(), explicit.stop());
    assert_eq!(original.final_field(), explicit.final_field());
    assert_eq!(original.latest_birth_us(), explicit.latest_birth_us());
    assert_eq!(original.branch_points(), explicit.branch_points());
}

struct RefusedGeometry(ConstraintFailure);

impl CandidateConstraint for RefusedGeometry {
    fn identity(&self) -> crate::lightning::growth::ConstraintIdentity {
        crate::lightning::growth::ConstraintIdentity([1; 4])
    }
    fn classify(
        &mut self,
        _: &crate::lightning::growth::CandidateSegment,
    ) -> Result<crate::lightning::growth::SegmentDecision, ConstraintFailure> {
        Err(self.0)
    }
}

#[test]
fn constrained_dipole_factory_never_publishes_unknown_or_underbudget_geometry() {
    for reason in [
        ConstraintFailure::Unavailable,
        ConstraintFailure::BudgetExhausted,
        ConstraintFailure::UnboundMaterial,
    ] {
        let result = DipoleDischarge::generate_constrained(
            DipoleConfig {
                max_nodes: 12,
                ..DipoleConfig::centimetre(7)
            },
            CandidateNeighborhood::Cubic26,
            &mut RefusedGeometry(reason),
        );
        assert!(
            matches!(result, Err(LaboratoryError::ConstraintRefused { reason: actual, .. }) if actual == reason)
        );
    }
}

#[test]
fn invalid_work_and_scale_are_refused_before_growth() {
    for max_nodes in [0, DIPOLE_MAX_NODES + 1] {
        assert!(matches!(
            DipoleDischarge::generate(DipoleConfig {
                max_nodes,
                ..DipoleConfig::default()
            }),
            Err(LaboratoryError::InvalidConfig(_))
        ));
    }
    for spacing_m in [0.0, -1.0, f64::INFINITY, f64::NAN, f64::MIN_POSITIVE] {
        assert!(
            DipoleDischarge::generate(DipoleConfig {
                spacing_m,
                ..DipoleConfig::default()
            })
            .is_err()
        );
    }
}

struct GroundPlane;

impl crate::lightning::growth::CandidateConstraint for GroundPlane {
    fn identity(&self) -> crate::lightning::growth::ConstraintIdentity {
        crate::lightning::growth::ConstraintIdentity([19, 12, 7, 1])
    }

    fn classify(
        &mut self,
        segment: &crate::lightning::growth::CandidateSegment,
    ) -> Result<
        crate::lightning::growth::SegmentDecision,
        crate::lightning::growth::ConstraintFailure,
    > {
        use crate::lightning::growth::{AttachmentContact, SegmentDecision};
        if let Some(potential_v) = segment.attachment_potential_v {
            let t = (0.12 - segment.from_m[1]) / (segment.to_m[1] - segment.from_m[1]);
            let position_m = std::array::from_fn(|axis| {
                segment.from_m[axis] + t * (segment.to_m[axis] - segment.from_m[axis])
            });
            Ok(SegmentDecision::Contact(AttachmentContact {
                position_m,
                potential_v,
                contact_id: 12,
            }))
        } else {
            Ok(SegmentDecision::Clear)
        }
    }
}

#[test]
fn grounded_fixture_publishes_a_converged_surface_node_and_attachment_root_pulse() {
    let discharge =
        GroundedDischarge::generate(GroundedConfig::centimetre(7), &mut GroundPlane).unwrap();
    let receipt = discharge.attachment();
    let contact_node = discharge.graph().node(receipt.node).unwrap();
    assert_eq!(contact_node.position_m, receipt.contact.position_m);
    assert!((contact_node.position_m[1] - 0.12).abs() < 1e-15);
    assert_eq!(
        discharge.growth().field().position_m(receipt.cell).unwrap()[1],
        0.10
    );
    assert_eq!(discharge.pulse(30_000.0).unwrap().origin, receipt.node);
    assert_eq!(
        discharge.graph().distances_from(receipt.node).unwrap()[receipt.node.index()],
        0.0
    );
    assert!(discharge.final_field().converged);
    assert_eq!(
        discharge.growth().last_solve_node_count(),
        Some(discharge.graph().nodes().len())
    );
    assert!(discharge.branch_points() > 0);
    assert!(
        discharge
            .graph()
            .nodes()
            .iter()
            .skip(1)
            .any(|node| discharge.graph().edge_length_m(node.id).unwrap() > 0.3125 + 1e-12)
    );
}
