//! Explicit native Vulkan procedural-AABB ray-query acceptance fixture.
//! It never substitutes software Vulkan for a requested discrete GPU.

#[path = "support/cm_rtx_fixture.rs"]
mod fixture;

use serde_json::json;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let list = args.as_slice() == ["--list"];
    let name = match args.as_slice() {
        [flag, name] if flag == "--adapter" => Some(name.as_str()),
        _ if list => None,
        _ => {
            return Err(
                "usage: cm_rtx_check --list | --adapter <exact discrete Vulkan adapter name>"
                    .into(),
            );
        }
    };
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let inventory: Vec<_> = adapters.iter().map(|adapter| {
        let info = adapter.get_info();
        json!({ "name": info.name, "device_type": format!("{:?}", info.device_type),
            "backend": format!("{:?}", info.backend), "driver": info.driver,
            "driver_info": info.driver_info, "vendor": info.vendor, "device": info.device,
            "experimental_ray_query": adapter.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) })
    }).collect();
    if list {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "executed": false, "adapters": inventory }))?
        );
        return Ok(());
    }
    let name = name.ok_or("missing adapter name")?;
    let mut matching = adapters.into_iter().filter(|a| a.get_info().name == name);
    let adapter = matching
        .next()
        .ok_or_else(|| format!("no Vulkan adapter named {name:?}; run --list"))?;
    if matching.next().is_some() {
        return Err(
            format!("multiple Vulkan adapters named {name:?}; selection is ambiguous").into(),
        );
    }
    let info = adapter.get_info();
    if info.backend != wgpu::Backend::Vulkan || info.device_type != wgpu::DeviceType::DiscreteGpu {
        return Err(format!("refusing hardware acceptance on {:?} {:?}: {name:?}; a discrete Vulkan GPU is required", info.backend, info.device_type).into());
    }
    let features = wgpu::Features::EXPERIMENTAL_RAY_QUERY;
    if !adapter.features().contains(features) {
        return Err(format!("selected discrete adapter {name:?} does not expose EXPERIMENTAL_RAY_QUERY; no fixture executed").into());
    }
    let (device, queue) = fixture_device(&adapter)?;
    let report = fixture::run(&device, &queue)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "executed": true, "adapter": name, "backend": "Vulkan", "device_type": "DiscreteGpu",
            "driver": info.driver, "driver_info": info.driver_info,
            "experimental_ray_query": true, "fixture": "procedural AABB BLAS/TLAS against CPU slabs",
            "rays": report.rays, "hits": report.hits, "misses": report.rays - report.hits,
            "candidates": report.candidates, "candidate_budget_per_ray": 64,
            "max_parameter_error": report.max_parameter_error,
            "storm_transport_uses_this_backend": false,
            "timing_claim": null
        }))?
    );
    Ok(())
}

// Device construction is shared only with an explicitly ignored software
// correctness test. The executable's hardware selection is never bypassed.
fn fixture_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue)> {
    // SAFETY: this standalone acceptance fixture opts into wgpu's experimental
    // ray-query backend. Its shader and geometry are fixed, finite, bounded
    // and ABI-tested; no untrusted shader is accepted. Backend bugs remain
    // possible and must be reported upstream if observed.
    let experimental_features = unsafe { wgpu::ExperimentalFeatures::enabled() };
    Ok(pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("explicit bounded Vulkan AABB fixture"),
            required_features: wgpu::Features::EXPERIMENTAL_RAY_QUERY,
            // Request only this fixture's actual two primitives, one geometry
            // and one instance. Backend-wide "minimum" presets can exceed
            // an otherwise usable adapter's advertised primitive capacity.
            required_limits: wgpu::Limits {
                max_blas_primitive_count: 2,
                max_blas_geometry_count: 1,
                max_tlas_instance_count: 1,
                max_acceleration_structures_per_shader_stage: 1,
                ..Default::default()
            },
            experimental_features,
            ..Default::default()
        },
    ))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires exclusive software Vulkan with experimental ray queries"]
    fn software_only_aabb_ray_queries_match_cpu() {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: true,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .unwrap();
        let info = adapter.get_info();
        assert_eq!(info.backend, wgpu::Backend::Vulkan);
        assert_eq!(info.device_type, wgpu::DeviceType::Cpu);
        assert!(
            adapter
                .features()
                .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
        );
        eprintln!("Explicit SOFTWARE ray-query correctness fixture: {info:?}");
        let (device, queue) = fixture_device(&adapter).unwrap();
        let report = fixture::run(&device, &queue).unwrap();
        assert_eq!((report.rays, report.hits), (8, 5));
        assert!(report.candidates >= 5);
        eprintln!(
            "SOFTWARE only: {} queries, {} hits, {} candidates, max parameter error {}",
            report.rays, report.hits, report.candidates, report.max_parameter_error
        );
    }
}
