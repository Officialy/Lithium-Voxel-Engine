//! Shared strict hardware selection for native parity and trace timing.

use super::Result;

/// Select a single explicitly named native Int64 adapter without a CPU fallback.
pub(super) fn adapter(name: &str) -> Result<wgpu::Adapter> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let mut matching = adapters.into_iter().filter(|adapter| {
        let info = adapter.get_info();
        info.backend == wgpu::Backend::Vulkan
            && info.device_type == wgpu::DeviceType::DiscreteGpu
            && info.name == name
    });
    let adapter = matching
        .next()
        .ok_or_else(|| format!("no discrete Vulkan adapter named {name:?}"))?;
    if matching.next().is_some() {
        return Err(format!("multiple discrete Vulkan adapters named {name:?}").into());
    }
    eprintln!("Hardware adapter: {:?}", adapter.get_info());
    let required_features = wgpu::Features::SHADER_INT64;
    if !adapter.features().contains(required_features) {
        return Err("selected adapter does not support SHADER_INT64".into());
    }
    Ok(adapter)
}
