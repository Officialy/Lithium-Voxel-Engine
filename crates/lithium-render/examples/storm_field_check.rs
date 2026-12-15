//! Compare the normalized-f32 compute prototype with the binary64 field authority.
//! Explicit offline acceptance only; wall times include submission/readback.

use lithium_atmosphere::lightning::field::{Boundary, FieldConfig, FieldGrid, SolveConfig};
use lithium_render::storm_field::{FieldGpuLimits, GpuField, PreparedField};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let hardware = match args.as_slice() {
        [software] if software == "--software" => None,
        [flag, name] if flag == "--adapter" => Some(name.as_str()),
        _ => return Err(
            "usage: storm_field_check --software | --adapter <exact discrete Vulkan adapter name>"
                .into(),
        ),
    };
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(desc);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let mut matching = adapters.into_iter().filter(|a| {
        let info = a.get_info();
        info.backend == wgpu::Backend::Vulkan
            && match hardware {
                None => info.device_type == wgpu::DeviceType::Cpu,
                Some(name) => {
                    info.device_type == wgpu::DeviceType::DiscreteGpu && info.name == name
                }
            }
    });
    let adapter = matching
        .next()
        .ok_or("requested Vulkan adapter was not found")?;
    if matching.next().is_some() {
        return Err("adapter selection is ambiguous".into());
    }
    let info = adapter.get_info();
    let ray_query = adapter
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY);
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    let mut reports = Vec::new();
    for (side, peak, floating) in [(9, 1000.0, false), (9, 1000.0, true), (19, 1.0e6, true)] {
        let mut field = fixture(side, peak, floating)?;
        let prepared = PreparedField::new(&field, FieldGpuLimits::default())?;
        let mut gpu = GpuField::new(&device, prepared)?;
        let start = Instant::now();
        let cpu = field.solve(SolveConfig {
            max_iterations: 20_000,
            tolerance_v: peak * 1e-10,
        })?;
        let cpu_ms = start.elapsed().as_secs_f64() * 1000.0;
        if !cpu.converged {
            return Err("binary64 reference did not converge".into());
        }
        let start = Instant::now();
        let result = gpu.solve_blocking(&device, &queue, 4096, peak * 5e-6)?;
        let wall_ms = start.elapsed().as_secs_f64() * 1000.0;
        let mut error: f64 = 0.0;
        for (i, &v) in result.potentials_v.iter().enumerate() {
            error = error.max(
                (v - field.potential_v([i % side, (i / side) % side, i / (side * side)])?).abs(),
            );
        }
        if !result.report.converged || error > peak * 1e-4 {
            return Err(format!(
                "field parity failed: max={error} V, report={:?}",
                result.report
            )
            .into());
        }
        reports.push(serde_json::json!({"dimensions":[side,side,side],"peak_v":peak,"floating":floating,
            "gpu_sweeps":4096,"cpu_iterations":cpu.iterations,"gpu_residual_v":result.report.residual_v,
            "max_difference_v":error,"relative_max_difference":error/peak,"converged":result.report.converged,
            "input_quantization_v":result.report.input_quantization_v,
            "floating_charge_error_c":result.report.floating_charge_error_c,
            "retained_gpu_bytes":gpu.problem().gpu_bytes(),"cpu_solve_wall_ms":cpu_ms,
            "gpu_job_wall_ms_including_readback":wall_ms}));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "model":"r08-normalized-f32-field-prototype", "adapter":info.name,
            "driver":info.driver,"driver_info":info.driver_info,"device_type":format!("{:?}",info.device_type),
            "backend":format!("{:?}",info.backend),"ray_query_feature_available":ray_query,
            "growth_authority":"binary64-cpu", "gpu_timestamps_measured":false,
            "performance_comparison_claimed":false,"fixtures":reports,
        }))?
    );
    Ok(())
}

fn fixture(side: usize, peak: f64, floating: bool) -> Result<FieldGrid> {
    let mut field = FieldGrid::new(FieldConfig {
        dimensions: [side; 3],
        spacing_m: 0.3125,
        origin_m: [0.0; 3],
        permittivity_f_per_m: 8.854_187_812_8e-12,
        max_cells: side.pow(3),
    })?;
    for z in 0..side {
        for y in 0..side {
            for x in 0..side {
                if [x, y, z].iter().any(|&n| n == 0 || n == side - 1) {
                    field.set_boundary(
                        [x, y, z],
                        Boundary::FixedPotential(peak * y as f64 / (side - 1) as f64),
                    )?;
                }
            }
        }
    }
    if floating {
        let mid = side / 2;
        for x in mid - 1..=mid + 1 {
            field.set_boundary([x, mid, mid], Boundary::FloatingConductor)?;
        }
        field.set_floating_charge_c(peak * 2.5e-12)?;
        field.set_charge_density([mid, mid - 2, mid], -peak * 1e-12)?;
    }
    Ok(field)
}
