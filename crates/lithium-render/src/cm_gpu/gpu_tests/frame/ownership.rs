use super::*;

struct Fixture {
    world: TreeWorld,
    snapshot: TreeSnapshot,
    upload: SnapshotGpu,
    rays: Vec<CmRayQ12>,
}

impl Fixture {
    fn new(
        software: &Software,
        window: ExportWindow,
        material: u8,
        count: usize,
        reverse: bool,
    ) -> Self {
        let mut world = world();
        region(&mut world, window, [0; 3], 0);
        let edits = [
            (point(window, [10; 3]), material),
            (point(window, [20; 3]), material + 1),
            (point(window, [30; 3]), material + 2),
        ];
        world.edit(world.snapshot().revision(), &edits).unwrap();
        let snapshot = world.snapshot();
        let upload = SnapshotGpu::new(&software.device, &packed(&snapshot, window)).unwrap();
        let q = Q12_TICKS_PER_CM as i32;
        let ordinary = packet([10; 3], [1, 0, 0], 100);
        let cases = [
            packet([50; 3], [1, 0, 0], 100),
            ordinary,
            packet([9, 10, 10], [2 * q, 0, 0], 100),
            packet([19, 19, 20], [2 * q, 2 * q, 0], 100),
            CmRayQ12 {
                fraction_q12: [4093, 4089, 4085],
                ..packet([29; 3], [6, 14, 22], 100)
            },
            packet([600, 10, 10], [1, 0, 0], 100),
            CmRayQ12 {
                work: 0,
                ..ordinary
            },
            CmRayQ12 {
                pad1: 1,
                ..ordinary
            },
        ];
        let rays = (0..count)
            .map(|index| {
                cases[if reverse {
                    cases.len() - 1 - index % cases.len()
                } else {
                    index % cases.len()
                }]
            })
            .collect();
        Self {
            world,
            snapshot,
            upload,
            rays,
        }
    }

    fn baseline(&self, software: &Software, totals: &mut Totals) -> Vec<CmHit> {
        let observed = self
            .upload
            .trace_q12(&software.device, &software.queue, &self.rays)
            .unwrap();
        for (&input, &hit) in self.rays.iter().zip(&observed) {
            if input.to_exact(self.upload.window()).is_ok() {
                super::super::q12::compare_q12(
                    &self.snapshot,
                    self.upload.window(),
                    input,
                    hit,
                    totals,
                );
            } else {
                assert_eq!(hit.kind(), Some(CmStatus::InvalidRay));
                assert_eq!(hit.probes, 0);
            }
        }
        observed
    }
}

fn capture(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    batch: &Q12Batch,
    diagnostic: &CmDiagnostic,
) -> (HitReadback, ImageReadback) {
    (
        HitReadback::encode(device, encoder, batch.hits_buffer(), batch.active_count()),
        ImageReadback::encode(
            device,
            encoder,
            diagnostic.color_texture(),
            diagnostic.status_texture(),
            diagnostic.size(),
        ),
    )
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_independent_batches_retain_exact_uploads_and_receipts() {
    let software = software();
    let device = &software.device;
    let window = window([0; 3], [2, 1, 1]);
    let a = Fixture::new(&software, window, 2, 15, false);
    let b = Fixture::new(&software, window, 7, 21, true);
    assert_eq!(a.upload.registry(), b.upload.registry());
    assert_eq!(a.upload.revision(), b.upload.revision());
    let mut totals = Totals::default();
    let expected_a = a.baseline(&software, &mut totals);
    let expected_b = b.baseline(&software, &mut totals);
    assert!(totals.hits > 0 && totals.misses > 0 && totals.pending > 0 && totals.budget > 0);
    let mut batch_a = Q12Batch::new(device, &a.upload, 32, a.rays.len()).unwrap();
    let mut batch_b = Q12Batch::new(device, &b.upload, 32, b.rays.len()).unwrap();
    assert_ne!(batch_a.hits_buffer(), batch_b.hits_buffer());
    let colors = palette();
    let diagnostic_a = CmDiagnostic::new(
        device,
        batch_a.hits_buffer(),
        32,
        UVec2::new(5, 3),
        &colors,
        32,
    )
    .unwrap();
    let diagnostic_b = CmDiagnostic::new(
        device,
        batch_b.hits_buffer(),
        32,
        UVec2::new(7, 3),
        &colors,
        32,
    )
    .unwrap();
    let packed_a = packed(&a.snapshot, window);
    let mut bad_words = packed_a.words().to_vec();
    bad_words[0] = 0;
    let broken = SnapshotGpu::upload(device, &packed_a, &bad_words).unwrap();
    let mut batch_bad = Q12Batch::new(device, &broken, 1, 1).unwrap();
    let diagnostic_bad =
        CmDiagnostic::new(device, batch_bad.hits_buffer(), 1, UVec2::ONE, &colors, 1).unwrap();
    let mut first = device.create_command_encoder(&Default::default());
    let receipt_a = batch_a
        .write_and_record(&software.queue, &mut first, &a.rays)
        .unwrap();
    diagnostic_a.record(&mut first, a.rays.len()).unwrap();
    let capture_a = capture(device, &mut first, &batch_a, &diagnostic_a);
    let receipt_b = batch_b
        .write_and_record(&software.queue, &mut first, &b.rays)
        .unwrap();
    diagnostic_b.record(&mut first, b.rays.len()).unwrap();
    let capture_b = capture(device, &mut first, &batch_b, &diagnostic_b);
    batch_bad
        .write_and_record(
            &software.queue,
            &mut first,
            &[packet([10; 3], [1, 0, 0], 100)],
        )
        .unwrap();
    diagnostic_bad.record(&mut first, 1).unwrap();
    let capture_bad = capture(device, &mut first, &batch_bad, &diagnostic_bad);
    assert!(receipt_a.belongs_to(&a.upload) && !receipt_a.belongs_to(&b.upload));
    assert!(receipt_b.belongs_to(&b.upload) && !receipt_b.belongs_to(&a.upload));
    assert!(!receipt_a.same_snapshot(&receipt_b));
    assert_eq!(
        (
            receipt_a.window(),
            receipt_a.registry(),
            receipt_a.revision()
        ),
        (
            receipt_b.window(),
            receipt_b.registry(),
            receipt_b.revision()
        )
    );
    let retained_rays = a.rays.clone();
    drop(a.world);
    drop(a.snapshot);
    drop(a.upload);
    drop(b.world);
    drop(b.snapshot);
    drop(b.upload);
    drop(packed_a);
    drop(broken);
    drop(batch_b);
    drop(batch_bad);
    drop(diagnostic_a);
    drop(diagnostic_b);
    drop(diagnostic_bad);
    software.queue.submit([first.finish()]);

    // Rebinding a different window invalidates uploaded local packets, even
    // though their bytes would fit the same allocation and active count.
    let new_window = super::super::window([-1, 0, 0], [2, 1, 1]);
    let next = uniform_upload(&software, new_window, 11);
    let hits_allocation = batch_a.hits_buffer().clone();
    batch_a.rebind_snapshot(device, &next).unwrap();
    assert_eq!(batch_a.hits_buffer(), &hits_allocation);
    let mut second = device.create_command_encoder(&Default::default());
    assert!(batch_a.record_uploaded(&mut second).is_err());
    let receipt_next = batch_a
        .write_and_record(&software.queue, &mut second, &retained_rays)
        .unwrap();
    assert!(receipt_next.belongs_to(&next));
    assert!(!receipt_next.same_snapshot(&receipt_a));
    assert_eq!(receipt_next.window(), new_window);
    assert_eq!(receipt_a.window(), window);
    assert_eq!(
        (receipt_a.count(), receipt_b.count(), receipt_next.count()),
        (15, 21, 15)
    );
    let diagnostic_next = CmDiagnostic::new(
        device,
        batch_a.hits_buffer(),
        32,
        UVec2::new(5, 3),
        &colors,
        32,
    )
    .unwrap();
    diagnostic_next.record(&mut second, 15).unwrap();
    let capture_next = capture(device, &mut second, &batch_a, &diagnostic_next);
    drop(next);
    drop(batch_a);
    drop(diagnostic_next);
    software.queue.submit([second.finish()]);

    let observed_a = capture_a.0.read(device);
    let observed_b = capture_b.0.read(device);
    assert_eq!(observed_a, expected_a);
    assert_eq!(observed_b, expected_b);
    assert_pixels(
        &capture_a.1.read(device),
        &observed_a,
        UVec2::new(5, 3),
        &colors,
    );
    assert_pixels(
        &capture_b.1.read(device),
        &observed_b,
        UVec2::new(7, 3),
        &colors,
    );
    let observed_bad = capture_bad.0.read(device);
    assert_eq!(observed_bad[0].kind(), Some(CmStatus::InvalidSnapshot));
    assert_eq!(observed_bad[0].probes, 0);
    assert_pixels(
        &capture_bad.1.read(device),
        &observed_bad,
        UVec2::ONE,
        &colors,
    );
    let observed_next = capture_next.0.read(device);
    for (&input, &hit) in retained_rays.iter().zip(&observed_next) {
        if input.pad1 != 0 {
            assert_eq!(hit.kind(), Some(CmStatus::InvalidRay));
            assert_eq!(hit.probes, 0);
        } else if input.work == 0 {
            assert_eq!(hit.kind(), Some(CmStatus::Budget));
            assert_eq!(hit.probes, 0);
        } else {
            assert_eq!(hit, initial_hit(11, input.cell));
        }
    }
    assert_pixels(
        &capture_next.1.read(device),
        &observed_next,
        UVec2::new(5, 3),
        &colors,
    );
    eprintln!(
        "centimetre frame ownership: 52 trace records and diagnostic pixels; 36 established-path reference records; independent same-metadata uploads, concurrent views, dropped owners and changed-window receipts"
    );
}
