//! Small procedural-AABB fixture; no application renderer state is involved.

use super::Result;
use bytemuck::{Pod, Zeroable};
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

/// WGSL twin `RtAabb` in cm_rtx_fixture.wgsl, packed Vulkan build input.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct RtAabb {
    minimum: [f32; 3],
    maximum: [f32; 3],
}
/// WGSL twin `RtRay` in cm_rtx_fixture.wgsl.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct RtRay {
    origin_tmin: [f32; 4],
    direction_tmax: [f32; 4],
}
/// WGSL twin `RtResult` in cm_rtx_fixture.wgsl.
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
struct RtResult {
    kind: u32,
    primitive: u32,
    distance: f32,
    candidates: u32,
}
const _: () = {
    assert!(size_of::<RtAabb>() == 24);
    assert!(size_of::<RtRay>() == 32);
    assert!(size_of::<RtResult>() == 16);
};

const BOXES: [RtAabb; 2] = [
    RtAabb {
        minimum: [-1.0, -1.0, 2.0],
        maximum: [1.0, 1.0, 3.0],
    },
    RtAabb {
        minimum: [2.0, -1.0, 4.0],
        maximum: [3.0, 1.0, 5.0],
    },
];
const RAYS: [RtRay; 8] = [
    RtRay {
        origin_tmin: [0.0, 0.0, 0.0, 0.01],
        direction_tmax: [0.0, 0.0, 1.0, 10.0],
    },
    RtRay {
        origin_tmin: [2.5, 0.0, 0.0, 0.01],
        direction_tmax: [0.0, 0.0, 1.0, 10.0],
    },
    RtRay {
        origin_tmin: [5.0, 0.0, 0.0, 0.01],
        direction_tmax: [0.0, 0.0, 1.0, 10.0],
    },
    RtRay {
        origin_tmin: [0.0, 0.0, 10.0, 0.01],
        direction_tmax: [0.0, 0.0, -1.0, 10.0],
    },
    RtRay {
        origin_tmin: [0.0, 0.0, 0.0, 0.01],
        direction_tmax: [0.0, 0.0, 1.0, 1.5],
    },
    RtRay {
        origin_tmin: [0.0, 0.0, 2.5, 0.01],
        direction_tmax: [0.0, 0.0, 1.0, 10.0],
    },
    RtRay {
        origin_tmin: [0.0, 2.0, 0.0, 0.01],
        direction_tmax: [0.0, 0.0, 1.0, 10.0],
    },
    RtRay {
        origin_tmin: [-2.0, 0.0, 2.5, 0.01],
        direction_tmax: [1.0, 0.0, 0.0, 10.0],
    },
];
const SOURCE: &str = include_str!("cm_rtx_fixture.wgsl");

pub(super) struct Report {
    pub rays: usize,
    pub hits: usize,
    pub candidates: u32,
    pub max_parameter_error: f32,
}

pub(super) fn run(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Report> {
    let (bounds, rays, results, readback, blas, tlas, pipeline, group) =
        lithium_render::shader::validated(device, "procedural AABB acceptance", || {
            let bounds = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ray-query packed AABBs"),
                contents: bytemuck::cast_slice(&BOXES),
                usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::STORAGE,
            });
            let rays = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ray-query fixed rays"),
                contents: bytemuck::cast_slice(&RAYS),
                usage: wgpu::BufferUsages::STORAGE,
            });
            let results = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ray-query results"),
                size: (RAYS.len() * size_of::<RtResult>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let readback = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ray-query explicit acceptance readback"),
                size: results.size(),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let blas = device.create_blas(
                &wgpu::CreateBlasDescriptor {
                    label: Some("acceptance two AABBs"),
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                },
                wgpu::BlasGeometrySizeDescriptors::AABBs {
                    descriptors: vec![geometry()],
                },
            );
            let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
                label: Some("acceptance one identity instance"),
                max_instances: 1,
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            });
            tlas[0] = Some(wgpu::TlasInstance::new(
                &blas,
                [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                0,
                255,
            ));
            let storage = |binding, read_only, bytes| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only },
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(bytes),
                },
                count: None,
            };
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ray-query fixture"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::AccelerationStructure {
                            vertex_return: false,
                        },
                        count: None,
                    },
                    storage(1, true, 24),
                    storage(2, true, 32),
                    storage(3, false, 16),
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ray-query fixture"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("bounded procedural ray query"),
                source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("ray-query fixture"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("check"),
                compilation_options: Default::default(),
                cache: None,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ray-query fixture"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: tlas.as_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: bounds.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: rays.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: results.as_entire_binding(),
                    },
                ],
            });
            (bounds, rays, results, readback, blas, tlas, pipeline, group)
        })?;
    let size = geometry();
    let entry = wgpu::BlasBuildEntry {
        blas: &blas,
        geometry: wgpu::BlasGeometries::AabbGeometries(vec![wgpu::BlasAabbGeometry {
            size: &size,
            stride: size_of::<RtAabb>() as u64,
            aabb_buffer: &bounds,
            primitive_offset: 0,
        }]),
    };
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.build_acceleration_structures([&entry], [&tlas]);
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("hardware AABB acceptance"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&results, 0, &readback, 0, results.size());
    queue.submit([encoder.finish()]);
    if let Some(error) = pollster::block_on(validation.pop()) {
        return Err(error.to_string().into());
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    readback.map_async(wgpu::MapMode::Read, .., move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let bytes = readback.get_mapped_range(..)?;
    let observed: &[RtResult] = bytemuck::try_cast_slice(&bytes)
        .map_err(|_| "ray-query readback record alignment mismatch")?;
    let report = compare(observed)?;
    drop(bytes);
    readback.unmap();
    // Keep the input packets alive through the explicit completion/readback.
    drop(rays);
    Ok(report)
}

fn geometry() -> wgpu::BlasAABBGeometrySizeDescriptor {
    wgpu::BlasAABBGeometrySizeDescriptor {
        primitive_count: BOXES.len() as u32,
        flags: wgpu::AccelerationStructureGeometryFlags::empty(),
    }
}

fn compare(observed: &[RtResult]) -> Result<Report> {
    if observed.len() != RAYS.len() {
        return Err("ray-query readback count mismatch".into());
    }
    let mut report = Report {
        rays: RAYS.len(),
        hits: 0,
        candidates: 0,
        max_parameter_error: 0.0,
    };
    for (index, (&ray, result)) in RAYS.iter().zip(observed).enumerate() {
        let expected = cpu(ray);
        if result.kind > 1 || result.candidates >= 64 {
            return Err(format!("unresolved hardware query {index}: {result:?}").into());
        }
        if result.kind != expected.kind || result.primitive != expected.primitive {
            return Err(format!("hardware query {index}: {result:?}, CPU {expected:?}").into());
        }
        if !result.distance.is_finite() {
            return Err(format!("nonfinite hardware result {index}").into());
        }
        let error = (result.distance - expected.distance).abs();
        if error > 1e-5 {
            return Err(format!("hardware parameter error {error} at query {index}").into());
        }
        report.hits += usize::from(result.kind == 1);
        report.candidates += result.candidates;
        report.max_parameter_error = report.max_parameter_error.max(error);
    }
    Ok(report)
}

fn cpu(ray: RtRay) -> RtResult {
    let mut result = RtResult {
        kind: 0,
        primitive: u32::MAX,
        distance: 0.0,
        candidates: 0,
    };
    let mut closest = f64::from(ray.direction_tmax[3]);
    for (primitive, bounds) in BOXES.iter().enumerate() {
        let mut enter = f64::from(ray.origin_tmin[3]);
        let mut exit = closest;
        let mut valid = true;
        for axis in 0..3 {
            let origin = f64::from(ray.origin_tmin[axis]);
            let direction = f64::from(ray.direction_tmax[axis]);
            if direction == 0.0 {
                valid &= origin >= f64::from(bounds.minimum[axis])
                    && origin <= f64::from(bounds.maximum[axis]);
            } else {
                let a = (f64::from(bounds.minimum[axis]) - origin) / direction;
                let b = (f64::from(bounds.maximum[axis]) - origin) / direction;
                enter = enter.max(a.min(b));
                exit = exit.min(a.max(b));
                valid &= enter <= exit;
            }
        }
        if valid && enter < closest {
            closest = enter;
            result.kind = 1;
            result.primitive = primitive as u32;
            result.distance = enter as f32;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_query_source_validates_and_packed_aabb_abi_matches() {
        let module = naga::front::wgsl::parse_str(SOURCE)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SOURCE)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::RAY_QUERY,
        )
        .validate(&module)
        .unwrap();
        for (name, size) in [("RtAabb", 24), ("RtRay", 32), ("RtResult", 16)] {
            let (_, ty) = module
                .types
                .iter()
                .find(|(_, ty)| ty.name.as_deref() == Some(name))
                .unwrap();
            assert!(matches!(ty.inner, naga::TypeInner::Struct { span, .. } if span == size));
        }
    }

    #[test]
    fn fixture_has_hits_misses_inside_and_bounded_segment_cases() {
        let results = RAYS.map(cpu);
        assert_eq!(results.map(|r| r.kind), [1, 1, 0, 1, 0, 1, 0, 1]);
        let report = compare(&results).unwrap();
        assert_eq!((report.rays, report.hits), (8, 5));
        assert_eq!(results[5].distance, 0.01);
        assert_eq!(results[7].distance, 1.0);
        let mut budget = results;
        budget[0].kind = 2;
        assert!(compare(&budget).is_err());
    }
}
