//! Reusable conversion of exact centimetre hits into diagnostic textures.
//! The caller records tracing before conversion and owns submission/capture.

use super::CmHit;
use crate::shader::{ShaderError, validated};
use glam::UVec2;
use wgpu::util::DeviceExt;

#[path = "diagnostic_map.rs"]
mod mapping;
pub use mapping::*;

/// Color output stores the reference mapping's RGBA8 bytes without sRGB encoding.
pub const DIAGNOSTIC_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Status output retains status class and every signed entry-face flag.
pub const DIAGNOSTIC_STATUS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
pub(super) const WORKGROUP: u32 = 8;
pub(super) const PALETTE_BYTES: u64 = 1024;
const HIT_BYTES: u64 = size_of::<CmHit>() as u64;

/// Admission or creation failure, before recording any diagnostic writes.
#[derive(Debug, thiserror::Error)]
pub enum DiagnosticError {
    /// Width and height must both be positive.
    #[error("diagnostic dimensions must be nonzero")]
    Dimensions,
    /// Hit capacity must be nonzero and cover every output pixel.
    #[error("diagnostic hit capacity must cover every pixel")]
    Capacity,
    /// The caller's nonzero logical pixel allowance was exceeded.
    #[error("diagnostic logical pixel budget exceeded")]
    PixelBudget,
    /// A checked count or byte product did not fit its representation.
    #[error("diagnostic count or byte size overflow")]
    Overflow,
    /// The supplied hit buffer lacks required size or usage.
    #[error("invalid diagnostic hit buffer: {0}")]
    HitBuffer(&'static str),
    /// Required resources or dispatch dimensions exceed device limits.
    #[error("diagnostic device limit exceeded: {0}")]
    DeviceLimit(&'static str),
    /// The active hit count must equal the complete image's pixel count.
    #[error("diagnostic active count {actual} does not equal image count {expected}")]
    ActiveCount {
        /// Width multiplied by height.
        expected: usize,
        /// Active hit records supplied by the caller.
        actual: usize,
    },
    /// Shader, pipeline, binding or texture creation failed validation.
    #[error(transparent)]
    Shader(#[from] ShaderError),
}

/// Exact standalone source used by the diagnostic pipeline and shader checks.
pub fn diagnostic_shader_source() -> &'static str {
    include_str!("../../shaders/cm_diagnostic.wgsl")
}

/// An immutable hit-buffer binding, palette, and reusable output textures.
///
/// Both outputs support storage writes, texture reads and explicit copies.
/// Current output storage is eight logical bytes per pixel plus a 1,024-byte
/// palette. Driver overhead and resources retained by queued commands or
/// cloned handles are additional. The hit allocation is shared with its owner.
///
/// Creation and explicit resource changes allocate. [`Self::record`] only
/// records into the caller's encoder; it does not allocate resources, submit,
/// poll or read back. All methods must use the creating device. Record trace
/// and diagnostic conversion as separate passes in the same encoder, or
/// otherwise establish submission order before consuming these textures.
///
/// If a query batch grows and replaces its hit buffer, call
/// [`Self::rebind_hits`] before recording future conversions. The old binding
/// intentionally retains the old buffer until explicitly replaced. The
/// consumer owns cache invalidation and may keep a completed image when its
/// inputs have not changed.
pub struct CmDiagnostic {
    hits: wgpu::Buffer,
    capacity: usize,
    hit_bytes: u64,
    size: UVec2,
    max_pixels: usize,
    palette: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    targets: Targets,
    bind_group: wgpu::BindGroup,
}

pub(super) struct Targets {
    pub(super) color: wgpu::Texture,
    pub(super) color_view: wgpu::TextureView,
    pub(super) status: wgpu::Texture,
    pub(super) status_view: wgpu::TextureView,
}

impl CmDiagnostic {
    /// Bind a supplied hit allocation and create checked output resources.
    /// `capacity` describes records, not bytes; only that exact buffer range
    /// is bound. `max_pixels` is an explicit logical output-memory budget.
    pub fn new(
        device: &wgpu::Device,
        hits: &wgpu::Buffer,
        capacity: usize,
        size: UVec2,
        palette: &DiagnosticPalette,
        max_pixels: usize,
    ) -> Result<Self, DiagnosticError> {
        let hit_bytes = check_limits(
            &device.limits(),
            capacity,
            size,
            max_pixels,
            hits.size(),
            hits.usage(),
        )?;
        check_formats(device)?;
        let (layout, pipeline, palette, targets, bind_group) =
            validated(device, "cm diagnostic", || {
                let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("cm diagnostic"),
                    entries: &[
                        crate::passes::storage_entry(0, true, HIT_BYTES),
                        crate::passes::storage_entry(1, true, PALETTE_BYTES),
                        texture_entry(2, DIAGNOSTIC_COLOR_FORMAT),
                        texture_entry(3, DIAGNOSTIC_STATUS_FORMAT),
                    ],
                });
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("cm diagnostic"),
                    source: wgpu::ShaderSource::Wgsl(diagnostic_shader_source().into()),
                });
                let pipeline_layout =
                    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("cm diagnostic"),
                        bind_group_layouts: &[Some(&layout)],
                        immediate_size: 0,
                    });
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("cm diagnostic"),
                    layout: Some(&pipeline_layout),
                    module: &module,
                    entry_point: Some("cm_diagnostic_main"),
                    compilation_options: Default::default(),
                    cache: None,
                });
                let palette = palette_buffer(device, palette);
                let targets = Targets::new(device, size);
                let bind_group = bind(device, &layout, hits, hit_bytes, &palette, &targets);
                (layout, pipeline, palette, targets, bind_group)
            })?;
        Ok(Self {
            hits: hits.clone(),
            capacity,
            hit_bytes,
            size,
            max_pixels,
            palette,
            layout,
            pipeline,
            targets,
            bind_group,
        })
    }

    /// Replace textures explicitly after checking all size/capacity limits.
    /// An unchanged size reuses everything. On failure the old state remains.
    /// Recorded commands retain their original textures and bindings.
    pub fn resize(&mut self, device: &wgpu::Device, size: UVec2) -> Result<(), DiagnosticError> {
        check_limits(
            &device.limits(),
            self.capacity,
            size,
            self.max_pixels,
            self.hits.size(),
            self.hits.usage(),
        )?;
        if size == self.size {
            return Ok(());
        }
        let (targets, bind_group) = validated(device, "cm diagnostic resize", || {
            let targets = Targets::new(device, size);
            let group = bind(
                device,
                &self.layout,
                &self.hits,
                self.hit_bytes,
                &self.palette,
                &targets,
            );
            (targets, group)
        })?;
        self.targets = targets;
        self.bind_group = bind_group;
        self.size = size;
        Ok(())
    }

    /// Bind replacement hits, for example after query-batch growth. Palette
    /// and output textures stay intact; no active count is changed. Validate
    /// before replacement, so rejection leaves the old binding usable.
    pub fn rebind_hits(
        &mut self,
        device: &wgpu::Device,
        hits: &wgpu::Buffer,
        capacity: usize,
    ) -> Result<(), DiagnosticError> {
        let hit_bytes = check_limits(
            &device.limits(),
            capacity,
            self.size,
            self.max_pixels,
            hits.size(),
            hits.usage(),
        )?;
        let bind_group = validated(device, "cm diagnostic rebind hits", || {
            bind(
                device,
                &self.layout,
                hits,
                hit_bytes,
                &self.palette,
                &self.targets,
            )
        })?;
        self.hits = hits.clone();
        self.capacity = capacity;
        self.hit_bytes = hit_bytes;
        self.bind_group = bind_group;
        Ok(())
    }

    /// Replace the immutable palette allocation and binding. Already-recorded
    /// conversions retain the previous palette; future records use the new
    /// one. No queue write can retroactively recolor an earlier command.
    pub fn update_palette(
        &mut self,
        device: &wgpu::Device,
        palette: &DiagnosticPalette,
    ) -> Result<(), DiagnosticError> {
        let (palette, bind_group) = validated(device, "cm diagnostic palette", || {
            let palette = palette_buffer(device, palette);
            let group = bind(
                device,
                &self.layout,
                &self.hits,
                self.hit_bytes,
                &palette,
                &self.targets,
            );
            (palette, group)
        })?;
        self.palette = palette;
        self.bind_group = bind_group;
        Ok(())
    }

    /// Record conversion of exactly one complete image. Reject a stale or
    /// partial active range before opening a pass or recording any writes.
    /// The caller must have produced these hits in the required GPU order.
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        active_count: usize,
    ) -> Result<(), DiagnosticError> {
        if active_count != self.pixel_count() || active_count > self.capacity {
            return Err(DiagnosticError::ActiveCount {
                expected: self.pixel_count(),
                actual: active_count,
            });
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cm diagnostic"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.dispatch_workgroups(
            self.size.x.div_ceil(WORKGROUP),
            self.size.y.div_ceil(WORKGROUP),
            1,
        );
        Ok(())
    }

    /// Current output dimensions; no implicit resize occurs when recording.
    pub fn size(&self) -> UVec2 {
        self.size
    }

    /// Number of hit records in the immutable current binding.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Required active count. Creation/resize validated this product.
    pub fn pixel_count(&self) -> usize {
        self.size.x as usize * self.size.y as usize
    }

    /// Caller-provided maximum output pixels, retained across resource changes.
    pub fn max_pixels(&self) -> usize {
        self.max_pixels
    }

    /// Color texture for explicit copies or capture outside the record path.
    pub fn color_texture(&self) -> &wgpu::Texture {
        &self.targets.color
    }

    /// Color view for a subsequent GPU presentation or sampling pass.
    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.targets.color_view
    }

    /// Integer status/face texture for explicit copies or capture.
    pub fn status_texture(&self) -> &wgpu::Texture {
        &self.targets.status
    }

    /// Integer status/face view for subsequent GPU consumers.
    pub fn status_view(&self) -> &wgpu::TextureView {
        &self.targets.status_view
    }
}

pub(super) fn check_limits(
    limits: &wgpu::Limits,
    capacity: usize,
    size: UVec2,
    max_pixels: usize,
    buffer_bytes: u64,
    usage: wgpu::BufferUsages,
) -> Result<u64, DiagnosticError> {
    if size.x == 0 || size.y == 0 {
        return Err(DiagnosticError::Dimensions);
    }
    let pixels = u64::from(size.x)
        .checked_mul(u64::from(size.y))
        .ok_or(DiagnosticError::Overflow)?;
    let pixels = usize::try_from(pixels).map_err(|_| DiagnosticError::Overflow)?;
    if capacity == 0 || pixels > capacity {
        return Err(DiagnosticError::Capacity);
    }
    if max_pixels == 0 || pixels > max_pixels {
        return Err(DiagnosticError::PixelBudget);
    }
    if capacity > u32::MAX as usize
        || pixels > u32::MAX as usize
        || size.x > i32::MAX as u32
        || size.y > i32::MAX as u32
    {
        return Err(DiagnosticError::Overflow);
    }
    let bytes = u64::try_from(capacity)
        .ok()
        .and_then(|count| count.checked_mul(HIT_BYTES))
        .ok_or(DiagnosticError::Overflow)?;
    if !usage.contains(wgpu::BufferUsages::STORAGE) {
        return Err(DiagnosticError::HitBuffer("STORAGE usage is required"));
    }
    if bytes > buffer_bytes {
        return Err(DiagnosticError::HitBuffer("capacity exceeds buffer length"));
    }
    if bytes > limits.max_storage_buffer_binding_size
        || bytes > limits.max_buffer_size
        || buffer_bytes > limits.max_buffer_size
        || PALETTE_BYTES > limits.max_storage_buffer_binding_size
        || PALETTE_BYTES > limits.max_buffer_size
    {
        return Err(DiagnosticError::DeviceLimit("storage buffer bytes"));
    }
    if size.x > limits.max_texture_dimension_2d || size.y > limits.max_texture_dimension_2d {
        return Err(DiagnosticError::DeviceLimit("texture dimensions"));
    }
    if size.x.div_ceil(WORKGROUP) > limits.max_compute_workgroups_per_dimension
        || size.y.div_ceil(WORKGROUP) > limits.max_compute_workgroups_per_dimension
    {
        return Err(DiagnosticError::DeviceLimit("dispatch dimensions"));
    }
    if limits.max_compute_workgroup_size_x < WORKGROUP
        || limits.max_compute_workgroup_size_y < WORKGROUP
        || limits.max_compute_workgroup_size_z < 1
        || limits.max_compute_invocations_per_workgroup < WORKGROUP * WORKGROUP
    {
        return Err(DiagnosticError::DeviceLimit("8x8 workgroup"));
    }
    if limits.max_bind_groups < 1
        || limits.max_bindings_per_bind_group < 4
        || limits.max_storage_buffers_per_shader_stage < 2
        || limits.max_storage_textures_per_shader_stage < 2
        || limits.max_buffers_and_acceleration_structures_per_shader_stage < 2
    {
        return Err(DiagnosticError::DeviceLimit("binding counts"));
    }
    Ok(bytes)
}

fn texture_usage() -> wgpu::TextureUsages {
    wgpu::TextureUsages::STORAGE_BINDING
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC
}

pub(super) fn check_formats(device: &wgpu::Device) -> Result<(), DiagnosticError> {
    for format in [DIAGNOSTIC_COLOR_FORMAT, DIAGNOSTIC_STATUS_FORMAT] {
        let features = format.guaranteed_format_features(device.features());
        if !features.allowed_usages.contains(texture_usage())
            || !features
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::STORAGE_WRITE_ONLY)
        {
            return Err(DiagnosticError::DeviceLimit("diagnostic texture formats"));
        }
    }
    Ok(())
}

pub(super) fn palette_buffer(device: &wgpu::Device, palette: &DiagnosticPalette) -> wgpu::Buffer {
    // WGSL twin: cm_diag_palette's 256 low-to-high RGBA u32 words.
    let words = palette.map(u32::from_le_bytes);
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cm diagnostic palette"),
        contents: bytemuck::cast_slice(&words),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

pub(super) fn texture_entry(
    binding: u32,
    format: wgpu::TextureFormat,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

pub(super) fn image_texture(
    device: &wgpu::Device,
    size: UVec2,
    label: &str,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: texture_usage(),
        view_formats: &[],
    })
}

impl Targets {
    pub(super) fn new(device: &wgpu::Device, size: UVec2) -> Self {
        let color = image_texture(device, size, "cm diagnostic color", DIAGNOSTIC_COLOR_FORMAT);
        let status = image_texture(
            device,
            size,
            "cm diagnostic status",
            DIAGNOSTIC_STATUS_FORMAT,
        );
        let color_view = color.create_view(&Default::default());
        let status_view = status.create_view(&Default::default());
        Self {
            color,
            color_view,
            status,
            status_view,
        }
    }
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    hits: &wgpu::Buffer,
    hit_bytes: u64,
    palette: &wgpu::Buffer,
    targets: &Targets,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm diagnostic"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: hits,
                    offset: 0,
                    size: wgpu::BufferSize::new(hit_bytes),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: palette.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&targets.color_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&targets.status_view),
            },
        ],
    })
}

const _: () = {
    assert!(HIT_BYTES == 48);
    assert!(size_of::<[u32; 256]>() == PALETTE_BYTES as usize);
};
