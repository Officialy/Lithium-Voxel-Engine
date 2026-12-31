use super::{CmGpuError, batch::check_batch};

fn limits() -> wgpu::Limits {
    wgpu::Limits {
        max_buffer_size: 48 * 130,
        max_storage_buffer_binding_size: 48 * 130,
        max_compute_workgroups_per_dimension: 3,
        max_compute_workgroup_size_x: 64,
        max_compute_invocations_per_workgroup: 64,
        ..wgpu::Limits::default()
    }
}

#[test]
fn cm_batch_admission_rejects_empty_and_over_capacity_counts() {
    for (capacity, active) in [(0, 0), (0, 1), (1, 0), (63, 64), (usize::MAX, 0)] {
        assert!(matches!(
            check_batch(&limits(), capacity, active),
            Err(CmGpuError::BatchCount)
        ));
    }
    assert_eq!(check_batch(&limits(), 1, 1).unwrap(), 48);
}

#[test]
fn cm_batch_admission_charges_capacity_even_for_a_small_active_prefix() {
    let mut limits = limits();
    limits.max_buffer_size = 6144;
    limits.max_storage_buffer_binding_size = 6144;
    assert_eq!(check_batch(&limits, 128, 1).unwrap(), 6144);
    assert_eq!(check_batch(&limits, 128, 128).unwrap(), 6144);
    assert!(matches!(
        check_batch(&limits, 129, 1),
        Err(CmGpuError::DeviceLimit(_))
    ));

    let mut smaller_buffer = limits.clone();
    smaller_buffer.max_buffer_size = 6143;
    assert!(matches!(
        check_batch(&smaller_buffer, 128, 1),
        Err(CmGpuError::DeviceLimit(_))
    ));
    limits.max_storage_buffer_binding_size = 6143;
    assert!(matches!(
        check_batch(&limits, 128, 1),
        Err(CmGpuError::DeviceLimit(_))
    ));
}

#[test]
fn cm_batch_dispatch_rounds_the_active_count_up_in_groups_of_64() {
    let mut limits = limits();
    limits.max_compute_workgroups_per_dimension = 1;
    for active in [1, 63, 64] {
        assert_eq!(check_batch(&limits, 130, active).unwrap(), 6240);
    }
    assert!(matches!(
        check_batch(&limits, 130, 65),
        Err(CmGpuError::DeviceLimit(_))
    ));
    limits.max_compute_workgroups_per_dimension = 2;
    for active in [65, 127, 128] {
        assert_eq!(check_batch(&limits, 130, active).unwrap(), 6240);
    }
    assert!(matches!(
        check_batch(&limits, 130, 129),
        Err(CmGpuError::DeviceLimit(_))
    ));
    limits.max_compute_workgroups_per_dimension = 0;
    assert!(matches!(
        check_batch(&limits, 130, 1),
        Err(CmGpuError::DeviceLimit(_))
    ));
}

#[test]
fn cm_batch_admission_requires_the_shaders_64_lane_workgroup() {
    let mut limits = limits();
    limits.max_compute_workgroup_size_x = 63;
    assert!(matches!(
        check_batch(&limits, 1, 1),
        Err(CmGpuError::DeviceLimit(_))
    ));
    limits.max_compute_workgroup_size_x = 64;
    limits.max_compute_invocations_per_workgroup = 63;
    assert!(matches!(
        check_batch(&limits, 1, 1),
        Err(CmGpuError::DeviceLimit(_))
    ));
    limits.max_compute_invocations_per_workgroup = 64;
    assert_eq!(check_batch(&limits, 1, 1).unwrap(), 48);
}

#[test]
fn cm_batch_record_and_host_byte_bounds_are_checked_before_allocation() {
    // Synthetic maximum limits exercise arithmetic admission only; these
    // sizes are never passed to a GPU or allocated by this test.
    let limits = wgpu::Limits {
        max_buffer_size: u64::MAX,
        max_storage_buffer_binding_size: u64::MAX,
        ..limits()
    };
    for capacity in [usize::MAX / 48 + 1, usize::MAX] {
        assert!(matches!(
            check_batch(&limits, capacity, 1),
            Err(CmGpuError::Overflow)
        ));
    }
    let last_capacity = usize::try_from(u32::MAX)
        .unwrap_or(usize::MAX)
        .min(usize::MAX / 48);
    assert_eq!(
        check_batch(&limits, last_capacity, 1).unwrap(),
        last_capacity as u64 * 48
    );
    if let Ok(too_many_records) = usize::try_from(u64::from(u32::MAX) + 1) {
        assert!(matches!(
            check_batch(&limits, too_many_records, 1),
            Err(CmGpuError::Overflow)
        ));
    }
}

#[test]
fn cm_batch_dispatch_is_bounded_at_the_u32_record_index_ceiling() {
    let mut limits = wgpu::Limits {
        max_buffer_size: u64::MAX,
        max_storage_buffer_binding_size: u64::MAX,
        max_compute_workgroups_per_dimension: u32::MAX,
        ..limits()
    };
    let last = usize::try_from(u32::MAX).unwrap();
    // A 32-bit host cannot represent the byte product. On a 64-bit host,
    // the last dispatch has 2^32 invocations, with one guarded tail lane.
    if last.checked_mul(48).is_none() {
        assert!(matches!(
            check_batch(&limits, last, last),
            Err(CmGpuError::Overflow)
        ));
        return;
    }
    assert_eq!(check_batch(&limits, last, last).unwrap(), 206_158_430_160);
    limits.max_compute_workgroups_per_dimension = 67_108_864;
    assert_eq!(check_batch(&limits, last, last).unwrap(), 206_158_430_160);
    limits.max_compute_workgroups_per_dimension = 67_108_863;
    assert!(matches!(
        check_batch(&limits, last, last),
        Err(CmGpuError::DeviceLimit(_))
    ));
}
