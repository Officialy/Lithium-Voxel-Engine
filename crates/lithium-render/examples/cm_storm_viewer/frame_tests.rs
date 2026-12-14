//! Explicit same-owner capture and transactional rendering regression.

use super::*;
use crate::camera::Pose;
use glam::{DVec3, IVec3, UVec2};
use lithium_atmosphere::lightning::{
    graph::{ChannelGraph, LeaderPolarity, NodeId},
    pulse::{HeidlerConfig, HeidlerPulse, MtleConfig},
    refinement::RefinementConfig,
    thunder::mapping::MappingPulse,
};
use lithium_core::{
    centimetres::RegionKey,
    cm_store::RegistryKey,
    cm_tree::{CellBox, ExportWindow, TreeLimits, TreeWorld},
};
use lithium_render::{
    Camera,
    cm_gpu::{CmHit, CmStatus, CmSurfacePoint, surface_point},
    cm_lightning::{LightningLimits, LightningStyle, lightning_pixel},
    readback::{OFFSCREEN_FORMAT, OffscreenTarget, read_texture_rgba8, read_texture_u32},
};

use crate::{cm_capture as capture, cm_compare as compare, cm_software as software};

fn fixture() -> Result<(TreeWorld, TreeSnapshot, View, Arc<PreparedLightning>)> {
    let root = RegionKey::new([0; 3])?;
    let window = ExportWindow::new(root, [1; 3])?;
    let mut world = TreeWorld::new(
        RegistryKey([0x79; 32]),
        TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 8192,
            branches: 8192,
            regions: 1,
            edits: 10_000,
        },
    );
    let unknown = world.snapshot();
    world.fill_region(world.snapshot().revision(), root, 0)?;
    set_wall(&mut world, true)?;
    let mut lens = Camera::new(DVec3::ZERO, -std::f32::consts::FRAC_PI_2, 0.0);
    lens.fov_x = 60_f32.to_radians();
    let view = View {
        pose: Pose {
            ticks: IVec3::new(50, 250, 250) * 4096,
            lens,
        },
        size: UVec2::new(33, 25),
        window,
        range_cm: 400.0,
        work: 8192,
    };
    let mut graph = ChannelGraph::new([0; 3], [2.5, 1.0, 2.5], 0, 2)?;
    graph.append(NodeId(0), [2.5, 4.0, 2.5], 1, LeaderPolarity::Positive)?;
    let pulse = MappingPulse {
        pulse_id: 1,
        origin: NodeId(0),
        onset_time_us: 100_000,
        envelope: HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 30_000.0,
            rise_time_s: 2e-6,
            decay_time_s: 50e-6,
            exponent: 4.0,
        })?,
        propagation: MtleConfig {
            speed_m_per_s: 1e8,
            attenuation_length_m: 1e8,
        },
        integration_duration_s: 0.1,
        initial_current_share: 1.0,
    };
    let prepared = PreparedLightning::new(
        &graph,
        &[pulse],
        window,
        RefinementConfig {
            depth: 0,
            ..Default::default()
        },
        LightningStyle {
            radius_cm: 2.0,
            surface_gain_cm2: 0.0,
            ..Default::default()
        },
        LightningLimits::default(),
    )?;
    Ok((world, unknown, view, Arc::new(prepared)))
}

fn set_wall(world: &mut TreeWorld, present: bool) -> Result<()> {
    world.fill_box(
        world.snapshot().revision(),
        CellBox::new([150, 240, 235], [151, 260, 265])?,
        u8::from(present),
        100_000,
    )?;
    Ok(())
}

struct Captured {
    rgba: Vec<u8>,
    base: Vec<u8>,
    hits: Vec<CmHit>,
    status: Vec<u32>,
}

fn verify(
    device: &Device,
    queue: &Queue,
    frame: &VisualFrame,
    target: Option<&OffscreenTarget>,
) -> Result<Captured> {
    assert!(frame.ready());
    let view = frame.current();
    let receipt = frame.receipt().unwrap();
    assert!(receipt.belongs_to(&frame.upload));
    assert_eq!(receipt.window(), view.window);
    assert_eq!(receipt.revision(), frame.snapshot().revision());
    assert_eq!(receipt.count(), view.size.element_product() as usize);
    let rgba = read_texture_rgba8(device, queue, frame.color_texture())?;
    let base = read_texture_rgba8(device, queue, frame.material_texture())?;
    let status = read_texture_u32(device, queue, frame.status_texture())?;
    let hits = capture::hits(device, queue, frame.hits_buffer(), receipt.count())?;
    let points: Vec<CmSurfacePoint> =
        capture::records(device, queue, frame.points_buffer(), receipt.count())?;
    if let Some(target) = target {
        assert_eq!(target.size, view.size);
        assert_eq!(target.read_rgba(device, queue)?, rgba);
    }
    for (index, (&ray, &hit)) in frame.rays().iter().zip(&hits).enumerate() {
        compare::compare(
            frame.snapshot(),
            view.window,
            ray,
            &ray.to_exact(view.window)?,
            hit,
        )?;
        assert_eq!(points[index], surface_point(ray, hit));
        let start = index * 4;
        let expected = lightning_pixel(
            base[start..start + 4].try_into()?,
            ray,
            hit,
            points[index],
            frame.prepared.segments(),
            &frame.energy,
            frame.prepared.style(),
        );
        assert_eq!(rgba[start..start + 4], expected, "composite pixel {index}");
    }
    Ok(Captured {
        rgba,
        base,
        hits,
        status,
    })
}

#[test]
fn small_regression_scene_has_fully_contained_camera_packets() -> Result<()> {
    let (_, _, view, prepared) = fixture()?;
    assert_eq!(prepared.edge_count(), 1);
    assert_eq!(prepared.segments().len(), 1);
    let mut packets = Vec::with_capacity(view.size.element_product() as usize);
    view.pose.fill(
        view.window,
        view.size,
        view.range_cm,
        view.work,
        &mut packets,
    )?;
    assert_eq!(packets.len(), view.size.element_product() as usize);
    Ok(())
}

#[test]
fn invalid_exposure_is_rejected_before_recording() -> Result<()> {
    assert!(check_exposure(&[], 1).is_err());
    for value in [f32::NAN, f32::INFINITY, -1.0, 1_000_001.0] {
        let energy = LightningEnergy {
            value,
            reserved: [0; 3],
        };
        assert!(check_exposure(&[energy], 1).is_err());
    }
    assert!(
        check_exposure(
            &[LightningEnergy {
                value: 0.0,
                reserved: [1, 0, 0]
            }],
            1
        )
        .is_err()
    );
    check_exposure(&[LightningEnergy::zeroed()], 1)?;
    Ok(())
}

#[test]
#[ignore = "requires exclusive software Vulkan access"]
fn storm_owner_preserves_air_emission_and_rejected_views() -> Result<()> {
    let (device, queue) = software::software_device(wgpu::Features::empty())?;
    let (mut world, unknown, mut view, prepared) = fixture()?;
    let snapshot = world.snapshot();
    let mut colors = [[0; 4]; 256];
    colors[1] = [19, 33, 47, 255];
    let table = CmMaterialTable::new(snapshot.registry(), colors);
    let mut frame = VisualFrame::new(&device, OFFSCREEN_FORMAT, prepared, snapshot, table, view)?;
    let zero = [LightningEnergy::zeroed()];
    let light = [LightningEnergy {
        value: 3.0,
        reserved: [0; 3],
    }];
    let mut target = OffscreenTarget::new(&device, view.size);
    let packets = [frame.rays.as_ptr(), frame.staging.as_ptr()];
    assert!(!frame.ready());
    assert_eq!(
        frame.submit(&device, &queue, Some(&target.view), view, None, &zero)?,
        Work::Trace
    );
    let base = verify(&device, &queue, &frame, Some(&target))?;
    assert_eq!(base.rgba, base.base);
    assert!(
        base.hits
            .iter()
            .any(|hit| hit.kind() == Some(CmStatus::Hit))
    );
    assert!(
        base.hits
            .iter()
            .any(|hit| hit.kind() == Some(CmStatus::Miss))
    );

    assert_eq!(
        frame.submit(&device, &queue, Some(&target.view), view, None, &light)?,
        Work::Exposure
    );
    let lit = verify(&device, &queue, &frame, Some(&target))?;
    assert_eq!(lit.base, base.base);
    assert_eq!(lit.status, base.status);
    assert!(lit.hits.iter().enumerate().any(|(i, hit)| {
        hit.kind() == Some(CmStatus::Miss) && lit.rgba[4 * i..4 * i + 3] != [0; 3]
    }));
    let center = (view.size.x / 2 + view.size.y / 2 * view.size.x) as usize;
    assert_eq!(lit.hits[center].kind(), Some(CmStatus::Hit));
    assert_eq!(lit.rgba[center * 4..center * 4 + 4], colors[1]);

    let counts = frame.counts();
    assert_eq!(
        frame.submit(&device, &queue, None, view, None, &light)?,
        Work::Present
    );
    assert_eq!(
        frame.counts(),
        counts,
        "unchanged headless image must submit nothing"
    );
    assert_eq!(
        frame.submit(&device, &queue, Some(&target.view), view, None, &light)?,
        Work::Present
    );
    assert_eq!(frame.counts().traces, counts.traces);
    assert_eq!(frame.counts().exposures, counts.exposures);
    assert_eq!(
        verify(&device, &queue, &frame, Some(&target))?.rgba,
        lit.rgba
    );

    let accepted_packets = frame.rays().to_vec();
    let accepted_receipt = frame.receipt().unwrap().clone();
    let accepted_texture = frame.color_texture().clone();
    set_wall(&mut world, false)?;
    let removed = world.snapshot();
    let mut invalid = view;
    invalid.pose.ticks.x = -1;
    for proposal in [
        invalid,
        View {
            size: UVec2::new(321, 240),
            ..view
        },
    ] {
        assert!(matches!(
            frame.submit(
                &device,
                &queue,
                Some(&target.view),
                proposal,
                Some(removed.clone()),
                &light
            ),
            Err(SubmitError::Rejected(_))
        ));
        assert_eq!(frame.current(), view);
        assert_eq!(frame.rays(), accepted_packets);
        assert_eq!(*frame.color_texture(), accepted_texture);
        assert!(frame.receipt().unwrap().same_snapshot(&accepted_receipt));
        assert_eq!(
            verify(&device, &queue, &frame, Some(&target))?.rgba,
            lit.rgba
        );
    }
    assert!(matches!(
        frame.submit(&device, &queue, Some(&target.view), view, None, &[]),
        Err(SubmitError::Rejected(_))
    ));
    assert_eq!(frame.counts().rejections, 3);

    view.pose.ticks.y += 4096;
    assert_eq!(
        frame.submit(&device, &queue, None, view, None, &light)?,
        Work::Trace
    );
    verify(&device, &queue, &frame, None)?;
    assert_eq!(*frame.color_texture(), accepted_texture);
    assert!(packets.contains(&frame.rays.as_ptr()));
    assert!(packets.contains(&frame.staging.as_ptr()));

    view.size = UVec2::new(17, 13);
    target = OffscreenTarget::new(&device, view.size);
    assert_eq!(
        frame.submit(&device, &queue, Some(&target.view), view, None, &light)?,
        Work::Replace
    );
    verify(&device, &queue, &frame, Some(&target))?;
    assert!(frame.receipt().unwrap().same_snapshot(&accepted_receipt));
    assert_ne!(*frame.color_texture(), accepted_texture);
    assert!(packets.contains(&frame.rays.as_ptr()));
    assert!(packets.contains(&frame.staging.as_ptr()));

    assert_eq!(
        frame.submit(
            &device,
            &queue,
            Some(&target.view),
            view,
            Some(removed),
            &light
        )?,
        Work::Replace
    );
    let open = verify(&device, &queue, &frame, Some(&target))?;
    assert!(
        open.hits
            .iter()
            .all(|hit| hit.kind() == Some(CmStatus::Miss))
    );
    assert!(!frame.receipt().unwrap().same_snapshot(&accepted_receipt));

    // A new immutable upload with equal registry/revision is still a replacement.
    let before = frame.receipt().unwrap().clone();
    let same = frame.snapshot().clone();
    assert_eq!(
        frame.submit(&device, &queue, None, view, Some(same), &light)?,
        Work::Replace
    );
    assert!(!frame.receipt().unwrap().same_snapshot(&before));
    assert_eq!(verify(&device, &queue, &frame, None)?.rgba, open.rgba);

    view.work = 0;
    assert_eq!(
        frame.submit(&device, &queue, None, view, None, &light)?,
        Work::Trace
    );
    let exhausted = verify(&device, &queue, &frame, None)?;
    assert!(
        exhausted
            .hits
            .iter()
            .all(|hit| hit.kind() == Some(CmStatus::Budget))
    );
    assert_eq!(exhausted.rgba, exhausted.base);

    view.work = 8192;
    assert_eq!(
        frame.submit(
            &device,
            &queue,
            Some(&target.view),
            view,
            Some(unknown),
            &light
        )?,
        Work::Replace
    );
    let unavailable = verify(&device, &queue, &frame, Some(&target))?;
    assert!(
        unavailable
            .hits
            .iter()
            .all(|hit| hit.kind() == Some(CmStatus::Pending))
    );
    assert_eq!(unavailable.rgba, unavailable.base);

    // Format replacement binds the same composite, with no new trace or exposure.
    let trace_count = frame.counts().traces;
    let exposure_count = frame.counts().exposures;
    frame.change_format(&device, wgpu::TextureFormat::Rgba8UnormSrgb)?;
    frame.change_format(&device, OFFSCREEN_FORMAT)?;
    frame.present_only(&device, &queue, &target.view);
    assert_eq!(frame.counts().traces, trace_count);
    assert_eq!(frame.counts().exposures, exposure_count);
    verify(&device, &queue, &frame, Some(&target))?;
    Ok(())
}
