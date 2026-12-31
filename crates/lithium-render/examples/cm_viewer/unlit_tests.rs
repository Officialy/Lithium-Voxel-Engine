//! Real viewer submissions with captures outside the ordinary rendering path.

use super::*;
use crate::{cm_capture, cm_perspective, cm_software};
use glam::UVec2;
use lithium_render::cm_gpu::{
    CmHit, CmStatus, CmSurfacePoint, diagnostic_pixel, material_pixel, surface_point,
};
use lithium_render::readback::{OffscreenTarget, read_texture_rgba8, read_texture_u32};

#[derive(Debug, PartialEq)]
struct Capture {
    hits: Vec<CmHit>,
    points: Vec<CmSurfacePoint>,
    output: Vec<u8>,
}

// Inspect the two backing textures separately from the presented output.
// Non-hits must be transparent in the unlit image and visible in the window.
fn capture(
    device: &Device,
    queue: &Queue,
    frame: &Frame,
    target: &OffscreenTarget,
) -> Result<Capture> {
    let v = frame.current();
    let camera = v.pose.perspective(v.window, v.size, v.range_cm)?;
    let receipt = frame.receipt.as_ref().unwrap();
    assert!(receipt.belongs_to(&frame.upload));
    assert_eq!(receipt.count(), v.size.element_product() as usize);
    assert_eq!(receipt.registry(), frame.snapshot.registry());
    let hits = cm_capture::hits(device, queue, frame.batch.hits_buffer(), receipt.count())?;
    let material = frame.batch.material();
    let (colors, flags, points) = if v.material {
        let image = material.unwrap();
        (
            image.color_texture(),
            image.status_texture(),
            cm_capture::records::<CmSurfacePoint>(
                device,
                queue,
                image.points_buffer(),
                receipt.count(),
            )?,
        )
    } else {
        (
            frame.image.color_texture(),
            frame.image.status_texture(),
            Vec::new(),
        )
    };
    let raw = read_texture_rgba8(device, queue, colors)?;
    let status = read_texture_u32(device, queue, flags)?;
    let output = target.read_rgba(device, queue)?;
    let colors = palette(v.alternate);
    let table = &frame.tables[usize::from(v.alternate)];
    for (i, &hit) in hits.iter().enumerate() {
        let pos = UVec2::new(i as u32 % v.size.x, i as u32 / v.size.x);
        let sample = camera.sample(pos, v.work)?;
        cm_perspective::compare_pixel(&frame.snapshot, v.window, &sample, hit)?;
        let diagnostic = diagnostic_pixel(hit, pos, &colors);
        let expected = if v.material {
            assert_eq!(points[i], surface_point(sample.input, hit));
            material_pixel(hit, points[i], table)
        } else {
            diagnostic
        };
        assert_eq!(raw[4 * i..4 * i + 4], expected.rgba, "raw at {pos}");
        assert_eq!(status[i], expected.status_flags, "status at {pos}");
        if v.material && v.lighting == Lighting::Directional && hit.kind() == Some(CmStatus::Hit) {
            crate::present::assert_shaded(
                &output[4 * i..4 * i + 4],
                expected.rgba,
                hit.normal,
                pos,
            );
            continue;
        }
        let presented = if hit.kind() == Some(CmStatus::Hit) {
            expected.rgba
        } else {
            diagnostic.rgba
        };
        assert_eq!(output[4 * i..4 * i + 4], presented, "presented at {pos}");
    }
    Ok(Capture {
        hits,
        points,
        output,
    })
}

fn run_format(device: &Device, queue: &Queue, format: TextureFormat) -> Result<()> {
    let view = View::initial(UVec2::new(65, 49))?;
    let mut f = Frame::new(device, format, view)?;
    let draw = |f: &mut Frame, v: View, expected: Work| -> Result<Capture> {
        let target = target(device, v.size, format);
        assert_eq!(f.submit(device, queue, &target.view, v)?, expected);
        capture(device, queue, f, &target)
    };
    let original = draw(&mut f, view, Work::Upload)?;
    assert!(f.batch.material().is_none());
    let hits = f.batch.hits_buffer().clone();
    f.scratch.clear();
    let unlit = View {
        material: true,
        ..view
    };
    let first = draw(&mut f, unlit, Work::Recolor)?;
    assert_eq!(first.hits, original.hits);
    assert_ne!(first.output, original.output);
    let points = f.batch.material().unwrap().points_buffer().clone();
    let shaded = View {
        lighting: Lighting::Directional,
        ..unlit
    };
    assert!(f.shaded.is_none());
    let lit = draw(&mut f, shaded, Work::Present)?;
    assert_eq!(lit.hits, first.hits);
    assert_eq!(lit.points, first.points);
    assert_ne!(lit.output, first.output);
    assert_eq!(draw(&mut f, unlit, Work::Present)?, first);
    assert!(f.scratch.is_empty());

    // A table from a different namespace must fail before resizing or editing.
    let other = CmMaterialTable::new(lithium_core::cm_store::RegistryKey([0; 32]), [[9; 4]; 256]);
    let saved = std::mem::replace(&mut f.tables[1], other);
    let alt = View {
        alternate: true,
        ..unlit
    };
    let bad = View {
        size: UVec2::new(97, 67),
        bar: false,
        ..alt
    };
    let old = target(device, view.size, format);
    assert!(matches!(
        f.submit(device, queue, &old.view, bad),
        Err(SubmitError::Rejected(_))
    ));
    assert_eq!(f.current(), unlit);
    assert_eq!(capture(device, queue, &f, &old)?, first);
    assert_eq!(draw(&mut f, shaded, Work::Present)?, lit);
    assert!(matches!(
        f.submit(device, queue, &old.view, bad),
        Err(SubmitError::Rejected(_))
    ));
    assert_eq!(f.current(), shaded);
    assert_eq!(capture(device, queue, &f, &old)?, lit);
    f.tables[1] = saved;

    f.scratch.clear();
    let colored = draw(&mut f, alt, Work::Recolor)?;
    assert_eq!(first.points, colored.points);
    assert_eq!(first.hits, colored.hits);
    assert_ne!(first.output, colored.output);
    let lit_alt = View {
        alternate: true,
        ..shaded
    };
    let recolored = draw(&mut f, lit_alt, Work::Present)?;
    assert_eq!(recolored.hits, first.hits);
    assert_eq!(recolored.points, first.points);
    assert_ne!(recolored.output, lit.output);
    assert_eq!(draw(&mut f, shaded, Work::Recolor)?, lit);
    assert_eq!(draw(&mut f, lit_alt, Work::Recolor)?, recolored);
    let diagnostic = draw(
        &mut f,
        View {
            material: false,
            ..alt
        },
        Work::Recolor,
    )?;
    assert_ne!(diagnostic.output, colored.output);
    assert_eq!(draw(&mut f, alt, Work::Recolor)?, colored);
    assert_eq!(draw(&mut f, unlit, Work::Recolor)?, first);
    assert_eq!(draw(&mut f, unlit, Work::Present)?, first);
    assert_eq!(f.batch.hits_buffer(), &hits);
    assert_eq!(f.batch.material().unwrap().points_buffer(), &points);
    assert!(f.scratch.is_empty());

    let removed = draw(
        &mut f,
        View {
            bar: false,
            ..unlit
        },
        Work::Retrace,
    )?;
    assert_ne!(removed.output, first.output);
    assert!(removed.hits.iter().all(|h| h.material != 4));
    assert!(f.scratch.is_empty());
    assert_eq!(draw(&mut f, view, Work::Retrace)?, original);
    assert_eq!(draw(&mut f, unlit, Work::Recolor)?, first);
    let pending = draw(
        &mut f,
        View {
            missing: true,
            ..unlit
        },
        Work::Retrace,
    )?;
    assert!(
        pending
            .hits
            .iter()
            .all(|h| h.kind() == Some(CmStatus::Pending))
    );
    let pending_lit = View {
        missing: true,
        ..shaded
    };
    assert_eq!(draw(&mut f, pending_lit, Work::Present)?, pending);
    let limited = draw(&mut f, View { work: 1, ..unlit }, Work::Upload)?;
    assert!(
        limited
            .hits
            .iter()
            .any(|h| h.kind() == Some(CmStatus::Budget))
    );

    // Grow while hidden, then show the new material bindings. Equal-area
    // reshapes must regenerate the camera packets. Shrinking retains storage.
    let big = View {
        size: UVec2::new(93, 67),
        ..view
    };
    draw(&mut f, big, Work::Upload)?;
    draw(
        &mut f,
        View {
            material: true,
            ..big
        },
        Work::Recolor,
    )?;
    // The hidden shaded binding must also point at the grown targets.
    let grown_view = View {
        size: big.size,
        ..shaded
    };
    draw(&mut f, grown_view, Work::Present)?;
    let grown = f.batch.material().unwrap().points_buffer().clone();
    assert_ne!(grown, points);
    draw(
        &mut f,
        View {
            size: UVec2::new(67, 93),
            ..unlit
        },
        Work::Upload,
    )?;
    assert_eq!(draw(&mut f, unlit, Work::Upload)?, first);
    assert_eq!(draw(&mut f, shaded, Work::Present)?, lit);
    assert_eq!(f.batch.material().unwrap().points_buffer(), &grown);

    // Recreate both material pipelines on a format change, without
    // changing the accepted trace or the active material textures.
    let other_format = if format.is_srgb() {
        TextureFormat::Rgba8Unorm
    } else {
        TextureFormat::Bgra8UnormSrgb
    };
    f.change_format(device, other_format);
    let other = target(device, view.size, other_format);
    assert_eq!(f.submit(device, queue, &other.view, shaded)?, Work::Present);
    let switched = capture(device, queue, &f, &other)?;
    assert_eq!(switched.hits, first.hits);
    assert_eq!(switched.points, first.points);
    f.change_format(device, format);
    assert_eq!(draw(&mut f, unlit, Work::Present)?, first);
    assert_eq!(draw(&mut f, view, Work::Recolor)?, original);

    // V and L may both be queued before the first material draw.
    let mut direct = Frame::new(device, format, view)?;
    draw(&mut direct, view, Work::Upload)?;
    assert_eq!(draw(&mut direct, shaded, Work::Recolor)?, lit);
    assert!(direct.unlit.is_none());
    assert_eq!(draw(&mut direct, unlit, Work::Present)?, first);
    Ok(())
}

pub(super) fn target(device: &Device, size: UVec2, format: TextureFormat) -> OffscreenTarget {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cm viewer material test"),
        size: wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    OffscreenTarget {
        texture,
        view,
        size,
    }
}

#[test]
#[ignore = "requires an isolated Vulkan CPU adapter"]
fn unlit_viewer_switches_reuses_and_recovers_across_formats() -> Result<()> {
    let native = std::env::var_os("LITHIUM_CM_TEST_INT64").is_some();
    let requested = if native {
        wgpu::Features::SHADER_INT64
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = cm_software::software_device(requested)?;
    assert_eq!(
        device.features().contains(wgpu::Features::SHADER_INT64),
        native
    );
    eprintln!("Unlit viewer SHADER_INT64 enabled: {native}");
    for format in [TextureFormat::Rgba8Unorm, TextureFormat::Bgra8UnormSrgb] {
        run_format(&device, &queue, format)?;
    }
    Ok(())
}
