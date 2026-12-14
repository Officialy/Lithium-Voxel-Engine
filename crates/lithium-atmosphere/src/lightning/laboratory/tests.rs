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
