use super::*;
use lithium_atmosphere::lightning::field::{Boundary, FieldConfig, FieldGrid, SolveConfig};

#[path = "../../examples/support/cm_software.rs"]
mod software;

fn plate(floating: bool) -> FieldGrid {
    let mut field = FieldGrid::new(FieldConfig {
        dimensions: [9; 3],
        spacing_m: 0.25,
        origin_m: [0.0; 3],
        permittivity_f_per_m: 8.854_187_812_8e-12,
        max_cells: 729,
    })
    .unwrap();
    for z in 0..9 {
        for y in 0..9 {
            for x in 0..9 {
                if [x, y, z].iter().any(|&n| n == 0 || n == 8) {
                    field
                        .set_boundary([x, y, z], Boundary::FixedPotential(y as f64 * 125.0))
                        .unwrap();
                }
            }
        }
    }
    if floating {
        for x in 3..=5 {
            field
                .set_boundary([x, 4, 4], Boundary::FloatingConductor)
                .unwrap();
        }
        field.set_floating_charge_c(2.5e-9).unwrap();
        field.set_charge_density([4, 2, 4], -1.0e-9).unwrap();
    }
    field
}

#[test]
fn field_admission_and_original_equation_oracle() {
    let field = plate(false);
    assert!(
        PreparedField::new(
            &field,
            FieldGpuLimits {
                cells: 728,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(
        PreparedField::new(
            &field,
            FieldGpuLimits {
                gpu_bytes: 16,
                ..Default::default()
            }
        )
        .is_err()
    );
    let prepared = PreparedField::new(&field, FieldGpuLimits::default()).unwrap();
    let exact: Vec<_> = (0..729).map(|i| ((i / 9) % 9) as f64 * 125.0).collect();
    let report = prepared.verify(&exact, 0, 1e-9).unwrap();
    assert!(report.converged);
    assert!(report.residual_v < 1e-10);
    let mut changed = exact.clone();
    changed[364] += 1.0;
    assert!(!prepared.verify(&changed, 0, 0.1).unwrap().converged);
    changed[0] = f64::NAN;
    assert!(matches!(
        prepared.verify(&changed, 0, 0.1),
        Err(FieldGpuError::NonFinite)
    ));
}

#[test]
fn finite_potentials_with_overflowing_flux_cannot_publish_a_converged_report() {
    let mut field = FieldGrid::new(FieldConfig {
        dimensions: [3; 3],
        spacing_m: 1.0,
        origin_m: [0.0; 3],
        permittivity_f_per_m: 1.0,
        max_cells: 27,
    })
    .unwrap();
    field
        .set_boundary([1; 3], Boundary::FloatingConductor)
        .unwrap();
    let faces: Vec<_> = field.neighbors6([1; 3]).unwrap().collect();
    for (index, &cell) in faces.iter().enumerate() {
        field
            .set_boundary(
                cell,
                Boundary::FixedPotential(if index < 3 { -1e308 } else { 1e308 }),
            )
            .unwrap();
    }
    let prepared = PreparedField::new(&field, FieldGpuLimits::default()).unwrap();
    let values: Vec<_> = (0..27)
        .map(|i| field.potential_v([i % 3, (i / 3) % 3, i / 9]).unwrap())
        .collect();
    // The voltage mean is exactly zero, but the direct SI surface-charge sum
    // overflows before the cancelling faces are reached. Match CPU refusal.
    assert!(matches!(
        field.solve(SolveConfig {
            max_iterations: 0,
            tolerance_v: 1.0
        }),
        Err(lithium_atmosphere::lightning::field::FieldError::NumericalOverflow)
    ));
    assert!(matches!(
        prepared.verify(&values, 0, 1.0),
        Err(FieldGpuError::NonFinite)
    ));
    let mut opposite_boundary = values;
    let [x, y, z] = faces[0];
    opposite_boundary[x + 3 * (y + 3 * z)] = 1e308;
    assert!(matches!(
        prepared.verify(&opposite_boundary, 0, 1.0),
        Err(FieldGpuError::NonFinite)
    ));
}

#[test]
fn normalized_field_shader_is_valid() {
    let module =
        naga::front::wgsl::parse_str(include_str!("../../shaders/storm_field.wgsl")).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
}

#[test]
#[ignore = "requires exclusive software Vulkan access"]
fn gpu_field_matches_binary64_plate_charge_and_floating_constraint() -> software::Result<()> {
    let (device, queue) = software::software_device(wgpu::Features::empty())?;
    for floating in [false, true] {
        let mut cpu = plate(floating);
        let problem = PreparedField::new(&cpu, FieldGpuLimits::default())?;
        let mut gpu = GpuField::new(&device, problem)?;
        let initial = gpu.solve_blocking(&device, &queue, 0, 0.001)?;
        assert!(!initial.report.converged);
        assert!(
            gpu.solve_blocking(&device, &queue, MAX_GPU_FIELD_SWEEPS + 1, 0.001)
                .is_err()
        );
        let cpu_report = cpu.solve(SolveConfig {
            max_iterations: 4096,
            tolerance_v: 1e-9,
        })?;
        assert!(cpu_report.converged);
        let out = gpu.solve_blocking(&device, &queue, 1024, 0.001)?;
        assert!(out.report.converged, "{:?}", out.report);
        let mut max_difference: f64 = 0.0;
        for (i, value) in out.potentials_v.iter().enumerate() {
            let expected = cpu.potential_v([i % 9, (i / 9) % 9, i / 81])?;
            max_difference = max_difference.max((value - expected).abs());
        }
        assert!(max_difference < 0.005, "{max_difference}");
        if floating {
            assert!(out.report.floating_charge_error_c.unwrap() < 1e-13);
        }
        let repeated = gpu.solve_blocking(&device, &queue, 1024, 0.001)?;
        assert_eq!(out.potentials_v, repeated.potentials_v);
        eprintln!(
            "floating={floating} CPU/GPU max difference={max_difference:.9} V; {:?}; retained={} bytes",
            out.report,
            gpu.problem().gpu_bytes()
        );
    }
    Ok(())
}
