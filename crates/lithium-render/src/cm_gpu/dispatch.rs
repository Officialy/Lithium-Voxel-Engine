use super::{CmGpuError, CmHit, CmRay, CmRayQ12, PackedSnapshot, shader_source, shader_source_q12};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::ExportWindow;
use wgpu::util::DeviceExt;

/// One owned immutable storage upload and its lookup/trace pipelines.
/// Synchronous queries serve validation; [`super::Q12Batch`] records reusable
/// queries into a caller-owned encoder without reading results back.
pub struct SnapshotGpu {
    pub(super) buffer: wgpu::Buffer,
    pub(super) layout: wgpu::BindGroupLayout,
    lookup: wgpu::ComputePipeline,
    trace: wgpu::ComputePipeline,
    pub(super) trace_q12: wgpu::ComputePipeline,
    window: ExportWindow,
    registry: RegistryKey,
    revision: u64,
}

impl SnapshotGpu {
    /// Upload a packed snapshot on a caller-owned device. This function
    /// never initializes an adapter or changes the active renderer.
    pub fn new(device: &wgpu::Device, packed: &PackedSnapshot) -> Result<Self, CmGpuError> {
        Self::upload(device, packed, packed.words())
    }

    /// Upload a new immutable snapshot on the same device, sharing this
    /// upload's query layout and compiled pipelines. Even identical contents
    /// get a distinct buffer. Rebind batches explicitly to use it. Earlier
    /// receipts continue to identify their original upload.
    pub fn with_snapshot(
        &self,
        device: &wgpu::Device,
        packed: &PackedSnapshot,
    ) -> Result<Self, CmGpuError> {
        Ok(Self {
            buffer: snapshot_buffer(device, packed.words())?,
            layout: self.layout.clone(),
            lookup: self.lookup.clone(),
            trace: self.trace.clone(),
            trace_q12: self.trace_q12.clone(),
            window: packed.window(),
            registry: packed.registry(),
            revision: packed.revision(),
        })
    }

    // Private raw-word seam allows corruption tests without exposing an
    // unchecked snapshot constructor to application code.
    pub(super) fn upload(
        device: &wgpu::Device,
        packed: &PackedSnapshot,
        words: &[u32],
    ) -> Result<Self, CmGpuError> {
        let buffer = snapshot_buffer(device, words)?;
        let (layout, lookup, trace, trace_q12) =
            crate::shader::validated(device, "cm snapshot", || {
                let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("cm snapshot query"),
                    entries: &[
                        crate::passes::storage_entry(0, true, 4),
                        crate::passes::storage_entry(1, true, 48),
                        crate::passes::storage_entry(2, false, 48),
                    ],
                });
                // Keep wgpu's checked runtime loop bounds enabled in this
                // untrusted-input validation path.
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("cm snapshot query"),
                    source: wgpu::ShaderSource::Wgsl(shader_source().into()),
                });
                let q12_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("cm snapshot Q12 trace"),
                    source: wgpu::ShaderSource::Wgsl(shader_source_q12().into()),
                });
                let pipeline_layout =
                    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("cm snapshot query"),
                        bind_group_layouts: &[Some(&layout)],
                        immediate_size: 0,
                    });
                let pipeline = |module, entry| {
                    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(entry),
                        layout: Some(&pipeline_layout),
                        module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        cache: None,
                    })
                };
                let lookup = pipeline(&module, "cm_lookup_main");
                let trace = pipeline(&module, "cm_trace_main");
                let trace_q12 = pipeline(&q12_module, "cm_trace_q12_main");
                (layout, lookup, trace, trace_q12)
            })?;
        Ok(Self {
            buffer,
            layout,
            lookup,
            trace,
            trace_q12,
            window: packed.window(),
            registry: packed.registry(),
            revision: packed.revision(),
        })
    }

    /// Query materials, including known air, with explicit pending/budget
    /// statuses. Use [`CmRay::lookup`] to construct zero-displacement inputs;
    /// raw input fields must still obey the bounded input contract.
    pub fn lookup(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: &[CmRay],
    ) -> Result<Vec<CmHit>, CmGpuError> {
        self.query(device, queue, input, &self.lookup)
    }

    /// Trace half-open bounded segments to their first non-air voxel.
    pub fn trace(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: &[CmRay],
    ) -> Result<Vec<CmHit>, CmGpuError> {
        self.query(device, queue, input, &self.trace)
    }

    /// Trace exact 1/4096 cm tick inputs. The returned rational parameter
    /// describes the supplied quantized segment, not an unrounded camera ray.
    pub fn trace_q12(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: &[CmRayQ12],
    ) -> Result<Vec<CmHit>, CmGpuError> {
        self.query(device, queue, input, &self.trace_q12)
    }

    /// Window metadata belonging to these exact owned GPU buffers.
    pub fn window(&self) -> ExportWindow {
        self.window
    }

    // Exact immutable storage identity for crate-owned composed Q12 queries.
    // No writable or raw-word snapshot constructor is exposed to applications.
    pub(crate) fn storage_buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    /// Registry metadata belonging to these exact owned GPU buffers.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// Revision metadata belonging to these exact owned GPU buffers.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn query<T: bytemuck::Pod>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: &[T],
        pipeline: &wgpu::ComputePipeline,
    ) -> Result<Vec<CmHit>, CmGpuError> {
        // Both input types have separately asserted 48-byte wire layouts.
        const { assert!(std::mem::size_of::<T>() == std::mem::size_of::<CmHit>()) };
        if input.is_empty() {
            return Ok(Vec::new());
        }
        let bytes = check_buffer(device, input.len(), 48)?;
        let groups = u32::try_from(input.len().div_ceil(64)).map_err(|_| CmGpuError::Overflow)?;
        if groups > device.limits().max_compute_workgroups_per_dimension {
            return Err(CmGpuError::DeviceLimit("compute workgroup count"));
        }
        let rays = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cm query input"),
            contents: bytemuck::cast_slice(input),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let hits = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cm query hits"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cm query readback"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cm snapshot batch"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: rays.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: hits.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bindings, &[]);
            pass.dispatch_workgroups(groups, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&hits, 0, &readback, 0, bytes);
        queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        readback.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = sender.send(result);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| CmGpuError::Readback(error.to_string()))?;
        receiver
            .recv()
            .map_err(|error| CmGpuError::Readback(error.to_string()))?
            .map_err(|error| CmGpuError::Readback(error.to_string()))?;
        let mapped = readback
            .slice(..)
            .get_mapped_range()
            .map_err(|error| CmGpuError::Readback(error.to_string()))?;
        let mut results = Vec::new();
        results
            .try_reserve_exact(input.len())
            .map_err(|_| CmGpuError::Allocation)?;
        results.extend_from_slice(bytemuck::cast_slice(&mapped));
        drop(mapped);
        readback.unmap();
        Ok(results)
    }
}

fn snapshot_buffer(device: &wgpu::Device, words: &[u32]) -> Result<wgpu::Buffer, CmGpuError> {
    check_buffer(device, words.len(), 4)?;
    Ok(
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cm snapshot v1"),
            contents: bytemuck::cast_slice(words),
            usage: wgpu::BufferUsages::STORAGE,
        }),
    )
}

fn check_buffer(device: &wgpu::Device, count: usize, stride: usize) -> Result<u64, CmGpuError> {
    let bytes = count.checked_mul(stride).ok_or(CmGpuError::Overflow)?;
    let bytes = u64::try_from(bytes).map_err(|_| CmGpuError::Overflow)?;
    let limits = device.limits();
    if bytes == 0
        || bytes > limits.max_buffer_size
        || bytes > limits.max_storage_buffer_binding_size
    {
        return Err(CmGpuError::DeviceLimit("storage buffer bytes"));
    }
    Ok(bytes)
}
