use super::*;

fn config(n: usize) -> FieldConfig {
    FieldConfig {
        dimensions: [n; 3],
        spacing_m: 1.0,
        origin_m: [0.0; 3],
        permittivity_f_per_m: 1.0,
        max_cells: 64 * 64 * 64,
    }
}

fn solve(grid: &mut FieldGrid) -> SolveReport {
    let report = grid
        .solve(SolveConfig {
            max_iterations: 30_000,
            tolerance_v: 1e-11,
        })
        .unwrap();
    assert!(report.converged, "{report:?}");
    report
}

fn prescribe_outer(grid: &mut FieldGrid, f: impl Fn(Cell) -> f64) {
    let [nx, ny, nz] = grid.dimensions();
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let cell = [x, y, z];
                if grid.is_outer(cell) {
                    grid.set_boundary(cell, Boundary::FixedPotential(f(cell)))
                        .unwrap();
                }
            }
        }
    }
}

#[test]
fn zero_field_is_already_converged_without_iterations() {
    let mut grid = FieldGrid::new(config(5)).unwrap();
    let report = grid
        .solve(SolveConfig {
            max_iterations: 0,
            tolerance_v: 1e-12,
        })
        .unwrap();
    assert_eq!(report.iterations, 0);
    assert!(report.converged);
    assert_eq!(report.residual_v, 0.0);
    assert_eq!(report.floating_potential_v, None);
    assert_eq!(report.floating_charge_c, None);
}

#[test]
fn linear_dirichlet_solution_is_recovered_in_three_dimensions() {
    let mut grid = FieldGrid::new(config(9)).unwrap();
    let potential = |[x, y, z]: Cell| 0.4 * x as f64 - 0.7 * y as f64 + 0.2 * z as f64 + 3.0;
    prescribe_outer(&mut grid, potential);
    solve(&mut grid);
    for z in 0..9 {
        for y in 0..9 {
            for x in 0..9 {
                assert!(
                    (grid.potential_v([x, y, z]).unwrap() - potential([x, y, z])).abs() < 3e-10
                );
            }
        }
    }
}

#[test]
fn poisson_source_sign_and_si_scale_match_single_node_solution() {
    for rho in [-3.0, 3.0] {
        let mut settings = config(3);
        settings.spacing_m = 2.0;
        settings.permittivity_f_per_m = 0.5;
        let mut grid = FieldGrid::new(settings).unwrap();
        grid.set_charge_density([1; 3], rho).unwrap();
        solve(&mut grid);
        let expected = rho * 4.0 / (6.0 * 0.5);
        assert!((grid.potential_v([1; 3]).unwrap() - expected).abs() < 1e-10);
    }
}

#[test]
fn fixed_internal_conductor_is_preserved() {
    let mut grid = FieldGrid::new(config(7)).unwrap();
    grid.set_boundary([3; 3], Boundary::FixedPotential(12.0))
        .unwrap();
    solve(&mut grid);
    assert_eq!(grid.potential_v([3; 3]).unwrap(), 12.0);
    assert!(grid.potential_v([3, 3, 2]).unwrap() > 0.0);
    assert!(grid.potential_v([3, 3, 2]).unwrap() < 12.0);
}

#[test]
fn neutral_floating_channel_is_equipotential_and_has_zero_net_charge() {
    let mut grid = FieldGrid::new(config(9)).unwrap();
    prescribe_outer(&mut grid, |[x, _, _]| x as f64 - 4.0);
    for x in 2..=6 {
        grid.set_boundary([x, 4, 4], Boundary::FloatingConductor)
            .unwrap();
    }
    let report = solve(&mut grid);
    assert!(report.floating_potential_v.unwrap().abs() < 1e-10);
    assert!(report.floating_charge_c.unwrap().abs() < 1e-10);
    for x in 2..=6 {
        assert_eq!(
            grid.potential_v([x, 4, 4]).unwrap(),
            report.floating_potential_v.unwrap()
        );
    }
    // Opposite channel ends polarize despite zero total charge.
    assert!(grid.potential_v([1, 4, 4]).unwrap() < 0.0);
    assert!(grid.potential_v([7, 4, 4]).unwrap() > 0.0);
}

#[test]
fn charged_single_node_matches_six_face_capacitance() {
    let mut settings = config(3);
    settings.spacing_m = 2.0;
    settings.permittivity_f_per_m = 0.5;
    let mut grid = FieldGrid::new(settings).unwrap();
    grid.set_boundary([1; 3], Boundary::FloatingConductor)
        .unwrap();
    grid.set_floating_charge_c(18.0).unwrap();
    let report = solve(&mut grid);
    assert_eq!(report.floating_potential_v, Some(3.0));
    assert_eq!(report.floating_charge_c, Some(18.0));
}

#[test]
fn floating_solution_matches_independent_dirichlet_superposition() {
    let mask = [[3, 3, 3], [3, 4, 3]];
    let ambient = |[x, y, _]: Cell| 0.3 * x as f64 - 0.1 * y as f64;
    let mut floating = FieldGrid::new(config(7)).unwrap();
    let mut zero_channel = FieldGrid::new(config(7)).unwrap();
    let mut unit_channel = FieldGrid::new(config(7)).unwrap();
    prescribe_outer(&mut floating, ambient);
    prescribe_outer(&mut zero_channel, ambient);
    floating.set_charge_density([2, 2, 2], 0.4).unwrap();
    zero_channel.set_charge_density([2, 2, 2], 0.4).unwrap();
    for &cell in &mask {
        floating
            .set_boundary(cell, Boundary::FloatingConductor)
            .unwrap();
        zero_channel
            .set_boundary(cell, Boundary::FixedPotential(0.0))
            .unwrap();
        unit_channel
            .set_boundary(cell, Boundary::FixedPotential(1.0))
            .unwrap();
    }
    let requested_charge = 0.7;
    floating.set_floating_charge_c(requested_charge).unwrap();
    let report = solve(&mut floating);
    solve(&mut zero_channel);
    solve(&mut unit_channel);

    // A separate pair of fixed-boundary solves gives phi=phi_0+V*psi.
    // Their surface fluxes determine V without using the floating update.
    let flux = |grid: &FieldGrid| {
        let mut total = 0.0;
        for &cell in &mask {
            let inside = grid.potential_v(cell).unwrap();
            for neighbor in grid.neighbors6(cell).unwrap() {
                if !mask.contains(&neighbor) {
                    total += inside - grid.potential_v(neighbor).unwrap();
                }
            }
        }
        total
    };
    let expected_v = (requested_charge - flux(&zero_channel)) / flux(&unit_channel);
    assert!((report.floating_potential_v.unwrap() - expected_v).abs() < 2e-9);
    assert!((report.floating_charge_c.unwrap() - requested_charge).abs() < 1e-10);
    for z in 0..7 {
        for y in 0..7 {
            for x in 0..7 {
                let cell = [x, y, z];
                let expected = zero_channel.potential_v(cell).unwrap()
                    + expected_v * unit_channel.potential_v(cell).unwrap();
                assert!((floating.potential_v(cell).unwrap() - expected).abs() < 2e-9);
            }
        }
    }
}

#[test]
fn insufficient_sweeps_report_nonconvergence_and_can_resume() {
    let mut grid = FieldGrid::new(config(9)).unwrap();
    prescribe_outer(&mut grid, |[x, _, _]| x as f64);
    let report = grid
        .solve(SolveConfig {
            max_iterations: 1,
            tolerance_v: 1e-12,
        })
        .unwrap();
    assert_eq!(report.iterations, 1);
    assert!(!report.converged);
    assert!(report.residual_v > 1e-12);
    assert!(solve(&mut grid).converged);
}

#[test]
fn charging_and_removing_a_floating_mask_updates_the_constraint_cache() {
    let mut grid = FieldGrid::new(config(5)).unwrap();
    grid.set_boundary([2; 3], Boundary::FloatingConductor)
        .unwrap();
    grid.set_floating_charge_c(1.0).unwrap();
    assert!(solve(&mut grid).floating_potential_v.unwrap() > 0.0);
    grid.set_boundary([2; 3], Boundary::FixedPotential(0.0))
        .unwrap();
    assert_eq!(
        grid.solve(SolveConfig {
            max_iterations: 10,
            tolerance_v: 1e-8
        }),
        Err(FieldError::MissingFloatingConductor)
    );
    grid.set_floating_charge_c(0.0).unwrap();
    assert_eq!(solve(&mut grid).floating_potential_v, None);
}

#[test]
fn grid_neighbors_positions_and_memory_are_bounded() {
    let mut settings = config(5);
    settings.origin_m = [-4.0, -3.0, -2.0];
    settings.spacing_m = 0.5;
    let grid = FieldGrid::new(settings).unwrap();
    assert_eq!(grid.position_m([2, 3, 4]).unwrap(), [-3.0, -1.5, 0.0]);
    assert_eq!(
        grid.neighbors6([2; 3]).unwrap().collect::<Vec<_>>(),
        vec![
            [1, 2, 2],
            [3, 2, 2],
            [2, 1, 2],
            [2, 3, 2],
            [2, 2, 1],
            [2, 2, 3]
        ]
    );
    assert_eq!(grid.neighbors6([0; 3]).unwrap().count(), 3);
    assert!(grid.allocated_bytes() >= 125 * (3 * size_of::<f64>() + size_of::<Boundary>()));
    assert!(grid.potential_v([5, 0, 0]).is_err());
}

#[test]
fn invalid_inputs_fail_without_unbounded_allocation_or_nan_state() {
    let mut invalid = config(3);
    invalid.max_cells = 26;
    assert!(matches!(
        FieldGrid::new(invalid),
        Err(FieldError::CellBudgetExceeded)
    ));
    invalid.dimensions = [usize::MAX; 3];
    assert!(matches!(
        FieldGrid::new(invalid),
        Err(FieldError::CellBudgetExceeded)
    ));
    invalid = config(3);
    invalid.spacing_m = f64::NAN;
    assert!(FieldGrid::new(invalid).is_err());
    invalid = config(3);
    invalid.permittivity_f_per_m = 0.0;
    assert!(FieldGrid::new(invalid).is_err());
    invalid = config(3);
    invalid.origin_m[0] = f64::INFINITY;
    assert!(FieldGrid::new(invalid).is_err());

    let mut grid = FieldGrid::new(config(3)).unwrap();
    assert!(grid.set_boundary([0; 3], Boundary::Free).is_err());
    assert!(
        grid.set_boundary([1; 3], Boundary::FixedPotential(f64::NAN))
            .is_err()
    );
    assert!(grid.set_charge_density([1; 3], f64::NAN).is_err());
    assert!(grid.set_floating_charge_c(f64::INFINITY).is_err());
    assert!(
        grid.solve(SolveConfig {
            max_iterations: 1,
            tolerance_v: 0.0
        })
        .is_err()
    );
    assert_eq!(grid.potential_v([1; 3]).unwrap(), 0.0);
}
