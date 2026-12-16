//! Present one immutable view of the active wide material image. Style changes
//! reuse the recorded hits, points, albedo and status images.

use glam::{IVec3, Vec3};
use lithium_render::cm_gpu::{CmHit, CmSurfacePoint, WideMaterialPass};
use lithium_render::present::composite_encodes_srgb;
use lithium_render::shader::ShaderLoader;

/// Per-draw controls. Positions and split planes are window-local.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Show metre markings on the layered plane.
    pub grid: bool,
    /// B06 clay material ID, zero on scenes without a masonry finish.
    pub brick: u32,
    /// Shaded, albedo, entry normal or probe heat map, respectively.
    pub mode: u32,
    /// B06 partition plane in cm. Zero disables the two-wing tint.
    pub split_x: u32,
    /// Camera position in Q12 ticks.
    pub eye: IVec3,
    /// Draw an open reticle around the centre pick.
    pub crosshair: bool,
    /// Coefficients for ray height at (NDC x, NDC y, 1), with NDC y upward.
    pub sky: Vec3,
}

/// Uniform twin of `Showcase` in cm_showcase.wgsl.
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Showcase {
    eye: [i32; 3],
    split_x: u32,
    sky: [f32; 3],
    mode: u32,
    surface: [u32; 2],
    crosshair: u32,
    display_target: u32,
    finish: [u32; 4],
}

const _: () = assert!(size_of::<Showcase>() == 64);

/// One fullscreen triangle with an immutable pipeline for its target format.
pub struct Present {
    pipeline: wgpu::RenderPipeline,
    inputs: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    display_target: bool,
}

fn shader() -> String {
    ShaderLoader::embedded_only()
        .load("cm_showcase.wgsl")
        .expect("the embedded showcase shader and its presentation helpers must be present")
}

impl Present {
    /// Draw directly from the active wide trace without a readback or a second trace.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        pass: &WideMaterialPass,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cm showcase"),
            source: wgpu::ShaderSource::Wgsl(shader().into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cm showcase"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_showcase"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cm showcase style"),
            size: size_of::<Showcase>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inputs = bind(device, &pipeline, &uniform, pass);
        Self {
            pipeline,
            inputs,
            uniform,
            display_target: composite_encodes_srgb(format),
        }
    }

    /// Refresh texture views and the active storage ranges after an image resize.
    pub fn rebind(&mut self, device: &wgpu::Device, pass: &WideMaterialPass) {
        self.inputs = bind(device, &self.pipeline, &self.uniform, pass);
    }

    /// Write style once per submission. The target must cover its full base mip.
    pub fn record(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        style: Style,
    ) {
        let size = target.texture().size();
        let data = Showcase {
            eye: style.eye.to_array(),
            split_x: style.split_x,
            sky: style.sky.to_array(),
            mode: style.mode,
            surface: [size.width, size.height],
            crosshair: style.crosshair.into(),
            display_target: self.display_target.into(),
            finish: [style.grid.into(), style.brick, 0, 0],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&data));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cm showcase"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.inputs, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    uniform: &wgpu::Buffer,
    pass: &WideMaterialPass,
) -> wgpu::BindGroup {
    let count = u64::from(pass.size().x) * u64::from(pass.size().y);
    let active = |binding, buffer, stride| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: wgpu::BufferSize::new(count * stride),
        }),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm showcase inputs"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(pass.color_view()),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(pass.status_view()),
            },
            // Binding 2 belongs to the shared indexed presenter.
            active(3, pass.hits_buffer(), size_of::<CmHit>() as u64),
            active(4, pass.points_buffer(), size_of::<CmSurfacePoint>() as u64),
            wgpu::BindGroupEntry {
                binding: 5,
                resource: uniform.as_entire_binding(),
            },
        ],
    })
}

#[test]
fn showcase_shader_matches_the_wide_bindings_and_style_layout() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    use std::mem::offset_of;

    let source = shader();
    let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| {
        panic!("{}", e.emit_to_string(&source));
    });
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap();
    let fragment = module
        .entry_points
        .iter()
        .position(|e| e.name == "fs_showcase")
        .unwrap();
    let inputs = info.get_entry_point(fragment);
    let mut bindings: Vec<_> = module
        .global_variables
        .iter()
        .filter(|(id, _)| !inputs[*id].is_empty())
        .map(|(_, variable)| variable.binding.as_ref().unwrap().binding)
        .collect();
    bindings.sort_unstable();
    assert_eq!(bindings, [0, 1, 3, 4, 5]);
    for (name, size) in [
        ("CmHit", size_of::<CmHit>()),
        ("CmSurfacePoint", size_of::<CmSurfacePoint>()),
        ("Showcase", size_of::<Showcase>()),
    ] {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some(name))
            .unwrap();
        let naga::TypeInner::Struct { span, members } = &ty.inner else {
            panic!("{name} should be a struct");
        };
        assert_eq!(*span as usize, size, "{name}");
        if name == "Showcase" {
            let offsets: Vec<_> = members.iter().map(|m| m.offset as usize).collect();
            assert_eq!(
                offsets,
                [
                    offset_of!(Showcase, eye),
                    offset_of!(Showcase, split_x),
                    offset_of!(Showcase, sky),
                    offset_of!(Showcase, mode),
                    offset_of!(Showcase, surface),
                    offset_of!(Showcase, crosshair),
                    offset_of!(Showcase, display_target),
                    offset_of!(Showcase, finish),
                ]
            );
        }
    }
}
