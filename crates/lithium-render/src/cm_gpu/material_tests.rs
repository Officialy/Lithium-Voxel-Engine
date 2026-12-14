use super::*;
use bytemuck::Zeroable;
use glam::UVec2;
use lithium_core::cm_store::RegistryKey;

fn pair() -> (CmHit, CmSurfacePoint) {
    let hit = CmHit {
        status: CmStatus::Hit as u32,
        material: 255,
        t_num: 1,
        t_den: 2,
        cell: [1, 1, 1],
        normal: [-1, 0, 1],
        ..CmHit::zeroed()
    };
    let point = CmSurfacePoint {
        position_q12: [4096, 4096, 8192],
        status: hit.status,
        material: hit.material,
        normal: hit.normal,
    };
    (hit, point)
}

#[test]
fn material_entry_planes_include_ties_and_rounded_secondary_edges() {
    let (hit, point) = pair();
    let table = CmMaterialTable::new(RegistryKey([1; 32]), [[9, 3, 1, 42]; 256]);
    let pixel = material_pixel(hit, point, &table);
    assert_eq!(pixel.rgba, [9, 3, 1, 42]);
    assert_eq!(
        pixel.status_flags,
        DIAGNOSTIC_MULTI | (33 << DIAGNOSTIC_FACE_SHIFT) | 1
    );
    let mut initial = hit;
    initial.normal = [0; 3];
    initial.t_num = 0;
    let initial_point = CmSurfacePoint {
        normal: [0; 3],
        ..point
    };
    assert_eq!(
        material_pixel(initial, initial_point, &table).status_flags,
        DIAGNOSTIC_INITIAL | 1
    );
    for bad in [
        CmSurfacePoint {
            position_q12: [4097, 4096, 8192],
            ..point
        },
        CmSurfacePoint {
            position_q12: [4096, 4095, 8192],
            ..point
        },
        CmSurfacePoint {
            normal: [0; 3],
            ..point
        },
        CmSurfacePoint {
            status: u32::MAX,
            ..point
        },
        CmSurfacePoint {
            material: 254,
            ..point
        },
    ] {
        let rejected = material_pixel(hit, bad, &table);
        assert_eq!(rejected.rgba, [0; 4]);
        assert_ne!(rejected.status_flags & DIAGNOSTIC_MALFORMED, 0);
    }
}

#[test]
fn material_uses_the_full_registry_and_never_colors_air_or_failures() {
    let a = RegistryKey([1; 32]);
    let mut b = a;
    b.0[31] ^= 1;
    let table = CmMaterialTable::new(a, [[255; 4]; 256]);
    assert!(table.check(a).is_ok());
    assert!(matches!(
        table.check(b),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    let (mut hit, mut point) = pair();
    for id in [0, 256, u32::MAX] {
        hit.material = id;
        point.material = id;
        assert_eq!(material_pixel(hit, point, &table).rgba, [0; 4]);
    }
    for raw in [0, 2, 3, 4, 5, 6, u32::MAX] {
        hit.status = raw;
        point.status = raw;
        let pixel = material_pixel(hit, point, &table);
        assert_eq!(pixel.rgba, [0; 4]);
        assert_eq!(
            pixel.status_flags,
            if raw <= 5 {
                raw
            } else {
                DIAGNOSTIC_UNKNOWN_STATUS
            }
        );
    }
}

#[test]
fn material_dimensions_and_binding_limits_are_checked() {
    let limits = wgpu::Limits::default();
    assert_eq!(admit(&limits, UVec2::new(19, 7), 133).unwrap(), 133);
    for (size, budget) in [
        (UVec2::ZERO, 1),
        (UVec2::new(19, 7), 132),
        (UVec2::MAX, usize::MAX),
    ] {
        assert!(admit(&limits, size, budget).is_err());
    }
    for limited in [
        wgpu::Limits {
            max_bindings_per_bind_group: 4,
            ..limits.clone()
        },
        wgpu::Limits {
            max_storage_buffers_per_shader_stage: 2,
            ..limits.clone()
        },
        wgpu::Limits {
            max_storage_textures_per_shader_stage: 1,
            ..limits.clone()
        },
        wgpu::Limits {
            max_compute_workgroups_per_dimension: 1,
            ..limits
        },
    ] {
        assert!(admit(&limited, UVec2::new(16, 16), 256).is_err());
    }
}

#[test]
fn material_shader_accepts_baseline_and_matches_storage_abis() {
    let source = material_shader_source();
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
    for (name, expected) in [
        ("cm_material_main", &[0, 1, 2, 3, 4][..]),
        ("cm_indexed_main", &[0, 1, 4][..]),
    ] {
        let index = module
            .entry_points
            .iter()
            .position(|entry| entry.name == name)
            .unwrap();
        assert_eq!(module.entry_points[index].workgroup_size, [8, 8, 1]);
        let entry = info.get_entry_point(index);
        let mut used: Vec<_> = module
            .global_variables
            .iter()
            .filter(|(handle, _)| !entry[*handle].is_empty())
            .map(|(_, var)| var.binding.as_ref().unwrap().binding)
            .collect();
        used.sort_unstable();
        assert_eq!(used, expected);
    }
    for (name, bytes, expected) in [
        (
            "CmHit",
            size_of::<CmHit>(),
            &[0, 4, 8, 12, 16, 28, 32, 44][..],
        ),
        (
            "CmSurfacePoint",
            size_of::<CmSurfacePoint>(),
            &[0, 12, 16, 28][..],
        ),
    ] {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(name))
            .unwrap();
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("expected {name}")
        };
        assert_eq!(*span as usize, bytes);
        assert_eq!(
            members.iter().map(|m| m.offset).collect::<Vec<_>>(),
            expected
        );
    }
}
