//! Explicit readbacks after submission, never part of the window loop.

use super::*;
use crate::{cm_capture, cm_perspective, cm_software};
use glam::UVec2;
use lithium_render::cm_gpu::{CmHit, CmStatus, diagnostic_pixel};
use lithium_render::readback::{
    OFFSCREEN_FORMAT, OffscreenTarget, read_texture_rgba8, read_texture_u32,
};

#[test]
fn local_ticks_match_the_checked_preview_origin() -> Result<()> {
    let view = View::initial(UVec2::new(65, 49))?;
    let preview = cm_perspective::camera(
        view.window,
        [435, 605, 345],
        [0.125, 0.25, 0.5],
        view.size,
        view.range_cm,
    )?;
    let viewer = view
        .pose
        .perspective(view.window, view.size, view.range_cm)?;
    let a = preview.sample(UVec2::ZERO, view.work)?.input;
    let b = viewer.sample(UVec2::ZERO, view.work)?.input;
    assert_eq!(a.cell, b.cell);
    assert_eq!(a.fraction_q12, b.fraction_q12);
    Ok(())
}

fn verify(
    device: &Device,
    queue: &Queue,
    frame: &Frame,
    target: &OffscreenTarget,
) -> Result<(Vec<CmHit>, Vec<u8>)> {
    let v = frame.current();
    let rays = v.pose.perspective(v.window, v.size, v.range_cm)?;
    let receipt = frame.receipt.as_ref().unwrap();
    assert!(receipt.belongs_to(&frame.upload));
    assert_eq!(receipt.revision(), frame.snapshot.revision());
    assert_eq!(receipt.window(), v.window);
    assert_eq!(receipt.count(), v.size.element_product() as usize);
    assert_eq!(target.size, v.size);
    let hits = cm_capture::hits(device, queue, frame.batch.hits_buffer(), receipt.count())?;
    let status = read_texture_u32(device, queue, frame.image.status_texture())?;
    let colors = read_texture_rgba8(device, queue, frame.image.color_texture())?;
    let output = target.read_rgba(device, queue)?;
    assert_eq!(colors, output);
    let palette = palette(v.alternate);
    for (index, &hit) in hits.iter().enumerate() {
        let pixel = UVec2::new(index as u32 % v.size.x, index as u32 / v.size.x);
        let sample = rays.sample(pixel, v.work)?;
        cm_perspective::compare_pixel(&frame.snapshot, v.window, &sample, hit)?;
        let expected = diagnostic_pixel(hit, pixel, &palette);
        assert_eq!(expected.status_flags, status[index]);
        assert_eq!(expected.rgba, colors[4 * index..4 * index + 4]);
    }
    Ok((hits, output))
}

#[test]
#[ignore = "requires an isolated Vulkan CPU adapter"]
fn edits_reuse_packets_and_rejections_preserve_the_presented_image() -> Result<()> {
    let (device, queue) = cm_software::software_device(wgpu::Features::empty())?;
    let v = View::initial(UVec2::new(65, 49))?;
    let target = OffscreenTarget::new(&device, v.size);
    let mut f = Frame::new(&device, OFFSCREEN_FORMAT, v)?;
    let submit = |f: &mut Frame, v| f.submit(&device, &queue, &target.view, v);
    let capture = |f: &Frame| verify(&device, &queue, f, &target);
    assert_eq!(submit(&mut f, v)?, Work::Upload);
    let first = f.receipt.clone().unwrap();
    let same = f
        .upload
        .with_snapshot(&device, &scene::pack(&f.snapshot, v.window)?)?;
    assert!(!first.belongs_to(&same));
    let original = capture(&f)?;
    assert!(original.0.iter().any(|hit| hit.material == 4));
    let buffer = f.batch.hits_buffer().clone();
    let color = f.image.color_texture().clone();

    let mut bad = View {
        range_cm: 1024.0,
        bar: false,
        alternate: true,
        ..v
    };
    for size in [
        v.size,
        UVec2::new(121, 97),
        UVec2::ZERO,
        UVec2::splat(u32::MAX),
    ] {
        bad.size = size;
        assert!(matches!(submit(&mut f, bad), Err(SubmitError::Rejected(_))));
        assert_eq!(f.current(), v);
        assert!(first.belongs_to(&f.upload));
        assert_eq!(&buffer, f.batch.hits_buffer());
        assert_eq!(&color, f.image.color_texture());
        assert_eq!(original, capture(&f)?);
    }
    assert_eq!(submit(&mut f, v)?, Work::Present);
    // The rejected proposal cleared host scratch. This retrace can only use
    // the previous successful upload.
    assert!(f.scratch.is_empty());
    let removed = View { bar: false, ..v };
    assert_eq!(submit(&mut f, removed)?, Work::Retrace);
    assert!(!first.belongs_to(&f.upload));
    let edited = capture(&f)?;
    assert_ne!(edited.1, original.1);
    assert!(!edited.0.iter().any(|h| h.material == 4));
    assert_eq!(submit(&mut f, v)?, Work::Retrace);
    assert_eq!(original, capture(&f)?);
    assert_eq!(
        submit(
            &mut f,
            View {
                alternate: true,
                ..v
            }
        )?,
        Work::Recolor
    );
    let changed = capture(&f)?;
    assert_eq!(original.0, changed.0);
    assert_ne!(original.1, changed.1);
    assert!(f.scratch.is_empty());

    assert_eq!(submit(&mut f, View { missing: true, ..v })?, Work::Retrace);
    assert!(
        capture(&f)?
            .0
            .iter()
            .all(|h| h.kind() == Some(CmStatus::Pending))
    );
    assert_eq!(submit(&mut f, View { work: 1, ..v })?, Work::Upload);
    assert!(
        capture(&f)?
            .0
            .iter()
            .any(|h| h.kind() == Some(CmStatus::Budget))
    );
    assert_eq!(&buffer, f.batch.hits_buffer());
    assert_eq!(&color, f.image.color_texture());
    Ok(())
}

#[test]
#[ignore = "requires an isolated Vulkan CPU adapter"]
fn queued_uploads_growth_rebinding_and_shrink_match_every_exact_ray() -> Result<()> {
    let (device, queue) = cm_software::software_device(wgpu::Features::empty())?;
    let v = View::initial(UVec2::new(53, 31))?;
    let mut f = Frame::new(&device, OFFSCREEN_FORMAT, v)?;
    let first = OffscreenTarget::new(&device, v.size);
    let second = OffscreenTarget::new(&device, v.size);
    let mut moved = v;
    moved.pose.ticks.x += 81920;
    let scratch = f.scratch.as_ptr();
    assert_eq!(f.submit(&device, &queue, &first.view, v)?, Work::Upload);
    assert_eq!(
        f.submit(&device, &queue, &second.view, moved)?,
        Work::Upload
    );
    assert_eq!(f.scratch.as_ptr(), scratch);
    let (_, moved_image) = verify(&device, &queue, &f, &second)?;
    let initial_image = first.read_rgba(&device, &queue)?;
    assert_ne!(initial_image, moved_image);
    let small = f.batch.hits_buffer().clone();
    let old_color = f.image.color_texture().clone();
    let big = View {
        size: UVec2::new(129, 97),
        ..v
    };
    let large = OffscreenTarget::new(&device, big.size);
    assert_eq!(f.submit(&device, &queue, &large.view, big)?, Work::Upload);
    let grown = f.batch.hits_buffer().clone();
    let scratch = f.scratch.as_ptr();
    assert_ne!(small, grown);
    assert_ne!(&old_color, f.image.color_texture());
    assert_eq!(f.image.capacity(), 129 * 97);
    verify(&device, &queue, &f, &large)?;
    assert_eq!(f.submit(&device, &queue, &second.view, v)?, Work::Upload);
    assert_eq!(&grown, f.batch.hits_buffer());
    assert_eq!(f.scratch.as_ptr(), scratch);
    assert_eq!(f.batch.capacity(), 129 * 97);
    let (_, restored) = verify(&device, &queue, &f, &second)?;
    assert_eq!(initial_image, restored);
    Ok(())
}

// A separate release-only measurement. Waiting here deliberately serializes
// complete frames and must never migrate into the interactive path.
#[cfg(not(debug_assertions))]
#[test]
#[ignore = "release measurement requires exclusive CPU Vulkan access"]
fn measure_serial_camera_updates() -> Result<()> {
    let (device, queue) = cm_software::software_device(wgpu::Features::empty())?;
    let mut view = View::initial(UVec2::new(320, 240))?;
    let target = OffscreenTarget::new(&device, UVec2::new(960, 720));
    let mut frame = Frame::new(&device, OFFSCREEN_FORMAT, view)?;
    let mut elapsed = [std::time::Duration::ZERO; 100];
    for i in 0..110 {
        view.pose.ticks.x += if i % 2 == 0 { 4096 } else { -4096 };
        let start = std::time::Instant::now();
        let work = frame.submit(&device, &queue, &target.view, view)?;
        device.poll(wgpu::PollType::wait_indefinitely())?;
        let duration = start.elapsed();
        assert_eq!(work, Work::Upload);
        if i >= 10 {
            elapsed[i - 10] = duration;
        }
    }
    elapsed.sort_unstable();
    let mean = elapsed.iter().sum::<std::time::Duration>() / 100;
    eprintln!(
        "320×240 → 960×720 UNORM, 10 warmups + 100 serialized frames, wall mean {mean:?}, nearest-rank p99 {:?}",
        elapsed[98]
    );
    Ok(())
}
