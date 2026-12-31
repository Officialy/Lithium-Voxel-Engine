//! Wide material images and diagnostics of wide hits: table changes without
//! retracing, world-edge translation and same-window geometry updates.

use super::frame::capture::{HitReadback, ImageReadback, Pixels, destination, read_bytes};
use super::wide_frame::{LIMITS, WORDS, packets, row};
use super::*;
use glam::UVec2;

const SIZE: UVec2 = UVec2::new(7, 1);
const COUNT: usize = 7;

fn colors(shift: u8) -> [[u8; 4]; 256] {
    std::array::from_fn(|i| {
        let v = i as u8;
        [
            v.wrapping_add(shift),
            200 - v / 2,
            v.wrapping_mul(31),
            255 - shift,
        ]
    })
}

struct Image {
    hits: Vec<CmHit>,
    points: Vec<CmSurfacePoint>,
    material: Pixels,
    diagnostic: Pixels,
}

// Copy every output recorded into `encoder`, submit and read back.
fn finish(
    software: &Software,
    mut encoder: wgpu::CommandEncoder,
    pass: &WideMaterialPass,
    diagnostic: &CmDiagnostic,
) -> Image {
    let Software { device, queue } = software;
    diagnostic.record(&mut encoder, COUNT).unwrap();
    let hits = HitReadback::encode(device, &mut encoder, pass.hits_buffer(), COUNT);
    let bytes = COUNT as u64 * 32;
    let points = destination(device, bytes);
    encoder.copy_buffer_to_buffer(pass.points_buffer(), 0, &points, 0, bytes);
    let material = ImageReadback::encode(
        device,
        &mut encoder,
        pass.color_texture(),
        pass.status_texture(),
        SIZE,
    );
    let image = ImageReadback::encode(
        device,
        &mut encoder,
        diagnostic.color_texture(),
        diagnostic.status_texture(),
        SIZE,
    );
    queue.submit([encoder.finish()]);
    Image {
        hits: hits.read(device),
        points: read_bytes(device, &points)
            .as_chunks::<32>()
            .0
            .iter()
            .map(|bytes| bytemuck::pod_read_unaligned(bytes))
            .collect(),
        material: material.read(device),
        diagnostic: image.read(device),
    }
}

fn check(
    image: &Image,
    input: &[WideRayQ12],
    reference: &[CmHit],
    table: &CmMaterialTable,
    palette: &DiagnosticPalette,
) {
    assert_eq!(image.hits, reference);
    for (i, (&packet, &hit)) in input.iter().zip(reference).enumerate() {
        let point = image.points[i];
        assert_eq!(point, wide_surface_point(packet, hit), "point {i}");
        let material = wide_material_pixel(hit, point, table);
        assert_eq!(image.material.rgba[i], material.rgba, "material {i}");
        assert_eq!(image.material.flags[i], material.status_flags, "flags {i}");
        let shown = diagnostic_pixel(hit, UVec2::new(i as u32, 0), palette);
        assert_eq!(image.diagnostic.rgba[i], shown.rgba, "diagnostic {i}");
        assert_eq!(image.diagnostic.flags[i], shown.status_flags, "status {i}");
    }
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_wide_material_and_diagnostic_images() {
    let software = q12_software();
    let device = &software.device;
    let queue = &software.queue;
    let edge = WORLD_LIMIT_CM / 512;
    let near_grid = window([-12, -1, -1], [24, 1, 1]);
    let far_grid = window([edge - 24, edge - 1, -edge], [24, 1, 1]);
    let near_export = row(near_grid, 6).export(near_grid, LIMITS).unwrap();
    let near = WideSnapshotGpu::new(device, &near_export, WORDS);
    if !device.features().contains(wgpu::Features::SHADER_INT64) {
        assert!(matches!(near, Err(CmGpuError::Int64Required)));
        return;
    }
    let near = near.unwrap();
    let far_export = row(far_grid, 6).export(far_grid, LIMITS).unwrap();
    let edited_export = row(far_grid, 9).export(far_grid, LIMITS).unwrap();
    let far = near.with_snapshot(device, &far_export, WORDS).unwrap();
    let edited = near.with_snapshot(device, &edited_export, WORDS).unwrap();
    let key = near_export.registry();
    let table = CmMaterialTable::new(key, colors(0));
    let recolored = CmMaterialTable::new(key, colors(40));
    let foreign = CmMaterialTable::new(RegistryKey([0x77; 32]), colors(0));
    let palette = colors(9);

    assert!(matches!(
        WideMaterialPass::new(device, &near, &foreign, SIZE, COUNT),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    let mut pass = WideMaterialPass::new(device, &near, &table, SIZE, COUNT).unwrap();
    let diagnostic =
        CmDiagnostic::new(device, pass.hits_buffer(), COUNT, SIZE, &palette, COUNT).unwrap();
    let input = packets(near_grid);
    let reference = near.trace(device, queue, &input).unwrap();

    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        pass.record_materials(&mut encoder),
        Err(CmGpuError::MaterialUninitialized)
    ));
    let receipt = pass.write_and_record(queue, &mut encoder, &input).unwrap();
    let first = finish(&software, encoder, &pass, &diagnostic);
    assert!(receipt.belongs_to(&near) && receipt.count() == COUNT);
    check(&first, &input, &reference, &table, &palette);
    // The 20-root skip, the leaf voxel and the initial plane hit all
    // resolve to opaque colours; every other record is transparent.
    let opaque: Vec<_> = first.material.rgba.iter().map(|c| c[3] != 0).collect();
    assert_eq!(opaque, [true, true, false, false, false, true, false]);
    assert_eq!(first.material.rgba[1], colors(0)[6]);

    // A table change resolves the retained hits and points again.
    let hit_buffer = pass.hits_buffer().clone();
    pass.update_table(device, &recolored).unwrap();
    assert!(matches!(
        pass.update_table(device, &foreign),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    let mut encoder = device.create_command_encoder(&Default::default());
    let same = pass.record_materials(&mut encoder).unwrap();
    let recolor = finish(&software, encoder, &pass, &diagnostic);
    assert!(same.same_snapshot(&receipt) && pass.hits_buffer() == &hit_buffer);
    assert_eq!(
        (&recolor.hits, &recolor.points),
        (&first.hits, &first.points)
    );
    check(&recolor, &input, &reference, &recolored, &palette);
    assert_ne!(recolor.material.rgba, first.material.rgba);

    // World-edge translation needs a fresh upload of the same local packets.
    pass.rebind_snapshot(device, &far, &table).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        pass.record_uploaded(&mut encoder),
        Err(CmGpuError::BatchUninitialized)
    ));
    let translated = pass.write_and_record(queue, &mut encoder, &input).unwrap();
    let far_image = finish(&software, encoder, &pass, &diagnostic);
    assert!(translated.belongs_to(&far) && !translated.same_snapshot(&receipt));
    assert_eq!(far_image.hits, first.hits);
    assert_eq!(far_image.points, first.points);
    assert_eq!(far_image.material.rgba, first.material.rgba);
    assert_eq!(far_image.material.flags, first.material.flags);
    assert_eq!(far_image.diagnostic.rgba, first.diagnostic.rgba);
    assert_eq!(far_image.diagnostic.flags, first.diagnostic.flags);

    // A same-window geometry update retraces retained packets.
    pass.rebind_snapshot(device, &edited, &table).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    let retraced = pass.record_uploaded(&mut encoder).unwrap();
    let edited_image = finish(&software, encoder, &pass, &diagnostic);
    assert_eq!(retraced.revision(), edited_export.revision());
    let edited_reference = edited.trace(device, queue, &input).unwrap();
    check(&edited_image, &input, &edited_reference, &table, &palette);
    assert_eq!(edited_image.material.rgba[1], colors(0)[9]);
    for i in (0..COUNT).filter(|&i| i != 1) {
        assert_eq!(edited_image.material.rgba[i], first.material.rgba[i]);
    }
    // A smaller shape keeps the wide pipelines and needs a fresh upload.
    let mut camera = WideCameraUpload::new(device, &pass).unwrap();
    let small = UVec2::new(3, 1);
    pass.resize(device, small).unwrap();
    assert_eq!((pass.size(), pass.capacity()), (small, COUNT));
    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        pass.record_uploaded(&mut encoder),
        Err(CmGpuError::BatchUninitialized)
    ));
    let resized = pass
        .write_and_record(queue, &mut encoder, &input[..3])
        .unwrap();
    assert!(resized.belongs_to(&edited) && resized.count() == 3);
    let hits = HitReadback::encode(device, &mut encoder, pass.hits_buffer(), 3);
    let points = destination(device, 3 * 32);
    encoder.copy_buffer_to_buffer(pass.points_buffer(), 0, &points, 0, 3 * 32);
    let image = ImageReadback::encode(
        device,
        &mut encoder,
        pass.color_texture(),
        pass.status_texture(),
        small,
    );
    queue.submit([encoder.finish()]);
    let hits = hits.read(device);
    let points: Vec<CmSurfacePoint> = read_bytes(device, &points)
        .as_chunks::<32>()
        .0
        .iter()
        .map(|bytes| bytemuck::pod_read_unaligned(bytes))
        .collect();
    let image = image.read(device);
    assert_eq!(hits, edited_reference[..3]);
    for i in 0..3 {
        assert_eq!(points[i], wide_surface_point(input[i], hits[i]));
        let expected = wide_material_pixel(hits[i], points[i], &table);
        assert_eq!(
            (image.rgba[i], image.flags[i]),
            (expected.rgba, expected.status_flags)
        );
        assert_eq!(image.rgba[i], edited_image.material.rgba[i]);
    }
    check_camera_upload(&software, &mut camera, &mut pass, &edited, far_grid);
    eprintln!("Wide material images: 7 pixels, recolored, translated, retraced, resized to 3");
}

fn check_camera_upload(
    software: &Software,
    camera: &mut WideCameraUpload,
    pass: &mut WideMaterialPass,
    snapshot: &WideSnapshotGpu,
    grid: ExportWindow,
) {
    let Software { device, queue } = software;
    let q = Q12_TICKS_PER_CM as i32;
    let origin = [4990, 100, 100].map(|cm| cm * q + q / 2);
    let encode = WideRayQ12::tick_encoder(grid, origin, 64).unwrap();
    // The last lane must not leak into packet padding. Include signed,
    // sub-centimetre displacements and one ray that hits the edited voxel.
    let deltas = [[20 * q, 0, 0, 1], [-q, 3, 5, -1], [0, 0, -7, 23]];
    let rays = deltas.map(|[x, y, z, _]| encode([x, y, z]).unwrap());
    let reference = snapshot.trace(device, queue, &rays).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        camera.write_and_expand(queue, &mut encoder, pass, rays[0], &deltas),
        Err(CmGpuError::CameraBinding)
    ));
    camera.rebind(device, pass).unwrap();
    assert!(matches!(
        camera.write_and_expand(queue, &mut encoder, pass, rays[0], &deltas[..2]),
        Err(CmGpuError::BatchCount)
    ));
    // Both refusals must preserve the previous image, but new rays
    // must invalidate it before any cached point or material lookup.
    pass.record_materials(&mut encoder).unwrap();
    camera
        .write_and_expand(queue, &mut encoder, pass, rays[0], &deltas)
        .unwrap();
    assert!(matches!(
        pass.record_materials(&mut encoder),
        Err(CmGpuError::MaterialUninitialized)
    ));
    pass.trace_uploaded(&mut encoder).unwrap();
    assert!(
        pass.record_materials(&mut encoder)
            .unwrap()
            .belongs_to(snapshot)
    );
    let copy = destination(device, size_of_val(&rays) as u64);
    pass.copy_camera_packets(&mut encoder, &copy).unwrap();
    let hits = HitReadback::encode(device, &mut encoder, pass.hits_buffer(), rays.len());
    queue.submit([encoder.finish()]);
    assert_eq!(read_bytes(device, &copy), bytemuck::bytes_of(&rays));
    assert_eq!(hits.read(device), reference);

    let table = CmMaterialTable::new(snapshot.registry(), colors(0));
    let mut direct =
        WideMaterialPass::new_direct(device, snapshot, &table, pass.size(), COUNT).unwrap();
    assert_eq!(direct.input_capacity_bytes(), 80);
    assert!(matches!(
        WideCameraUpload::new(device, &direct),
        Err(CmGpuError::CameraFormat)
    ));
    assert!(matches!(
        camera.rebind(device, &direct),
        Err(CmGpuError::CameraFormat)
    ));
    assert!(matches!(
        pass.write_direct(queue, rays[0], &deltas),
        Err(CmGpuError::CameraFormat)
    ));
    let mut encoder = device.create_command_encoder(&Default::default());
    direct.write_direct(queue, rays[0], &deltas).unwrap();
    assert!(matches!(
        direct.record_materials(&mut encoder),
        Err(CmGpuError::MaterialUninitialized)
    ));
    assert!(
        direct
            .record_uploaded(&mut encoder)
            .unwrap()
            .belongs_to(snapshot)
    );
    assert!(matches!(
        direct.write_and_trace(queue, &mut encoder, &rays),
        Err(CmGpuError::CameraFormat)
    ));
    assert!(matches!(
        direct.write_direct(queue, rays[0], &deltas[..2]),
        Err(CmGpuError::BatchCount)
    ));
    direct.record_materials(&mut encoder).unwrap();
    let copy = destination(device, 80);
    direct.copy_direct_input(&mut encoder, &copy).unwrap();
    let hits = HitReadback::encode(device, &mut encoder, direct.hits_buffer(), rays.len());
    queue.submit([encoder.finish()]);
    let input = read_bytes(device, &copy);
    assert_eq!(&input[..32], &bytemuck::bytes_of(&rays[0])[..32]);
    assert_eq!(&input[32..], bytemuck::bytes_of(&deltas));
    assert_eq!(hits.read(device), reference);
    direct.resize(device, SIZE).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        direct.record_uploaded(&mut encoder),
        Err(CmGpuError::BatchUninitialized)
    ));
}
