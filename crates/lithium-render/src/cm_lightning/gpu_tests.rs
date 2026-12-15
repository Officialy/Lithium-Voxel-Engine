//! Deliberately ignored end-to-end software Vulkan parity checks.

use super::*;
use crate::cm_gpu::{CmMaterialTable, CmRayQ12, PackedSnapshot, SnapshotGpu, surface_point};
use bytemuck::Zeroable;
use glam::UVec2;
use lithium_atmosphere::lightning::{
    graph::{ChannelGraph, LeaderPolarity, NodeId},
    refinement::RefinementConfig,
};
use lithium_core::{
    centimetres::RegionKey,
    cm_store::RegistryKey,
    cm_tree::{CellBox, ExportLimits, TreeLimits, TreeWorld},
};

pub(super) fn software() -> (wgpu::Device, wgpu::Queue) {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: true,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .unwrap();
    assert_eq!(adapter.get_info().device_type, wgpu::DeviceType::Cpu);
    assert_eq!(adapter.get_info().backend, wgpu::Backend::Vulkan);
    eprintln!("lightning parity adapter: {:?}", adapter.get_info());
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("lightning parity"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        trace: wgpu::Trace::Off,
    }))
    .unwrap()
}

#[test]
#[ignore = "requires exclusive software Vulkan access"]
fn depth_clipped_channel_zero_copy_unknowns_and_exposure_reuse_match_cpu() {
    let (device, queue) = software();
    let window = tests::window();
    let mut graph = ChannelGraph::new([0; 3], [2.0, 0.5, 0.5], 0, 2).unwrap();
    graph
        .append(NodeId(0), [2.0, 3.5, 0.5], 1, LeaderPolarity::Positive)
        .unwrap();
    let prepared = PreparedLightning::new(
        &graph,
        &[tests::pulse()],
        window,
        RefinementConfig {
            depth: 0,
            ..Default::default()
        },
        LightningStyle {
            radius_cm: 1.0,
            surface_gain_cm2: 0.0,
            ..Default::default()
        },
        LightningLimits::default(),
    )
    .unwrap();
    let mut energy = [LightningEnergy::zeroed()];
    prepared
        .write_exposure(100_000, 116_667, &mut energy)
        .unwrap();
    let mut world = TreeWorld::new(
        RegistryKey([0x74; 32]),
        TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 8192,
            branches: 8192,
            regions: 1,
            edits: 10_000,
        },
    );
    let unknown = world.snapshot();
    world
        .fill_region(
            world.snapshot().revision(),
            RegionKey::new([0; 3]).unwrap(),
            0,
        )
        .unwrap();
    world
        .fill_box(
            world.snapshot().revision(),
            CellBox::new([150, 150, 0], [151, 250, 100]).unwrap(),
            1,
            100_000,
        )
        .unwrap();
    let known = world.snapshot();
    let size = UVec2::new(16, 1);
    let rays: Vec<_> = (0..16)
        .map(|i| CmRayQ12 {
            cell: [0, 50 + 20 * i, 50],
            fraction_q12: [2048, 2048, 0],
            displacement_q12: [400 * 4096, 0, 0],
            work: 8192,
            ..CmRayQ12::zeroed()
        })
        .collect();
    for snapshot in [&known, &unknown] {
        let packed = PackedSnapshot::new(
            &snapshot
                .export(
                    window,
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
        colors[1] = [30, 60, 90, 173];
        let table = CmMaterialTable::new(snapshot.registry(), colors);
        assert!(matches!(
            CmLightningPass::new(&device, &upload, &table, size, 16, 15, &prepared),
            Err(LightningError::Budget)
        ));
        let mut pass =
            CmLightningPass::new(&device, &upload, &table, size, 16, 1024, &prepared).unwrap();
        let mut encoder = device.create_command_encoder(&Default::default());
        assert!(matches!(
            pass.record_exposure(&queue, &mut encoder, &energy),
            Err(LightningError::Uninitialized)
        ));
        let receipt = pass
            .write_and_record(&queue, &mut encoder, &rays, &energy)
            .unwrap();
        assert!(receipt.belongs_to(&upload));
        queue.submit([encoder.finish()]);
        let rgba =
            crate::readback::read_texture_rgba8(&device, &queue, pass.color_texture()).unwrap();
        let base =
            crate::readback::read_texture_rgba8(&device, &queue, pass.material_texture()).unwrap();
        let hits = upload.trace_q12(&device, &queue, &rays).unwrap();
        let mut changed = 0;
        let mut blocked = 0;
        for (i, (&ray, &hit)) in rays.iter().zip(&hits).enumerate() {
            let original: [u8; 4] = base[4 * i..4 * i + 4].try_into().unwrap();
            let expected = lightning_pixel(
                original,
                ray,
                hit,
                surface_point(ray, hit),
                prepared.segments(),
                &energy,
                prepared.style(),
            );
            for channel in 0..4 {
                assert!(
                    rgba[4 * i + channel].abs_diff(expected[channel]) <= 1,
                    "pixel {i} channel {channel}: {:?} vs {expected:?}",
                    &rgba[4 * i..4 * i + 4]
                );
            }
            if rgba[4 * i..4 * i + 3] != original[..3] {
                changed += 1;
            }
            if hit.status == 1 {
                assert_eq!(&rgba[4 * i..4 * i + 4], original);
                blocked += 1;
            }
        }
        if snapshot.revision() == known.revision() {
            assert!(changed > 4);
            assert!(blocked > 4);
        } else {
            assert_eq!(changed, 0);
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        assert!(!pass.record_exposure(&queue, &mut encoder, &energy).unwrap());
        assert!(
            pass.record_exposure(&queue, &mut encoder, &[LightningEnergy::zeroed()])
                .unwrap()
        );
        queue.submit([encoder.finish()]);
        let zero =
            crate::readback::read_texture_rgba8(&device, &queue, pass.color_texture()).unwrap();
        assert_eq!(zero, base);
        let mut encoder = device.create_command_encoder(&Default::default());
        assert!(matches!(
            pass.record_exposure(
                &queue,
                &mut encoder,
                &[LightningEnergy {
                    value: f32::NAN,
                    reserved: [0; 3]
                }]
            ),
            Err(LightningError::Invalid)
        ));
        assert!(
            !pass
                .record_exposure(&queue, &mut encoder, &[LightningEnergy::zeroed()])
                .unwrap()
        );

        // Distinct owners can stage distinct exposures in one submission.
        // Their private buffers prevent the last upload replacing both images.
        if snapshot.revision() == known.revision() {
            let mut second =
                CmLightningPass::new(&device, &upload, &table, size, 16, 1024, &prepared).unwrap();
            let half = [LightningEnergy {
                value: energy[0].value * 0.25,
                reserved: [0; 3],
            }];
            pass.write_and_record(&queue, &mut encoder, &rays, &energy)
                .unwrap();
            second
                .write_and_record(&queue, &mut encoder, &rays, &half)
                .unwrap();
            queue.submit([encoder.finish()]);
            let first_bytes =
                crate::readback::read_texture_rgba8(&device, &queue, pass.color_texture()).unwrap();
            let second_bytes =
                crate::readback::read_texture_rgba8(&device, &queue, second.color_texture())
                    .unwrap();
            assert_ne!(first_bytes, second_bytes);
            for (i, (&ray, &hit)) in rays.iter().zip(&hits).enumerate() {
                let original = base[4 * i..4 * i + 4].try_into().unwrap();
                let expected = lightning_pixel(
                    original,
                    ray,
                    hit,
                    surface_point(ray, hit),
                    prepared.segments(),
                    &half,
                    prepared.style(),
                );
                for channel in 0..4 {
                    assert!(second_bytes[4 * i + channel].abs_diff(expected[channel]) <= 1);
                }
            }
            for malformed in [false, true] {
                let unavailable: Vec<_> = rays
                    .iter()
                    .copied()
                    .map(|mut ray| {
                        if malformed {
                            ray.pad0 = 1;
                        } else {
                            ray.work = 0;
                        }
                        ray
                    })
                    .collect();
                let mut encoder = device.create_command_encoder(&Default::default());
                pass.write_and_record(&queue, &mut encoder, &unavailable, &energy)
                    .unwrap();
                queue.submit([encoder.finish()]);
                let color =
                    crate::readback::read_texture_rgba8(&device, &queue, pass.color_texture())
                        .unwrap();
                let status =
                    crate::readback::read_texture_u32(&device, &queue, pass.status_texture())
                        .unwrap();
                assert!(color.iter().all(|&byte| byte == 0));
                let expected = if malformed { 5 } else { 3 };
                assert!(status.iter().all(|&flag| flag == expected));
            }
        }
    }
}
