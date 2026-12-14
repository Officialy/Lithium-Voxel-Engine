//! Fullscreen presentation of an already-composited display-referred image.

use lithium_render::present::composite_encodes_srgb;

/// Color-only input deliberately preserves emission in known-air pixels.
pub(super) struct ColorPresenter {
    pipeline: wgpu::RenderPipeline,
    image: wgpu::BindGroup,
}

impl ColorPresenter {
    /// Compile the color-only fragment entry matching the target's transfer function.
    pub(super) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        color: &wgpu::TextureView,
    ) -> Result<Self, lithium_render::ShaderError> {
        lithium_render::shader::validated(device, "cm composite present", || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cm composite present"),
                source: wgpu::ShaderSource::Wgsl(
                    include_str!("../../shaders/cm_present.wgsl").into(),
                ),
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cm composite present"),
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
                    entry_point: Some(if composite_encodes_srgb(format) {
                        "fs_display"
                    } else {
                        "fs_linear"
                    }),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            });
            let image = bind(device, &pipeline, color);
            Self { pipeline, image }
        })
    }

    /// Stage a new image binding while retaining the compiled presentation pipeline.
    pub(super) fn with_image(
        &self,
        device: &wgpu::Device,
        color: &wgpu::TextureView,
    ) -> Result<Self, lithium_render::ShaderError> {
        lithium_render::shader::validated(device, "cm composite rebind", || Self {
            pipeline: self.pipeline.clone(),
            image: bind(device, &self.pipeline, color),
        })
    }

    /// Scale the retained image across the target without reading geometry status.
    pub(super) fn record(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cm composite present"),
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
        pass.set_bind_group(0, &self.image, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    color: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm composite present"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(color),
        }],
    })
}
