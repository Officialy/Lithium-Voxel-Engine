use super::*;

fn packets(count: usize, offset: i32) -> Vec<CmRayQ12> {
    (0..count)
        .map(|index| {
            packet(
                [
                    offset + index as i32 % 16,
                    offset + index as i32 / 16,
                    offset,
                ],
                [1, 0, 0],
                100,
            )
        })
        .collect()
}

fn image(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    diagnostic: &CmDiagnostic,
) -> ImageReadback {
    ImageReadback::encode(
        device,
        encoder,
        diagnostic.color_texture(),
        diagnostic.status_texture(),
        diagnostic.size(),
    )
}

fn retrace_variants(
    software: &Software,
    batch: &mut Q12Batch,
    root: &SnapshotGpu,
    leaf: &SnapshotGpu,
    first: &Q12TraceReceipt,
) -> [HitReadback; 2] {
    let device = &software.device;
    let (pipeline, bindings) = batch.pipeline_and_bindings();
    assert_eq!(pipeline, &root.trace_q12);
    assert_ne!(pipeline, &leaf.trace_q12);
    assert!(first.belongs_to(leaf));
    let bindings = bindings.clone();
    let rays = batch.rays_buffer().clone();
    let hits = batch.hits_buffer().clone();
    [leaf, root].map(|upload| {
        batch.rebind_snapshot(device, upload).unwrap();
        assert_eq!(
            batch.pipeline_and_bindings(),
            (&upload.trace_q12, &bindings)
        );
        assert_eq!(batch.rays_buffer(), &rays);
        assert_eq!(batch.hits_buffer(), &hits);
        let mut encoder = device.create_command_encoder(&Default::default());
        let receipt = batch.record_uploaded(&mut encoder).unwrap();
        assert!(receipt.same_snapshot(first) && receipt.belongs_to(upload));
        assert_eq!(receipt.count(), first.count());
        let capture = HitReadback::encode(device, &mut encoder, &hits, batch.capacity());
        software.queue.submit([encoder.finish()]);
        capture
    })
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_batch_reuses_active_prefix_and_recovers_after_growth() {
    let software = software();
    let device = &software.device;
    let window = window([0; 3], [1; 3]);
    let upload_a = uniform_upload(&software, window, 7);
    let leaf = upload_a
        .with_q12_traversal(device, Q12Traversal::LastLeaf)
        .unwrap();
    let upload_b = uniform_upload(&software, window, 9);
    assert_eq!(upload_a.registry(), upload_b.registry());
    assert_eq!(upload_a.revision(), upload_b.revision());
    let mut batch = Q12Batch::new(device, &upload_a, 129, 65).unwrap();
    let original_hits = batch.hits_buffer().clone();
    let colors = palette();
    let mut diagnostic = CmDiagnostic::new(
        device,
        batch.hits_buffer(),
        129,
        UVec2::new(13, 5),
        &colors,
        257,
    )
    .unwrap();
    let rays_a = packets(65, 10);
    let mut first = device.create_command_encoder(&Default::default());
    assert!(batch.record_uploaded(&mut first).is_err());
    let receipt_a = batch
        .write_and_record(&software.queue, &mut first, &rays_a)
        .unwrap();
    assert!(receipt_a.belongs_to(&upload_a) && !receipt_a.belongs_to(&upload_b));
    assert_eq!(receipt_a.count(), 65);
    assert_eq!(receipt_a.window(), window);
    diagnostic.record(&mut first, 65).unwrap();
    let first_hits = HitReadback::encode(device, &mut first, batch.hits_buffer(), 129);
    let first_image = image(device, &mut first, &diagnostic);
    software.queue.submit([first.finish()]);

    let rebound = retrace_variants(&software, &mut batch, &upload_a, &leaf, &receipt_a);
    drop(leaf);

    // Queue the next frame after submission, without waiting for completion.
    batch.rebind_snapshot(device, &upload_b).unwrap();
    batch.set_count(device, 7).unwrap();
    for rejected in [0, 130, usize::MAX] {
        assert!(batch.set_count(device, rejected).is_err());
    }
    for rejected in [0, usize::MAX] {
        assert!(batch.grow(device, rejected).is_err());
    }
    batch.grow(device, 128).unwrap();
    batch.set_count(device, 7).unwrap();
    assert_eq!((batch.capacity(), batch.active_count()), (129, 7));
    assert_eq!(batch.hits_buffer(), &original_hits);
    diagnostic.resize(device, UVec2::new(7, 1)).unwrap();
    let mut second = device.create_command_encoder(&Default::default());
    assert!(
        batch
            .write_and_record(&software.queue, &mut second, &packets(8, 100))
            .is_err()
    );
    let receipt_b = batch.record_uploaded(&mut second).unwrap();
    assert!(receipt_b.belongs_to(&upload_b));
    assert!(!receipt_a.same_snapshot(&receipt_b));
    assert_eq!(receipt_a.registry(), receipt_b.registry());
    assert_eq!(receipt_a.revision(), receipt_b.revision());
    assert_eq!(receipt_b.count(), 7);
    diagnostic.record(&mut second, 7).unwrap();
    let second_hits = HitReadback::encode(device, &mut second, batch.hits_buffer(), 129);
    let second_image = image(device, &mut second, &diagnostic);
    software.queue.submit([second.finish()]);
    let first_hits = first_hits.read(device);
    for capture in rebound {
        assert_eq!(capture.read(device), first_hits);
    }
    eprintln!("centimetre same-upload pipeline rebind: 130 retained records, root → leaf → root");
    let second_hits = second_hits.read(device);
    for (ray, actual) in rays_a.iter().zip(&first_hits) {
        assert_eq!(*actual, initial_hit(7, ray.cell));
    }
    for (ray, actual) in rays_a.iter().take(7).zip(&second_hits) {
        assert_eq!(*actual, initial_hit(9, ray.cell));
    }
    assert_eq!(
        &second_hits[7..],
        &first_hits[7..],
        "inactive lanes must not retrace stale packets against the new upload"
    );
    assert_pixels(
        &first_image.read(device),
        &first_hits,
        UVec2::new(13, 5),
        &colors,
    );
    assert_pixels(
        &second_image.read(device),
        &second_hits,
        UVec2::new(7, 1),
        &colors,
    );

    batch.set_count(device, 129).unwrap();
    let rays_c = packets(129, 200);
    let mut third = device.create_command_encoder(&Default::default());
    assert!(batch.record_uploaded(&mut third).is_err());
    assert!(
        batch
            .write_and_record(&software.queue, &mut third, &rays_c[..128])
            .is_err()
    );
    batch.grow(device, 129).unwrap();
    assert_eq!(batch.hits_buffer(), &original_hits);
    batch
        .write_and_record(&software.queue, &mut third, &rays_c)
        .unwrap();
    diagnostic.resize(device, UVec2::new(43, 3)).unwrap();
    diagnostic.record(&mut third, 129).unwrap();
    let third_hits = HitReadback::encode(device, &mut third, batch.hits_buffer(), 129);
    let third_image = image(device, &mut third, &diagnostic);
    software.queue.submit([third.finish()]);

    // Growth replaces query storage; the diagnostic deliberately retains its
    // original allocation until an explicit, successful rebind.
    batch.grow(device, 257).unwrap();
    assert_ne!(batch.hits_buffer(), &original_hits);
    assert_eq!((batch.capacity(), batch.active_count()), (257, 129));
    let mut fourth = device.create_command_encoder(&Default::default());
    assert!(batch.record_uploaded(&mut fourth).is_err());
    batch.rebind_snapshot(device, &upload_a).unwrap();
    let rays_d = packets(129, 300);
    let receipt_d = batch
        .write_and_record(&software.queue, &mut fourth, &rays_d)
        .unwrap();
    assert!(receipt_d.same_snapshot(&receipt_a));
    assert!(
        diagnostic
            .rebind_hits(device, batch.hits_buffer(), 128)
            .is_err()
    );
    assert_eq!(diagnostic.capacity(), 129);
    diagnostic.record(&mut fourth, 129).unwrap();
    let retained_binding = image(device, &mut fourth, &diagnostic);
    let color_target = diagnostic.color_texture().clone();
    let status_target = diagnostic.status_texture().clone();
    diagnostic
        .rebind_hits(device, batch.hits_buffer(), 257)
        .unwrap();
    assert_eq!(diagnostic.color_texture(), &color_target);
    assert_eq!(diagnostic.status_texture(), &status_target);
    diagnostic.record(&mut fourth, 129).unwrap();
    let grown_image = image(device, &mut fourth, &diagnostic);
    let fourth_hits = HitReadback::encode(device, &mut fourth, batch.hits_buffer(), 129);
    drop(upload_a);
    drop(upload_b);
    drop(batch);
    drop(diagnostic);
    software.queue.submit([fourth.finish()]);
    let third_hits = third_hits.read(device);
    let fourth_hits = fourth_hits.read(device);
    for (ray, actual) in rays_c.iter().zip(&third_hits) {
        assert_eq!(*actual, initial_hit(9, ray.cell));
    }
    for (ray, actual) in rays_d.iter().zip(&fourth_hits) {
        assert_eq!(*actual, initial_hit(7, ray.cell));
    }
    assert_pixels(
        &third_image.read(device),
        &third_hits,
        UVec2::new(43, 3),
        &colors,
    );
    assert_pixels(
        &retained_binding.read(device),
        &third_hits,
        UVec2::new(43, 3),
        &colors,
    );
    assert_pixels(
        &grown_image.read(device),
        &fourth_hits,
        UVec2::new(43, 3),
        &colors,
    );
    assert_eq!(receipt_a.count(), 65);
    assert_eq!(receipt_b.count(), 7);
    eprintln!(
        "centimetre reusable batch: 330 trace records, 459 diagnostic pixels; 65→7→129 active counts, preserved tail, rejected updates, explicit growth/rebind, ordered submissions without completion waits"
    );
}
