use super::*;

fn examples() -> Vec<CmHit> {
    let base = initial_hit(7, [17, 18, 19]);
    let mut hits = Vec::new();
    for status in [0, 2, 3, 4, 5, 6, 255, u32::MAX] {
        hits.push(CmHit {
            status,
            material: u32::MAX,
            normal: [i32::MIN, 2, i32::MAX],
            t_den: 0,
            ..base
        });
    }
    for material in [0, 1, 2, 255] {
        hits.push(CmHit { material, ..base });
    }
    let faced = CmHit {
        t_num: 1,
        t_den: 2,
        normal: [-1, 0, 0],
        ..base
    };
    for normal in [
        [-1, 0, 0],
        [1, 0, 0],
        [0, -1, 0],
        [0, 1, 0],
        [0, 0, -1],
        [0, 0, 1],
        [-1, 1, 0],
        [1, -1, 1],
    ] {
        hits.push(CmHit { normal, ..faced });
    }
    hits.extend([
        CmHit {
            material: 256,
            ..faced
        },
        CmHit {
            material: u32::MAX,
            ..faced
        },
        CmHit {
            normal: [i32::MIN, 0, 0],
            ..faced
        },
        CmHit {
            normal: [0, 2, 0],
            ..faced
        },
        CmHit {
            normal: [0, 0, i32::MAX],
            ..faced
        },
        CmHit { pad: 1, ..faced },
        CmHit { t_den: 0, ..faced },
        CmHit { t_num: 2, ..faced },
        CmHit {
            normal: [0; 3],
            ..faced
        },
    ]);
    hits
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_diagnostic_mapping_and_queued_palette_ownership() {
    let software = software();
    let device = &software.device;
    let examples = examples();
    let hits: Vec<_> = (0..257)
        .map(|index| examples[index % examples.len()])
        .collect();
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("diagnostic semantic fixtures"),
        contents: bytemuck::cast_slice(&hits),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let palette_a = palette();
    let palette_b = palette_a.map(|rgba| [rgba[2], rgba[0], 255 - rgba[1], 255 - rgba[3]]);
    let size = UVec2::new(17, 9);
    let mut diagnostic = CmDiagnostic::new(device, &input, 257, size, &palette_a, 257).unwrap();
    let old_color = diagnostic.color_texture().clone();
    let old_status = diagnostic.status_texture().clone();
    let required = wgpu::TextureUsages::STORAGE_BINDING
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC;
    assert!(old_color.usage().contains(required) && old_status.usage().contains(required));
    diagnostic.resize(device, size).unwrap();
    assert_eq!(diagnostic.color_texture(), &old_color);
    assert_eq!(diagnostic.status_texture(), &old_status);
    for invalid in [UVec2::new(0, 9), UVec2::new(17, 0), UVec2::new(18, 15)] {
        assert!(diagnostic.resize(device, invalid).is_err());
        assert_eq!(diagnostic.size(), size);
        assert_eq!(diagnostic.color_texture(), &old_color);
    }
    let small = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("short diagnostic input"),
        size: 48,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    assert!(diagnostic.rebind_hits(device, &small, 257).is_err());
    assert!(diagnostic.rebind_hits(device, &input, 0).is_err());
    assert_eq!(diagnostic.capacity(), 257);
    let mut encoder = device.create_command_encoder(&Default::default());
    diagnostic.record(&mut encoder, 153).unwrap();
    let image_a = ImageReadback::encode(device, &mut encoder, &old_color, &old_status, size);
    diagnostic.update_palette(device, &palette_b).unwrap();
    for count in [0, 152, 154, 258] {
        assert!(diagnostic.record(&mut encoder, count).is_err());
    }
    let rejected = ImageReadback::encode(device, &mut encoder, &old_color, &old_status, size);
    diagnostic.record(&mut encoder, 153).unwrap();
    let image_b = ImageReadback::encode(device, &mut encoder, &old_color, &old_status, size);
    let smaller = UVec2::new(7, 3);
    diagnostic.resize(device, smaller).unwrap();
    assert_ne!(diagnostic.color_texture(), &old_color);
    diagnostic.record(&mut encoder, 21).unwrap();
    let image_small = ImageReadback::encode(
        device,
        &mut encoder,
        diagnostic.color_texture(),
        diagnostic.status_texture(),
        smaller,
    );
    let retained_old = ImageReadback::encode(device, &mut encoder, &old_color, &old_status, size);
    drop(diagnostic);
    drop(input);
    software.queue.submit([encoder.finish()]);
    let image_a = image_a.read(device);
    let image_b = image_b.read(device);
    assert_pixels(&image_a, &hits, size, &palette_a);
    assert_pixels(&rejected.read(device), &hits, size, &palette_a);
    assert_pixels(&image_b, &hits, size, &palette_b);
    assert_pixels(&image_small.read(device), &hits, smaller, &palette_b);
    assert_pixels(&retained_old.read(device), &hits, size, &palette_b);
    assert_ne!(image_a.rgba, image_b.rgba);
    assert_eq!(image_a.flags, image_b.flags);
    eprintln!(
        "centimetre diagnostic mapping: {} semantic records; 633 checked pixels across palette changes, rejected counts, resize and retained targets",
        examples.len()
    );
}
