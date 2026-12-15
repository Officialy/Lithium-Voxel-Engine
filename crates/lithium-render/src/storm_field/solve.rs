use super::*;
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

impl GpuField {
    /// Allocate checked retained resources for one immutable CPU-authored problem.
    /// Shader, binding and driver compilation errors are returned through the
    /// renderer's validation scopes, without uncaptured validation callbacks.
    pub fn new(device: &wgpu::Device, problem: PreparedField) -> Result<Self, FieldGpuError> {
        let limits = device.limits();
        let largest_storage = (std::mem::size_of_val(problem.nodes.as_slice())
            .max(problem.faces.len().max(1) * size_of::<u32>()))
            as u64;
        let uniform_bytes = size_of::<FieldParams>() as u64;
        if largest_storage.max(uniform_bytes) > limits.max_buffer_size
            || largest_storage > limits.max_storage_buffer_binding_size
            || uniform_bytes > limits.max_uniform_buffer_binding_size
            || limits.max_bind_groups < 1
            || limits.max_bindings_per_bind_group < 6
            || limits.max_uniform_buffers_per_shader_stage < 1
            || limits.max_storage_buffers_per_shader_stage < 5
            || limits.max_buffers_and_acceleration_structures_per_shader_stage < 6
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_compute_workgroup_size_x < 64
            || limits.max_compute_workgroup_size_y < 1
            || limits.max_compute_workgroup_size_z < 1
            || problem.cells().div_ceil(64) > limits.max_compute_workgroups_per_dimension as usize
        {
            return Err(FieldGpuError::Admission(
                "device buffer/binding/dispatch limits",
            ));
        }
        // The helper may retry a driver-internal compilation failure. Borrow
        // the immutable problem and create fresh resources on each attempt;
        // move the problem into the owner only after validation succeeds.
        let (values, readback, bindings, relax, floating, scatter) =
            crate::shader::validated(device, "normalized storm field", || {
                let storage = wgpu::BufferUsages::STORAGE;
                let make = |label, contents: &[u8], usage| {
                    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(label),
                        contents,
                        usage,
                    })
                };
                let params = make(
                    "storm field parameters",
                    bytemuck::bytes_of(&problem.params),
                    wgpu::BufferUsages::UNIFORM,
                );
                let nodes = make(
                    "storm field nodes",
                    bytemuck::cast_slice(&problem.nodes),
                    storage,
                );
                let faces = make(
                    "storm field conductor faces",
                    bytemuck::cast_slice(if problem.faces.is_empty() {
                        &[0u32]
                    } else {
                        &problem.faces
                    }),
                    storage,
                );
                let floating = make("storm field conductor voltage", &[0; 4], storage);
                let values: [wgpu::Buffer; 2] = std::array::from_fn(|_| {
                    make(
                        "storm field potential",
                        bytemuck::cast_slice(&problem.initial),
                        storage | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                    )
                });
                let readback = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("storm field readback"),
                    size: (problem.cells() * 4) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                let entries: Vec<_> = (0..6)
                    .map(|binding| wgpu::BindGroupLayoutEntry {
                        binding,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        count: None,
                        ty: wgpu::BindingType::Buffer {
                            ty: if binding == 0 {
                                wgpu::BufferBindingType::Uniform
                            } else {
                                wgpu::BufferBindingType::Storage {
                                    read_only: binding != 3 && binding != 5,
                                }
                            },
                            has_dynamic_offset: false,
                            min_binding_size: NonZeroU64::new(match binding {
                                0 => size_of::<FieldParams>() as u64,
                                1 => size_of::<FieldNode>() as u64,
                                _ => size_of::<u32>() as u64,
                            }),
                        },
                    })
                    .collect();
                let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("storm field layout"),
                    entries: &entries,
                });
                let bindings: [wgpu::BindGroup; 2] = std::array::from_fn(|parity| {
                    let buffers = [
                        &params,
                        &nodes,
                        &values[parity],
                        &values[1 - parity],
                        &faces,
                        &floating,
                    ];
                    let entries: Vec<_> = buffers
                        .iter()
                        .enumerate()
                        .map(|(i, buffer)| wgpu::BindGroupEntry {
                            binding: i as u32,
                            resource: buffer.as_entire_binding(),
                        })
                        .collect();
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("storm field ping-pong"),
                        layout: &layout,
                        entries: &entries,
                    })
                });
                let pipeline_layout =
                    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("storm field pipelines"),
                        bind_group_layouts: &[Some(&layout)],
                        immediate_size: 0,
                    });
                let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("normalized storm field"),
                    source: wgpu::ShaderSource::Wgsl(
                        include_str!("../../shaders/storm_field.wgsl").into(),
                    ),
                });
                let pipeline = |entry| {
                    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(entry),
                        layout: Some(&pipeline_layout),
                        module: &shader,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        cache: None,
                    })
                };
                (
                    values,
                    readback,
                    bindings,
                    pipeline("relax"),
                    pipeline("solve_floating"),
                    pipeline("scatter_floating"),
                )
            })?;
        Ok(Self {
            problem,
            values,
            readback,
            bindings,
            relax,
            floating,
            scatter,
        })
    }

    /// Admitted immutable problem and its retained-buffer accounting.
    pub fn problem(&self) -> &PreparedField {
        &self.problem
    }

    /// Reset, submit exactly `sweeps` weighted-Jacobi sweeps, then wait and verify.
    ///
    /// Zero sweeps measures the quantized initial state. A false convergence flag
    /// is a valid bounded result and must never be admitted as a solved growth field.
    pub fn solve_blocking(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sweeps: usize,
        tolerance_v: f64,
    ) -> Result<FieldGpuReadback, FieldGpuError> {
        if sweeps > self.problem.limits.sweeps || !tolerance_v.is_finite() || tolerance_v <= 0.0 {
            return Err(FieldGpuError::Admission("sweep or tolerance request"));
        }
        queue.write_buffer(
            &self.values[0],
            0,
            bytemuck::cast_slice(&self.problem.initial),
        );
        let groups = self.problem.cells().div_ceil(64) as u32;
        // Limit the command-buffer size independently of the total job cap.
        for first in (0..sweeps).step_by(64) {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("storm field chunk"),
            });
            for sweep in first..(first + 64).min(sweeps) {
                let binding = &self.bindings[sweep % 2];
                record(&mut encoder, &self.relax, binding, groups);
                if !self.problem.faces.is_empty() {
                    record(&mut encoder, &self.floating, binding, 1);
                    record(&mut encoder, &self.scatter, binding, groups);
                }
            }
            queue.submit([encoder.finish()]);
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("storm field readback"),
        });
        encoder.copy_buffer_to_buffer(
            &self.values[sweeps % 2],
            0,
            &self.readback,
            0,
            (self.problem.cells() * 4) as u64,
        );
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        self.readback.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| FieldGpuError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| FieldGpuError::Readback(e.to_string()))?
            .map_err(|e| FieldGpuError::Readback(e.to_string()))?;
        let potentials_v = {
            let view = self
                .readback
                .slice(..)
                .get_mapped_range()
                .map_err(|e| FieldGpuError::Readback(e.to_string()))?;
            view.as_chunks::<4>()
                .0
                .iter()
                .map(|b| f64::from(f32::from_le_bytes(*b)) * self.problem.scale_v)
                .collect::<Vec<_>>()
        };
        self.readback.unmap();
        let report = self.problem.verify(&potentials_v, sweeps, tolerance_v)?;
        Ok(FieldGpuReadback {
            potentials_v,
            report,
        })
    }
}

fn record(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    bindings: &wgpu::BindGroup,
    groups: u32,
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("storm field sweep"),
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bindings, &[]);
    pass.dispatch_workgroups(groups, 1, 1);
}
