//! Differential captures for the viewer's deferred palette lookup.

use super::unlit_tests::target;
use super::*;
use crate::{cm_capture, cm_software};
use glam::UVec2;
use lithium_core::cm_store::RegistryKey;
use lithium_render::cm_gpu::{CmStatus, CmSurfacePoint, DIAGNOSTIC_MALFORMED, MATERIAL_ID_SHIFT};
use lithium_render::readback::{OffscreenTarget, read_texture_u32};

// Derive each packed word independently from the raw trace and status image.
fn indices(device: &Device, queue: &Queue, [raw, indexed]: &[Frame; 2]) -> Result<Vec<u32>> {
    let n = raw.current().size.element_product() as usize;
    let reference = raw.batch.material().unwrap();
    let output = indexed.batch.indexed_material().unwrap();
    let flags = read_texture_u32(device, queue, reference.status_texture())?;
    let packed = read_texture_u32(device, queue, output.index_texture())?;
    let hits = cm_capture::hits(device, queue, raw.batch.hits_buffer(), n)?;
    let actual = cm_capture::hits(device, queue, indexed.batch.hits_buffer(), n)?;
    let points = |buffer| cm_capture::records::<CmSurfacePoint>(device, queue, buffer, n);
    let expected_points = points(reference.points_buffer())?;
    let actual_points = points(output.points_buffer())?;
    assert_eq!(flags.len(), n);
    assert_eq!(packed.len(), n);
    for i in 0..n {
        assert_eq!(hits[i], actual[i], "hit {i}");
        assert_eq!(expected_points[i], actual_points[i], "point {i}");
        let id = if hits[i].kind() == Some(CmStatus::Hit) && flags[i] & DIAGNOSTIC_MALFORMED == 0 {
            hits[i].material
        } else {
            0
        };
        assert_eq!(packed[i], flags[i] | (id << MATERIAL_ID_SHIFT), "index {i}");
    }
    Ok(packed)
}

#[test]
#[ignore = "requires an isolated Vulkan CPU adapter"]
fn indexed_viewer_matches_raw_across_palettes_and_surfaces() -> Result<()> {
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
    eprintln!("Indexed viewer SHADER_INT64 enabled: {native}");

    let size = UVec2::new(65, 49);
    let large = UVec2::new(173, 131);
    let view = View::initial(size)?;
    let material = View {
        material: true,
        ..view
    };
    let lit = View {
        lighting: Lighting::Directional,
        ..material
    };
    let alternate = View {
        alternate: true,
        ..lit
    };
    let format = TextureFormat::Rgba8Unorm;
    let mut frames = [
        Frame::new(&device, format, view)?,
        Frame::indexed(&device, format, view)?,
    ];
    let mut colors = cm_colors::colors()[1];
    for (color, alpha) in colors[1..=5].iter_mut().zip([0, 1, 64, 128, 254]) {
        color[3] = alpha;
    }
    for frame in &mut frames {
        frame.tables[1] = CmMaterialTable::new(frame.snapshot.registry(), colors);
    }

    let submit = |frames: &mut [Frame; 2], v: View, work, extent| -> Result<_> {
        let draw = |frame: &mut Frame| -> Result<_> {
            let image = target(&device, extent, frame.format);
            assert_eq!(frame.submit(&device, &queue, &image.view, v)?, work);
            assert_eq!(frame.current(), v);
            assert!(frame.receipt.as_ref().unwrap().belongs_to(&frame.upload));
            Ok(image)
        };
        let [raw, indexed] = frames;
        let result = [draw(raw)?, draw(indexed)?];
        assert!(raw.batch.indexed_material().is_none());
        assert!(indexed.batch.material().is_none());
        Ok(result)
    };
    let compare = |[raw, indexed]: [OffscreenTarget; 2]| -> Result<Vec<u8>> {
        let a = raw.read_rgba(&device, &queue)?;
        let b = indexed.read_rgba(&device, &queue)?;
        assert_eq!(a.len(), b.len());
        for (i, (expected, actual)) in a
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .enumerate()
        {
            assert_eq!(actual, expected, "presented pixel {i} of {:?}", raw.size);
        }
        Ok(b)
    };

    compare(submit(&mut frames, view, Work::Upload, size)?)?;
    assert!(frames[1].batch.indexed_material().is_none());
    for (format, growth) in [
        (format, UVec2::new(93, 67)),
        (TextureFormat::Bgra8UnormSrgb, UVec2::new(97, 71)),
    ] {
        for frame in &mut frames {
            frame.change_format(&device, format);
            frame.scratch.clear();
        }
        compare(submit(&mut frames, material, Work::Recolor, size)?)?;
        let original = compare(submit(&mut frames, lit, Work::Present, large)?)?;
        let before = indices(&device, &queue, &frames)?;
        let hits = frames[1].batch.hits_buffer().clone();
        let output = frames[1].batch.indexed_material().unwrap();
        let texture = output.index_texture().clone();
        let points = output.points_buffer().clone();
        let palette = output.palette_buffer().clone();
        assert_eq!(palette.size(), 1024);

        // Submit two writes to the same palette before reading either target.
        let changed = submit(&mut frames, alternate, Work::Recolor, large)?;
        let output = frames[1].batch.indexed_material().unwrap();
        assert_eq!(output.palette_buffer(), &palette);
        assert_eq!(output.index_texture(), &texture);
        let restored = submit(&mut frames, lit, Work::Recolor, large)?;
        let changed = compare(changed)?;
        assert!(changed.as_chunks::<4>().0.iter().any(|pixel| pixel[3] == 0));
        assert_ne!(changed, original);
        assert_eq!(compare(restored)?, original);
        assert_eq!(indices(&device, &queue, &frames)?, before);
        assert!(frames[1].scratch.is_empty());

        // Reject the proposed edit and growth before replacing any resource.
        let indexed = &mut frames[1];
        let wrong = CmMaterialTable::new(RegistryKey([0; 32]), [[9; 4]; 256]);
        let saved = std::mem::replace(&mut indexed.tables[1], wrong);
        let bad = View {
            bar: false,
            size: large,
            ..alternate
        };
        let retained = target(&device, large, format);
        assert!(matches!(
            indexed.submit(&device, &queue, &retained.view, bad),
            Err(SubmitError::Rejected(_))
        ));
        indexed.tables[1] = saved;
        assert_eq!(indexed.current(), lit);
        assert_eq!(retained.read_rgba(&device, &queue)?, original);
        assert_eq!(indexed.batch.hits_buffer(), &hits);
        let output = indexed.batch.indexed_material().unwrap();
        assert_eq!(output.index_texture(), &texture);
        assert_eq!(output.palette_buffer(), &palette);
        assert_eq!(output.points_buffer(), &points);

        // Edit and change the palette while the material output is hidden.
        let hidden = View {
            bar: false,
            alternate: true,
            ..view
        };
        compare(submit(&mut frames, hidden, Work::Retrace, large)?)?;
        let edited = View {
            material: true,
            ..hidden
        };
        compare(submit(&mut frames, edited, Work::Recolor, large)?)?;
        assert_ne!(indices(&device, &queue, &frames)?, before);
        let pending = View {
            missing: true,
            ..lit
        };
        compare(submit(&mut frames, pending, Work::Retrace, large)?)?;
        assert!(
            indices(&device, &queue, &frames)?
                .iter()
                .all(|&word| word >> MATERIAL_ID_SHIFT == 0)
        );
        compare(submit(
            &mut frames,
            View { work: 1, ..lit },
            Work::Upload,
            size,
        )?)?;
        indices(&device, &queue, &frames)?;

        // Grow in diagnostics, use each material pipeline, then shrink.
        let grown = View {
            size: growth,
            ..view
        };
        compare(submit(&mut frames, grown, Work::Upload, large)?)?;
        let visible = View {
            size: grown.size,
            ..lit
        };
        compare(submit(&mut frames, visible, Work::Recolor, large)?)?;
        indices(&device, &queue, &frames)?;
        let output = frames[1].batch.indexed_material().unwrap();
        assert_ne!(output.points_buffer(), &points);
        let grown_points = output.points_buffer().clone();
        compare(submit(
            &mut frames,
            View {
                size: UVec2::new(growth.y, growth.x),
                ..material
            },
            Work::Upload,
            large,
        )?)?;
        compare(submit(&mut frames, material, Work::Upload, size)?)?;
        assert_eq!(
            frames[1].batch.indexed_material().unwrap().points_buffer(),
            &grown_points
        );
        assert_eq!(indices(&device, &queue, &frames)?, before);
        compare(submit(&mut frames, view, Work::Recolor, large)?)?;
    }
    Ok(())
}
