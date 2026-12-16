//! Surface lifecycle only. The last submitted centimetre image lives separately.

use crate::Result;
use glam::UVec2;
use lithium_render::present::choose_surface_format;
use std::sync::Arc;
use wgpu::CurrentSurfaceTexture;
use winit::window::Window;

pub(super) struct Display {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    configured: bool,
}

/// Raise only the requested single-buffer binding limit when the adapter
/// supports it. The showcase can still use smaller presets at default limits.
pub(super) fn wide_limits(available: &wgpu::Limits, bytes: u64) -> wgpu::Limits {
    let requested = wgpu::Limits {
        max_storage_buffer_binding_size: bytes,
        ..Default::default()
    };
    if requested.check_limits(available) {
        requested
    } else {
        wgpu::Limits::default()
    }
}

impl Display {
    pub fn new(window: &Arc<Window>, wide_binding: Option<u64>) -> Result<Self> {
        let wide = wide_binding.is_some();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        if wide {
            descriptor.backends = wgpu::Backends::VULKAN;
        }
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: if wide {
                wgpu::PowerPreference::HighPerformance
            } else {
                wgpu::PowerPreference::default()
            },
            ..Default::default()
        }))?;
        if wide && !adapter.features().contains(wgpu::Features::SHADER_INT64) {
            return Err("The wide showcase requires a Vulkan adapter with SHADER_INT64".into());
        }
        let config = configuration(&surface, &adapter)?;
        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("centimetre viewer"),
                required_features: adapter.features() & wgpu::Features::SHADER_INT64,
                required_limits: wide_binding
                    .map(|bytes| wide_limits(&adapter.limits(), bytes))
                    .unwrap_or_default(),
                ..Default::default()
            }),
        )?;
        let info = adapter.get_info();
        eprintln!(
            "{} ({:?}, {:?}), driver {} {}, surface {:?}",
            info.name, info.device_type, info.backend, info.driver, info.driver_info, config.format
        );
        eprintln!(
            "Q12 surface SHADER_INT64 enabled: {}",
            device.features().contains(wgpu::Features::SHADER_INT64)
        );
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            surface: Some(surface),
            config,
            configured: false,
        })
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn discard_surface(&mut self) {
        self.surface = None;
        self.configured = false;
    }

    /// Do not create, configure, or acquire a surface while minimized.
    pub fn acquire(
        &mut self,
        window: &Arc<Window>,
        size: UVec2,
    ) -> Result<Option<wgpu::SurfaceTexture>> {
        if !drawable(size, self.device.limits().max_texture_dimension_2d) {
            return Ok(None);
        }
        if self.surface.is_none() {
            let surface = self.instance.create_surface(window.clone())?;
            self.config = configuration(&surface, &self.adapter)?;
            self.surface = Some(surface);
            eprintln!("Recreated surface with {:?}", self.config.format);
        }
        let surface = self
            .surface
            .as_ref()
            .expect("surface recreated before acquisition");
        if !self.configured || (self.config.width, self.config.height) != (size.x, size.y) {
            self.config.width = size.x;
            self.config.height = size.y;
            surface.configure(&self.device, &self.config);
            self.configured = true;
        }
        match surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture) => Ok(Some(texture)),
            CurrentSurfaceTexture::Suboptimal(texture) => {
                // This texture is still usable. Reconfigure after presenting it.
                self.configured = false;
                Ok(Some(texture))
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => Ok(None),
            CurrentSurfaceTexture::Outdated => {
                self.configured = false;
                Ok(None)
            }
            CurrentSurfaceTexture::Lost => {
                self.discard_surface();
                Ok(None)
            }
            CurrentSurfaceTexture::Validation => {
                Err("surface acquisition failed validation".into())
            }
        }
    }

    pub fn needs_configuration(&self) -> bool {
        !self.configured
    }
}

fn configuration(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
) -> Result<wgpu::SurfaceConfiguration> {
    let mut config = surface
        .get_default_config(adapter, 1, 1)
        .ok_or("unsupported surface")?;
    config.format = choose_surface_format(&surface.get_capabilities(adapter).formats)
        .ok_or("no supported surface format")?
        .format;
    config.present_mode = wgpu::PresentMode::AutoVsync;
    config.desired_maximum_frame_latency = 2;
    Ok(config)
}

pub(super) fn drawable(size: UVec2, limit: u32) -> bool {
    size.min_element() != 0
        && size.max_element() <= limit
        && size.x.checked_mul(size.y).is_some_and(|n| n <= 4096 * 4096)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_suspends_at_zero_or_over_budget_then_accepts_restore() {
        for size in [
            UVec2::new(0, 1),
            UVec2::new(1, 0),
            UVec2::splat(u32::MAX),
            UVec2::splat(4097),
            UVec2::new(8193, 1),
        ] {
            assert!(!drawable(size, 8192));
        }
        assert!(drawable(UVec2::new(3840, 2160), 8192));
        assert!(drawable(UVec2::new(101, 73), 8192));
    }
}
