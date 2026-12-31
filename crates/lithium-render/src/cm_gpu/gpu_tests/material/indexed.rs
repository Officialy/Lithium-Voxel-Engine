//! Synthetic records exercise errors that a correct upstream tracer cannot emit.

use super::*;
use bytemuck::Zeroable;
use wgpu::util::DeviceExt;

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_indexed_material_rejects_malformed_hit_point_pairs() {
    let Software { device, queue } = q12_software();
    let status = CmStatus::Hit as u32;
    let hit = CmHit {
        status,
        material: 255,
        t_num: 1,
        t_den: 2,
        normal: [-1, 0, 1],
        ..CmHit::zeroed()
    };
    let point = CmSurfacePoint {
        position_q12: [0, 123, 4096],
        status,
        normal: hit.normal,
        material: hit.material,
    };
    let mut pairs = vec![(hit, point)];
    for material in [0, 256, u32::MAX] {
        pairs.push((
            CmHit { material, ..hit },
            CmSurfacePoint { material, ..point },
        ));
    }
    pairs.extend([
        (
            hit,
            CmSurfacePoint {
                material: 23,
                ..point
            },
        ),
        (
            hit,
            CmSurfacePoint {
                position_q12: [1, 123, 4096],
                ..point
            },
        ),
        (
            hit,
            CmSurfacePoint {
                normal: [1, 0, 1],
                ..point
            },
        ),
        (hit, CmSurfacePoint { status: 0, ..point }),
        (CmHit { pad: 1, ..hit }, point),
        (CmHit { t_den: 0, ..hit }, point),
    ]);
    let invalid_end = pairs.len();
    for status in [0, 2, 3, 4, 5, 6, u32::MAX] {
        pairs.push((CmHit { status, ..hit }, point));
    }

    let (hits, points): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    let storage = |contents| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let hits = storage(bytemuck::cast_slice(&hits));
    let points = storage(bytemuck::cast_slice(&points));
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(material_shader_source().into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("cm_indexed_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let size = UVec2::new(pairs.len() as u32, 1);
    let texture = diagnostic::image_texture(&device, size, "index test", DIAGNOSTIC_STATUS_FORMAT);
    let view = texture.create_view(&Default::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: hits.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&view),
            },
        ],
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    {
        let mut pass = cmd.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size.x.div_ceil(8), 1, 1);
    }
    queue.submit([cmd.finish()]);
    let actual = crate::readback::read_texture_u32(&device, &queue, &texture).unwrap();
    let table = CmMaterialTable::new(RegistryKey([1; 32]), [[255; 4]; 256]);
    assert_eq!(actual.len(), pairs.len());
    for (i, (h, p)) in pairs.into_iter().enumerate() {
        let flags = material_pixel(h, p, &table).status_flags;
        if (1..invalid_end).contains(&i) {
            assert_ne!(flags & DIAGNOSTIC_MALFORMED, 0);
        }
        let id = if i == 0 { 255 } else { 0 };
        assert_eq!(actual[i], flags | (id << MATERIAL_ID_SHIFT), "pair {i}");
    }
    eprintln!(
        "Indexed material validation: {} synthetic pairs",
        actual.len()
    );
}
