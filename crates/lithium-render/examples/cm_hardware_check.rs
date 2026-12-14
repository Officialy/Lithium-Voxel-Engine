//! Native Q12 and material parity check. Run with exclusive access and the exact
//! discrete Vulkan adapter name. This blocking capture measures no timings.

#[path = "support/cm_capture.rs"]
mod cm_capture;
#[path = "support/cm_colors.rs"]
mod cm_colors;
#[path = "support/cm_pack.rs"]
mod cm_pack;
#[path = "support/cm_perspective.rs"]
mod cm_perspective;
#[path = "support/cm_fixture.rs"]
mod cm_preview;
#[cfg(test)]
#[path = "support/cm_software.rs"]
mod cm_software;

use cm_preview::Result;
use glam::UVec2;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_tree::ExportWindow;
use lithium_render::cm_gpu::{
    CmHit, CmImageBatch, CmMaterialTable, CmStatus, CmSurfacePoint, SnapshotGpu, material_pixel,
    surface_point,
};
use lithium_render::readback::{read_texture_rgba8, read_texture_u32};

fn hardware_device(name: &str) -> Result<(wgpu::Device, wgpu::Queue)> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let mut matching = adapters.into_iter().filter(|adapter| {
        let info = adapter.get_info();
        info.backend == wgpu::Backend::Vulkan
            && info.device_type == wgpu::DeviceType::DiscreteGpu
            && info.name == name
    });
    let adapter = matching
        .next()
        .ok_or_else(|| format!("no discrete Vulkan adapter named {name:?}"))?;
    if matching.next().is_some() {
        return Err(format!("multiple discrete Vulkan adapters named {name:?}").into());
    }
    eprintln!("Hardware adapter: {:?}", adapter.get_info());
    let required_features = wgpu::Features::SHADER_INT64;
    if !adapter.features().contains(required_features) {
        return Err("selected adapter does not support SHADER_INT64".into());
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("cm native hardware parity"),
        required_features,
        ..Default::default()
    }))?;
    if !device.features().contains(required_features) {
        return Err("SHADER_INT64 was not enabled on the device".into());
    }
    let limits = device.limits();
    eprintln!(
        "Q12 surface SHADER_INT64 enabled: true\nDevice limits: storage binding {} bytes, buffer {} bytes, dispatch {} workgroups",
        limits.max_storage_buffer_binding_size,
        limits.max_buffer_size,
        limits.max_compute_workgroups_per_dimension,
    );
    Ok((device, queue))
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let name = args.next().and_then(|arg| arg.into_string().ok());
    let (Some(name), None) = (name, args.next()) else {
        return Err("usage: cm_hardware_check <exact discrete Vulkan adapter name>".into());
    };
    let (device, queue) = hardware_device(&name)?;
    verify_fixture(&device, &queue)
}

// Keep the CLI's discrete adapter selection separate from the isolated CPU
// test. Both exercise the same fixture, native arithmetic and readbacks.
fn verify_fixture(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<()> {
    let (world, _) = cm_preview::checked_world()?;
    let snapshot = world.snapshot();
    let window = ExportWindow::new(RegionKey::new([0; 3])?, [2; 3])?;
    let upload = SnapshotGpu::new(device, &cm_pack::pack(&snapshot, window)?)?;
    let size = UVec2::new(81, 61);
    let camera = cm_perspective::camera(window, [360, 675, 340], [0.125, 0.25, 0.5], size, 550.0)?;
    let mut samples = Vec::with_capacity((size.x * size.y) as usize);
    for y in 0..size.y {
        for x in 0..size.x {
            samples.push(camera.sample(UVec2::new(x, y), 8192)?);
        }
    }
    let packets: Vec<_> = samples.iter().map(|sample| sample.input).collect();
    let count = packets.len();
    let mut batch = CmImageBatch::new(device, &upload, size, count)?;
    let mut encoder = device.create_command_encoder(&Default::default());
    let receipt = batch.write_and_record(queue, &mut encoder, &packets)?;
    if !receipt.belongs_to(&upload) || receipt.count() != count {
        return Err("trace receipt does not match the uploaded fixture".into());
    }
    queue.submit([encoder.finish()]);
    let hit_buffer = batch.hits_buffer().clone();
    let hits = cm_capture::hits(device, queue, &hit_buffer, count)?;
    let [first, second] =
        cm_colors::colors().map(|rgba| CmMaterialTable::new(snapshot.registry(), rgba));
    let (point_buffer, points) = check_table(device, queue, &mut batch, &upload, &first, &hits)?;
    let (reused, after) = check_table(device, queue, &mut batch, &upload, &second, &hits)?;
    if batch.hits_buffer() != &hit_buffer
        || point_buffer != reused
        || points != after
        || hits != cm_capture::hits(device, queue, batch.hits_buffer(), count)?
    {
        return Err("changing the material table changed the retained trace or points".into());
    }
    let mut wide_products = 0;
    let mut hit_count = 0;
    for (index, sample) in samples.iter().enumerate() {
        let hit = hits[index];
        cm_perspective::compare_pixel(&snapshot, window, sample, hit)?;
        if points[index].status != hit.status || points[index] != surface_point(sample.input, hit) {
            return Err(format!("surface mismatch at sample {index}").into());
        }
        match hit.kind() {
            Some(CmStatus::Hit) => {
                hit_count += 1;
                for delta in sample.input.displacement_q12 {
                    if delta.unsigned_abs().checked_mul(hit.t_num).is_none() {
                        wide_products += 1;
                    }
                }
            }
            Some(CmStatus::Miss) => {}
            _ => return Err(format!("unresolved fixture sample {index}: {hit:?}").into()),
        }
    }
    if wide_products == 0 {
        return Err("fixture did not exercise products exceeding u32".into());
    }
    eprintln!(
        "Verified {count} Q12 results and surface records against the CPU, including \
         {hit_count} hits and {wide_products} component products exceeding u32. \
         Verified {} color/status pairs across two material tables.",
        2 * count
    );
    Ok(())
}

fn check_table(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    batch: &mut CmImageBatch,
    upload: &SnapshotGpu,
    table: &CmMaterialTable,
    hits: &[CmHit],
) -> Result<(wgpu::Buffer, Vec<CmSurfacePoint>)> {
    batch.prepare_material(device, table)?;
    let mut encoder = device.create_command_encoder(&Default::default());
    let receipt = batch.record_materials(&mut encoder)?;
    if !receipt.belongs_to(upload)
        || receipt.registry() != table.registry()
        || receipt.count() != hits.len()
    {
        return Err("material receipt does not match the traced fixture".into());
    }
    queue.submit([encoder.finish()]);

    let output = batch.material().ok_or("missing material output")?;
    let buffer = output.points_buffer();
    let points = cm_capture::records::<CmSurfacePoint>(device, queue, buffer, hits.len())?;
    let rgba = read_texture_rgba8(device, queue, output.color_texture())?;
    let flags = read_texture_u32(device, queue, output.status_texture())?;
    if rgba.len() != hits.len() * 4 || flags.len() != hits.len() {
        return Err("material capture does not cover the active trace".into());
    }
    for (i, &hit) in hits.iter().enumerate() {
        let expected = material_pixel(hit, points[i], table);
        if rgba[4 * i..4 * i + 4] != expected.rgba || flags[i] != expected.status_flags {
            return Err(format!("material mismatch at sample {i}").into());
        }
    }
    Ok((buffer.clone(), points))
}

#[test]
#[ignore = "requires an isolated CPU Vulkan driver with SHADER_INT64"]
fn native_fixture_on_software_vulkan() -> Result<()> {
    let required = wgpu::Features::SHADER_INT64;
    let (device, queue) = cm_software::software_device(required)?;
    let enabled = device.features().contains(required);
    eprintln!("CPU Vulkan fixture SHADER_INT64 enabled: {enabled}");
    assert!(enabled);
    verify_fixture(&device, &queue)
}
