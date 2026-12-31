//! Lossless expansion of host-quantized camera displacements into V2 packets.

use super::{CmGpuError, Q12Batch, WideMaterialPass, WideRayQ12, validated};

const SOURCE: &str = include_str!("../../shaders/cm_expand_camera.wgsl");
const PACKET: u64 = size_of::<WideRayQ12>() as u64;
const DELTA: u64 = size_of::<[i32; 4]>() as u64;
const _: () = assert!(PACKET == 48 && DELTA == 16);

/// Reusable compact input for one wide image with a shared origin and work cap.
/// Adds one 48-byte uniform and 16 storage bytes per reserved pixel. The
/// existing packet slots remain available for same-window retracing.
///
/// Rebind after resizing the image. Submit every recorded expansion before
/// reusing either owner. Use independent owners for simultaneous views.
pub struct WideCameraUpload {
    pipeline: wgpu::ComputePipeline,
    template: wgpu::Buffer,
    active: Active,
}

struct Active {
    deltas: wgpu::Buffer,
    rays: wgpu::Buffer,
    count: usize,
    bindings: wgpu::BindGroup,
}

impl Active {
    fn matches(&self, batch: &Q12Batch) -> bool {
        self.rays == *batch.rays_buffer() && self.count == batch.active_count()
    }

    fn bind(
        device: &wgpu::Device,
        pipeline: &wgpu::ComputePipeline,
        template: &wgpu::Buffer,
        batch: &Q12Batch,
        previous: Option<&Self>,
    ) -> Result<Self, CmGpuError> {
        // The image already admitted 48-byte slots and a 64-lane dispatch.
        let bytes = batch.capacity() as u64 * DELTA;
        let count = batch.active_count();
        let rays = batch.rays_buffer();
        Ok(validated(device, "cm camera range", || {
            let deltas = match previous {
                Some(old) if old.deltas.size() >= bytes => old.deltas.clone(),
                _ => device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("cm camera displacements"),
                    size: bytes,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
            };
            let entry = |binding, buffer, stride| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(count as u64 * stride),
                }),
            };
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cm active camera range"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: template.as_entire_binding(),
                    },
                    entry(1, &deltas, DELTA),
                    entry(2, rays, PACKET),
                ],
            });
            Self {
                deltas,
                rays: rays.clone(),
                count,
                bindings,
            }
        })?)
    }
}

impl WideCameraUpload {
    /// Compile once and bind to the material image on its creating device.
    pub fn new(device: &wgpu::Device, pass: &WideMaterialPass) -> Result<Self, CmGpuError> {
        if pass.trace.batch.is_direct() {
            return Err(CmGpuError::CameraFormat);
        }
        let label = Some("cm camera expansion");
        let (pipeline, template) = validated(device, "cm camera expansion", || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label,
                source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label,
                layout: None,
                module: &module,
                entry_point: Some("cm_expand_camera"),
                compilation_options: Default::default(),
                cache: None,
            });
            let template = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cm shared camera packet"),
                size: PACKET,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            (pipeline, template)
        })?;
        let active = Active::bind(device, &pipeline, &template, &pass.trace.batch, None)?;
        Ok(Self {
            pipeline,
            template,
            active,
        })
    }

    /// Retain sufficient storage and stage the new range before replacing
    /// the binding. Changes of snapshot alone require no rebind.
    pub fn rebind(
        &mut self,
        device: &wgpu::Device,
        pass: &WideMaterialPass,
    ) -> Result<(), CmGpuError> {
        let batch = &pass.trace.batch;
        if batch.is_direct() {
            return Err(CmGpuError::CameraFormat);
        }
        if !self.active.matches(batch) {
            self.active = Active::bind(
                device,
                &self.pipeline,
                &self.template,
                batch,
                Some(&self.active),
            )?;
        }
        Ok(())
    }

    /// Upload a shared origin and work cap plus signed Q12 tick displacements
    /// in image order. The template displacement and fourth input lanes are
    /// ignored. Traversal validates the expanded segments as usual.
    ///
    /// Follow with [`WideMaterialPass::trace_uploaded`] and
    /// [`WideMaterialPass::record_materials`] in this encoder. Stale bindings
    /// and length errors are rejected before any queue or encoder writes.
    pub fn write_and_expand(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        pass: &mut WideMaterialPass,
        template: WideRayQ12,
        deltas: &[[i32; 4]],
    ) -> Result<(), CmGpuError> {
        if !self.active.matches(&pass.trace.batch) {
            return Err(CmGpuError::CameraBinding);
        }
        if deltas.len() != self.active.count {
            return Err(CmGpuError::BatchCount);
        }
        queue.write_buffer(&self.template, 0, bytemuck::bytes_of(&template));
        queue.write_buffer(&self.active.deltas, 0, bytemuck::cast_slice(deltas));
        {
            let mut compute = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("cm camera expansion"),
                timestamp_writes: None,
            });
            compute.set_pipeline(&self.pipeline);
            compute.set_bind_group(0, &self.active.bindings, &[]);
            compute.dispatch_workgroups(self.active.count.div_ceil(64) as u32, 1, 1);
        }
        pass.trace.batch.expanded();
        pass.trace.input_changed();
        Ok(())
    }
}

#[test]
fn camera_expansion_matches_the_q12_packet_and_displacement_layouts() {
    let module = naga::front::wgsl::parse_str(SOURCE)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(SOURCE)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
    assert_eq!(module.entry_points[0].workgroup_size, [64, 1, 1]);
    let binding = |slot| {
        module
            .global_variables
            .iter()
            .find(|(_, v)| {
                v.binding
                    .as_ref()
                    .is_some_and(|b| b.group == 0 && b.binding == slot)
            })
            .unwrap()
            .1
            .ty
    };
    let naga::TypeInner::Struct { members, span } = &module.types[binding(0)].inner else {
        panic!("expected a camera packet")
    };
    assert_eq!(u64::from(*span), PACKET);
    assert_eq!(
        members.iter().map(|m| m.offset).collect::<Vec<_>>(),
        [0, 12, 16, 28, 32, 44]
    );
    for (slot, bytes) in [(1, DELTA), (2, PACKET)] {
        let naga::TypeInner::Array { base, stride, .. } = &module.types[binding(slot)].inner else {
            panic!("expected a camera array")
        };
        assert_eq!(u64::from(*stride), bytes);
        if slot == 2 {
            assert_eq!(*base, binding(0));
        }
    }
}
