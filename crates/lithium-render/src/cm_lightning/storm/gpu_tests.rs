//! Opt-in transport parity, run only while owning the exclusive GPU slot.

use super::super::{CmLightningPass, LightningEnergy, lightning_pixel};
use super::*;
use crate::cm_gpu::{CmMaterialTable, CmRayQ12, PackedSnapshot, SnapshotGpu, surface_point};
use bytemuck::Zeroable;
use glam::UVec2;
use lithium_core::cm_tree::ExportLimits;

#[test]
#[ignore = "requires exclusive software Vulkan access"]
fn cached_cloud_and_voxel_surface_flash_match_cpu_in_open_and_blocked_scenes() {
    let (device, queue) = super::super::gpu_tests::software();
    let lightning = tests::prepared();
    let config = tests::config();
    let (open, blocked, unknown) = tests::worlds();
    let size = UVec2::new(4, 1);
    let (surface, _) = tests::surface();
    let rays = [
        surface,
        CmRayQ12 {
            cell: [0, 250, 256],
            displacement_q12: [500 * 4096, 0, 0],
            work: 8192,
            ..CmRayQ12::zeroed()
        },
        CmRayQ12 {
            cell: [0, 300, 256],
            displacement_q12: [500 * 4096, 0, 0],
            work: 8192,
            ..CmRayQ12::zeroed()
        },
        CmRayQ12 {
            cell: [0, 490, 256],
            displacement_q12: [500 * 4096, 0, 0],
            work: 8192,
            ..CmRayQ12::zeroed()
        },
    ];
    for snapshot in [&open, &blocked, &unknown] {
        let packed = PackedSnapshot::new(
            &snapshot
                .export(
                    lightning.window(),
                    ExportLimits {
                        roots: 1,
                        branches: 8192,
                        child_refs: 65_536,
                        leaves: 8192,
                        leaf_bytes: 1 << 20,
                    },
                )
                .unwrap(),
            1 << 20,
        )
        .unwrap();
        let upload = SnapshotGpu::new(&device, &packed).unwrap();
        let mut colors = [[0; 4]; 256];
        colors[1] = [30, 40, 50, 255];
        let table = CmMaterialTable::new(snapshot.registry(), colors);
        let mut pass = CmLightningPass::new_with_transport(
            &device, &upload, &table, size, 4, 1024, &lightning, config,
        )
        .unwrap();
        let mut oracle = StormReference::new(
            PreparedStormTransport::new(&lightning, size, config).unwrap(),
            |r| tests::trace(snapshot, r),
        )
        .unwrap();
        let mut previous = None;
        for power in [0.5, 0.25, 0.0, 0.5] {
            let energy = [LightningEnergy {
                value: power,
                reserved: [0; 3],
            }];
            let mut encoder = device.create_command_encoder(&Default::default());
            if previous.is_none() {
                pass.write_and_record(&queue, &mut encoder, &rays, &energy)
                    .unwrap();
            } else {
                assert!(pass.record_exposure(&queue, &mut encoder, &energy).unwrap());
            }
            queue.submit([encoder.finish()]);
            let observed =
                crate::readback::read_texture_rgba8(&device, &queue, pass.color_texture()).unwrap();
            let base =
                crate::readback::read_texture_rgba8(&device, &queue, pass.material_texture())
                    .unwrap();
            let statuses = status(&device, &queue, pass.transport_status_buffer().unwrap());
            let hits = upload.trace_q12(&device, &queue, &rays).unwrap();
            oracle.write_exposure(&energy).unwrap();
            let mut style = lightning.style();
            style.surface_gain_cm2 = 0.0;
            for (i, (&ray, &hit)) in rays.iter().zip(&hits).enumerate() {
                let original: [u8; 4] = base[4 * i..4 * i + 4].try_into().unwrap();
                let plasma = lightning_pixel(
                    original,
                    ray,
                    hit,
                    surface_point(ray, hit),
                    lightning.segments(),
                    &energy,
                    style,
                );
                let (expected, uncertainty) =
                    oracle.pixel(plasma, ray, hit, surface_point(ray, hit), |r| {
                        tests::trace(snapshot, r)
                    });
                for c in 0..4 {
                    assert!(
                        observed[4 * i + c].abs_diff(expected[c]) <= 2,
                        "power={power} pixel={i} channel={c}: observed {:?}, expected {expected:?}",
                        &observed[4 * i..4 * i + 4]
                    );
                }
                assert_eq!(statuses[i], uncertainty.0, "power={power} pixel={i}");
            }
            if power == 0.0 {
                assert_eq!(observed, base);
            }
            if let Some(first) = previous.as_ref() {
                if power == 0.5 {
                    assert_eq!(&observed, first, "cached replay must be deterministic");
                }
            } else {
                previous = Some(observed);
            }
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        assert!(
            !pass
                .record_exposure(
                    &queue,
                    &mut encoder,
                    &[LightningEnergy {
                        value: 0.5,
                        reserved: [0; 3]
                    }]
                )
                .unwrap()
        );
        queue.submit([encoder.finish()]);
    }
}

fn status(device: &wgpu::Device, queue: &wgpu::Queue, source: &wgpu::Buffer) -> Vec<u32> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("storm status fixture readback"),
        size: source.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(source, 0, &buffer, 0, source.size());
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv().unwrap().unwrap();
    let bytes = buffer.get_mapped_range(..).unwrap();
    let values = bytemuck::cast_slice(&bytes).to_vec();
    drop(bytes);
    buffer.unmap();
    values
}
