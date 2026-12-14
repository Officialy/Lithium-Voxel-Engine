//! Strict adapter selection for software-only captures and GPU tests.

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Require a Vulkan CPU adapter and enable the supported subset of the
/// caller's optional shader features.
pub(crate) fn software_device(preferred: wgpu::Features) -> Result<(wgpu::Device, wgpu::Queue)> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: true,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))?;
    let info = adapter.get_info();
    // Enforce this before requesting a device; no hardware adapter fallback.
    if info.device_type != wgpu::DeviceType::Cpu || info.backend != wgpu::Backend::Vulkan {
        return Err(format!("software Vulkan CPU adapter required, found {info:?}").into());
    }
    eprintln!(
        "Software Vulkan: {} ({:?}), driver {} {}",
        info.name, info.device_type, info.driver, info.driver_info
    );
    let result = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("centimetre software preview"),
        required_features: adapter.features() & preferred,
        required_limits: wgpu::Limits::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        trace: wgpu::Trace::Off,
    }))?;
    eprintln!(
        "Device limits: storage binding {} bytes, buffer {} bytes, dispatch {} workgroups",
        result.0.limits().max_storage_buffer_binding_size,
        result.0.limits().max_buffer_size,
        result.0.limits().max_compute_workgroups_per_dimension,
    );
    Ok(result)
}
