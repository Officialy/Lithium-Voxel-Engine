//! Optional point output paired with a Q12 trace in the same command encoder.

use super::{CmGpuError, CmHit, CmRayQ12, CmSurfacePoint, Q12Batch, Q12TraceReceipt};
use crate::{passes::storage_entry, shader::validated};

const RAY_BYTES: u64 = size_of::<CmRayQ12>() as u64;
const HIT_BYTES: u64 = size_of::<CmHit>() as u64;
const POINT_BYTES: u64 = size_of::<CmSurfacePoint>() as u64;

/// Native surface shader. The device must enable [`wgpu::Features::SHADER_INT64`].
pub fn surface_shader_source() -> &'static str {
    concat!(
        include_str!("../../shaders/cm_surface_int64.wgsl"),
        "@group(0) @binding(0) ",
        include_str!("../../shaders/cm_rays_full.wgsl"),
        include_str!("../../shaders/cm_surface.wgsl"),
    )
}

fn direct_source() -> &'static str {
    concat!(
        include_str!("../../shaders/cm_surface_int64.wgsl"),
        "@group(0) @binding(0) ",
        include_str!("../../shaders/cm_rays_direct.wgsl"),
        include_str!("../../shaders/cm_surface.wgsl"),
    )
}

// Module validation runs before pipeline specialization. Devices without
// SHADER_INT64 must receive a module containing no 64-bit types.
fn source_for(features: wgpu::Features) -> &'static str {
    if features.contains(wgpu::Features::SHADER_INT64) {
        surface_shader_source()
    } else {
        concat!(
            include_str!("../../shaders/cm_surface_fallback.wgsl"),
            "@group(0) @binding(0) ",
            include_str!("../../shaders/cm_rays_full.wgsl"),
            include_str!("../../shaders/cm_surface.wgsl"),
        )
    }
}

/// Optional GPU consumer that records a trace and derives one local point
/// per active query. Both passes use the same packet and hit storage.
/// The trace receipt identifies the window and registry for the resulting
/// records. Only hit records have a point, including initial and tied hits.
///
/// Request [`wgpu::Features::SHADER_INT64`] on supporting adapters. Creation
/// chooses native 64-bit arithmetic when enabled and an exact 32-bit
/// fallback otherwise. Both paths use identical storage layouts.
///
/// Creation reserves 32 extra bytes per batch slot. Use the same device
/// throughout. Rebind after changing the active count or growing the batch.
/// Submit before reusing either owner. Each view in a shared submission needs
/// its own batch and point pass. Recording never waits or reads back results.
pub struct CmSurfacePass {
    pipeline: wgpu::ComputePipeline,
    direct: bool,
    layout: wgpu::BindGroupLayout,
    bindings: wgpu::BindGroup,
    rays: wgpu::Buffer,
    hits: wgpu::Buffer,
    points: wgpu::Buffer,
    count: usize,
}

impl CmSurfacePass {
    /// Allocate output and bind exactly the batch's current active prefix.
    pub fn new(device: &wgpu::Device, batch: &Q12Batch) -> Result<Self, CmGpuError> {
        Self::with_extent(device, batch, None)
    }

    // `extent` overrides CM_SURFACE_EXTENT for the native wide pass only.
    pub(super) fn with_extent(
        device: &wgpu::Device,
        batch: &Q12Batch,
        extent: Option<u32>,
    ) -> Result<Self, CmGpuError> {
        let bytes = output_bytes(&device.limits(), batch.capacity(), batch.active_count())?;
        let constants = extent.map(|cm| [("CM_SURFACE_EXTENT", f64::from(cm))]);
        let source = if batch.is_direct() {
            direct_source()
        } else {
            source_for(device.features())
        };
        Ok(validated(device, "cm surface", || {
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("cm surface"),
                entries: &[
                    storage_entry(0, true, RAY_BYTES),
                    storage_entry(1, true, HIT_BYTES),
                    storage_entry(2, false, POINT_BYTES),
                ],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cm surface"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cm surface"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("cm surface"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("cm_surface_main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: constants.as_ref().map_or(&[], |c| c.as_slice()),
                    ..Default::default()
                },
                cache: None,
            });
            let points = point_buffer(device, bytes);
            Self {
                bindings: bind(device, &layout, batch, &points),
                layout,
                pipeline,
                direct: batch.is_direct(),
                rays: batch.rays_buffer().clone(),
                hits: batch.hits_buffer().clone(),
                points,
                count: batch.active_count(),
            }
        })?)
    }

    /// Rebind after growth, a count change or a switch to another batch.
    /// Keep sufficient output storage. Changes of immutable snapshot alone
    /// require no rebinding here. On failure the old binding stays usable.
    pub fn rebind(&mut self, device: &wgpu::Device, batch: &Q12Batch) -> Result<(), CmGpuError> {
        if self.matches(batch) {
            return Ok(());
        }
        *self = self.rebound(device, batch)?;
        Ok(())
    }

    // Stage new bindings for an atomic resize of a complete material image.
    pub(super) fn rebound(
        &self,
        device: &wgpu::Device,
        batch: &Q12Batch,
    ) -> Result<Self, CmGpuError> {
        if self.direct != batch.is_direct() {
            return Err(CmGpuError::CameraFormat);
        }
        let bytes = output_bytes(&device.limits(), batch.capacity(), batch.active_count())?;
        let (points, bindings) = validated(device, "cm surface rebind", || {
            let points = if self.points.size() < bytes {
                point_buffer(device, bytes)
            } else {
                self.points.clone()
            };
            let bindings = bind(device, &self.layout, batch, &points);
            (points, bindings)
        })?;
        Ok(Self {
            pipeline: self.pipeline.clone(),
            direct: self.direct,
            layout: self.layout.clone(),
            bindings,
            rays: batch.rays_buffer().clone(),
            hits: batch.hits_buffer().clone(),
            points,
            count: batch.active_count(),
        })
    }

    /// Upload, trace and reconstruct in order. Reject stale bindings and
    /// mismatched counts before writing any packets to the queue.
    pub fn write_and_record(
        &self,
        batch: &mut Q12Batch,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: &[CmRayQ12],
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        self.check_binding(batch)?;
        let receipt = batch.write_and_record(queue, encoder, input)?;
        self.reconstruct(encoder);
        Ok(receipt)
    }

    /// Retrace retained packets and reconstruct, e.g. after a same-window
    /// geometry edit. If the source is unchanged, reuse the existing output.
    pub fn record_uploaded(
        &self,
        batch: &Q12Batch,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        self.check_binding(batch)?;
        let receipt = batch.record_uploaded(encoder)?;
        self.reconstruct(encoder);
        Ok(receipt)
    }

    /// Storage for the next GPU consumer or explicit capture. Only the first
    /// `receipt.count()` points are current in submission order. Rebind any
    /// downstream consumer after this pass replaces its output on growth.
    pub fn points_buffer(&self) -> &wgpu::Buffer {
        &self.points
    }

    fn matches(&self, batch: &Q12Batch) -> bool {
        self.count == batch.active_count()
            && self.rays == *batch.rays_buffer()
            && self.hits == *batch.hits_buffer()
    }

    pub(super) fn check_binding(&self, batch: &Q12Batch) -> Result<(), CmGpuError> {
        if self.matches(batch) {
            Ok(())
        } else {
            Err(CmGpuError::SurfaceBinding)
        }
    }

    // Only a private owner of both the batch and point bindings can defer
    // this step until after the trace. A public receipt alone is insufficient.
    pub(super) fn reconstruct(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cm surface"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.dispatch_workgroups(self.count.div_ceil(64) as u32, 1, 1);
    }
}

fn output_bytes(limits: &wgpu::Limits, capacity: usize, count: usize) -> Result<u64, CmGpuError> {
    // Same dispatch geometry. The 48-byte hit records strictly dominate
    // the 32-byte point product for both overflow and storage binding limits.
    super::batch::check_batch(limits, capacity, count)?;
    if limits.max_bind_groups < 1
        || limits.max_bindings_per_bind_group < 3
        || limits.max_storage_buffers_per_shader_stage < 3
        || limits.max_buffers_and_acceleration_structures_per_shader_stage < 3
        || limits.max_compute_workgroup_size_y < 1
        || limits.max_compute_workgroup_size_z < 1
    {
        return Err(CmGpuError::DeviceLimit(
            "surface bindings or workgroup size",
        ));
    }
    Ok(capacity as u64 * POINT_BYTES)
}

fn point_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cm surface points"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    batch: &Q12Batch,
    points: &wgpu::Buffer,
) -> wgpu::BindGroup {
    let count = batch.active_count() as u64;
    let entry = |binding, buffer, bytes| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: wgpu::BufferSize::new(bytes),
        }),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm active Q12 surface range"),
        layout,
        entries: &[
            entry(0, batch.rays_buffer(), batch.input_bytes()),
            entry(1, batch.hits_buffer(), count * HIT_BYTES),
            entry(2, points, count * POINT_BYTES),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cm_gpu::{CmStatus, Q12_TICKS_PER_CM};

    #[test]
    fn surface_admission_covers_bindings_capacity_and_active_range() {
        let limits = wgpu::Limits::default();
        assert_eq!(output_bytes(&limits, 65, 1).unwrap(), 65 * 32);
        assert!(output_bytes(&limits, 65, 0).is_err());
        assert!(output_bytes(&limits, 65, 66).is_err());
        assert!(output_bytes(&limits, usize::MAX, 1).is_err());
        for limited in [
            wgpu::Limits {
                max_storage_buffers_per_shader_stage: 2,
                ..limits.clone()
            },
            wgpu::Limits {
                max_bindings_per_bind_group: 2,
                ..limits.clone()
            },
            wgpu::Limits {
                max_buffers_and_acceleration_structures_per_shader_stage: 2,
                ..limits.clone()
            },
            wgpu::Limits {
                max_compute_workgroup_size_z: 0,
                ..limits
            },
        ] {
            assert!(matches!(
                output_bytes(&limited, 65, 1),
                Err(CmGpuError::DeviceLimit(_))
            ));
        }
    }

    #[test]
    fn native_surface_requires_shader_int64_and_preserves_layouts() {
        let source = source_for(wgpu::Features::SHADER_INT64 | wgpu::Features::TIMESTAMP_QUERY);
        assert_eq!(source, surface_shader_source());
        let module = validate_layouts(source, naga::valid::Capabilities::SHADER_INT64);
        assert!(
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .is_err()
        );
    }

    #[test]
    fn baseline_shader_has_matching_ray_hit_and_surface_layouts() {
        let source = source_for(wgpu::Features::empty());
        assert_eq!(source, source_for(wgpu::Features::TIMESTAMP_QUERY));
        validate_layouts(source, naga::valid::Capabilities::empty());
    }

    #[test]
    fn direct_query_and_surface_share_the_camera_storage_layout() {
        let capabilities = naga::valid::Capabilities::SHADER_INT64;
        let surface = validate_layouts(direct_source(), capabilities);
        let source = crate::cm_gpu::wide::direct_source();
        let query = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), capabilities)
            .validate(&query)
            .unwrap();
        for (module, binding) in [(&query, 1), (&surface, 0)] {
            let (_, input) = module
                .global_variables
                .iter()
                .find(|(_, var)| var.binding == Some(naga::ResourceBinding { group: 0, binding }))
                .unwrap();
            let naga::TypeInner::Struct { members, span } = &module.types[input.ty].inner else {
                panic!("expected camera header and active deltas");
            };
            assert_eq!(u64::from(*span), RAY_BYTES);
            assert_eq!(
                members.iter().map(|m| m.offset).collect::<Vec<_>>(),
                [0, 12, 16, 28, 32],
            );
            assert!(matches!(
                module.types[members[4].ty].inner,
                naga::TypeInner::Array {
                    size: naga::ArraySize::Dynamic,
                    stride: 16,
                    ..
                }
            ));
        }
    }

    fn validate_layouts(source: &str, capabilities: naga::valid::Capabilities) -> naga::Module {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), capabilities)
            .validate(&module)
            .unwrap();
        assert_eq!(module.entry_points.len(), 1);
        assert_eq!(module.entry_points[0].name, "cm_surface_main");
        assert_eq!(module.entry_points[0].workgroup_size, [64, 1, 1]);
        for (name, value) in [
            ("CM_SURFACE_TICKS", Q12_TICKS_PER_CM),
            ("CM_SURFACE_HIT", CmStatus::Hit as u32),
        ] {
            let (_, constant) = module
                .constants
                .iter()
                .find(|(_, c)| c.name.as_deref() == Some(name))
                .unwrap();
            let naga::Expression::Literal(naga::Literal::U32(word)) =
                module.global_expressions[constant.init]
            else {
                panic!("{name} should be a u32 literal")
            };
            assert_eq!(word, value, "{name}");
        }
        for (name, bytes, offsets) in [
            ("CmRayQ12", RAY_BYTES, &[0, 12, 16, 28, 32, 44][..]),
            ("CmHit", HIT_BYTES, &[0, 4, 8, 12, 16, 28, 32, 44][..]),
            ("CmSurfacePoint", POINT_BYTES, &[0, 12, 16, 28][..]),
        ] {
            let (_, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some(name))
                .unwrap();
            let naga::TypeInner::Struct { members, span } = &ty.inner else {
                panic!("{name} must be a storage structure");
            };
            assert_eq!(u64::from(*span), bytes, "{name}");
            assert_eq!(
                members.iter().map(|m| m.offset).collect::<Vec<_>>(),
                offsets,
                "{name}"
            );
        }
        module
    }
}
