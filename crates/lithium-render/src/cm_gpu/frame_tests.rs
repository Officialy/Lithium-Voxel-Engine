use super::*;
use glam::UVec2;

fn hit(material: u32, normal: [i32; 3]) -> CmHit {
    CmHit {
        status: 1,
        material,
        t_num: u32::from(normal != [0; 3]),
        t_den: 2,
        cell: [17, 18, 19],
        probes: 4,
        normal,
        pad: 0,
    }
}

#[test]
fn diagnostic_status_colors_and_unknown_words_are_golden() {
    let palette = [[64, 128, 192, 0]; 256];
    for (status, step, dark, bright) in [
        (0, 1, [16, 24, 32, 255], [16, 24, 32, 255]),
        (2, 8, [64, 48, 0, 255], [255, 192, 0, 255]),
        (3, 4, [64, 24, 0, 255], [255, 96, 0, 255]),
        (4, 4, [64, 0, 12, 255], [255, 0, 48, 255]),
        (5, 2, [8, 24, 64, 255], [32, 96, 255, 255]),
        (6, 1, [48, 0, 48, 255], [255, 0, 255, 255]),
        (255, 1, [48, 0, 48, 255], [255, 0, 255, 255]),
        (u32::MAX, 1, [48, 0, 48, 255], [255, 0, 255, 255]),
    ] {
        let input = CmHit {
            status,
            material: u32::MAX,
            normal: [i32::MIN, 2, i32::MAX],
            t_den: 0,
            ..hit(0, [0; 3])
        };
        let expected_status = if status <= 5 { status } else { 255 };
        assert_eq!(
            diagnostic_pixel(input, UVec2::ZERO, &palette),
            DiagnosticPixel {
                rgba: dark,
                status_flags: expected_status
            }
        );
        assert_eq!(
            diagnostic_pixel(input, UVec2::new(step, 0), &palette),
            DiagnosticPixel {
                rgba: bright,
                status_flags: expected_status
            }
        );
        if status != 3 {
            assert_eq!(
                diagnostic_pixel(input, UVec2::new(step, step), &palette).rgba,
                dark
            );
        } else {
            assert_eq!(
                diagnostic_pixel(input, UVec2::new(step, 100), &palette).rgba,
                bright
            );
        }
    }
}

#[test]
fn diagnostic_hit_faces_shading_and_alpha_are_golden() {
    for alpha in [0, 1, 127, 255] {
        let mut palette = [[64, 128, 192, alpha]; 256];
        for (normal, rgb, face_bit) in [
            ([-1, 0, 0], [52, 104, 156], 8),
            ([1, 0, 0], [40, 80, 120], 9),
            ([0, -1, 0], [32, 64, 96], 10),
            ([0, 1, 0], [64, 128, 192], 11),
            ([0, 0, -1], [56, 112, 168], 12),
            ([0, 0, 1], [44, 88, 132], 13),
        ] {
            assert_eq!(
                diagnostic_pixel(hit(7, normal), UVec2::ZERO, &palette),
                DiagnosticPixel {
                    rgba: [rgb[0], rgb[1], rgb[2], alpha],
                    status_flags: 1 | (1 << face_bit)
                }
            );
        }
        assert_eq!(
            diagnostic_pixel(hit(0, [0; 3]), UVec2::ZERO, &palette),
            DiagnosticPixel {
                rgba: [32, 64, 96, alpha],
                status_flags: 1 | (1 << 14)
            }
        );
        assert_eq!(
            diagnostic_pixel(hit(0, [0; 3]), UVec2::new(2, 0), &palette).rgba,
            [48, 96, 144, alpha]
        );
        for (normal, face_bits) in [
            ([-1, 1, 0], (1 << 8) | (1 << 11)),
            ([1, -1, 1], (1 << 9) | (1 << 10) | (1 << 13)),
        ] {
            let flags = 1 | face_bits | (1 << 15);
            assert_eq!(
                diagnostic_pixel(hit(7, normal), UVec2::ZERO, &palette),
                DiagnosticPixel {
                    rgba: [24, 48, 72, alpha],
                    status_flags: flags
                }
            );
            assert_eq!(
                diagnostic_pixel(hit(7, normal), UVec2::new(1, 0), &palette),
                DiagnosticPixel {
                    rgba: [64, 128, 192, alpha],
                    status_flags: flags
                }
            );
        }
        palette[255] = [255, 1, 0, alpha];
        assert_eq!(
            diagnostic_pixel(hit(255, [0, -1, 0]), UVec2::ZERO, &palette).rgba,
            [128, 1, 0, alpha]
        );
    }
}

#[test]
fn diagnostic_malformed_hits_do_not_index_or_normalize_invalid_values() {
    let palette = [[64, 128, 192, 0]; 256];
    let base = hit(7, [-1, 0, 0]);
    for input in [
        CmHit {
            material: 256,
            ..base
        },
        CmHit {
            material: u32::MAX,
            ..base
        },
        CmHit {
            normal: [i32::MIN, 0, 0],
            ..base
        },
        CmHit {
            normal: [0, 2, 0],
            ..base
        },
        CmHit {
            normal: [0, 0, i32::MAX],
            ..base
        },
        CmHit { pad: 1, ..base },
        CmHit { t_den: 0, ..base },
        CmHit { t_num: 2, ..base },
        CmHit {
            t_num: u32::MAX,
            ..base
        },
        CmHit {
            normal: [0; 3],
            t_num: 1,
            ..base
        },
    ] {
        let dark = diagnostic_pixel(input, UVec2::ZERO, &palette);
        assert_eq!(dark.rgba, [48, 0, 48, 255], "{input:?}");
        assert_eq!(dark.status_flags & 255, 1);
        assert_ne!(dark.status_flags & (1 << 16), 0);
        assert_eq!(
            diagnostic_pixel(input, UVec2::new(1, 0), &palette).rgba,
            [255, 0, 255, 255]
        );
    }
}

#[test]
fn diagnostic_admission_checks_counts_bytes_and_actual_device_limits() {
    let base = wgpu::Limits::default();
    let size = UVec2::new(17, 9);
    let usage = wgpu::BufferUsages::STORAGE;
    let check = |limits: &wgpu::Limits, capacity, size, max_pixels, bytes, usage| {
        diagnostic::check_limits(limits, capacity, size, max_pixels, bytes, usage)
    };
    assert_eq!(
        check(&base, 257, size, 257, 257 * 48, usage).unwrap(),
        257 * 48
    );
    for (capacity, size, max_pixels, bytes, usage) in [
        (257, UVec2::new(0, 9), 257, 257 * 48, usage),
        (257, UVec2::new(17, 0), 257, 257 * 48, usage),
        (0, UVec2::ONE, 257, 257 * 48, usage),
        (152, size, 257, 257 * 48, usage),
        (257, size, 0, 257 * 48, usage),
        (257, size, 152, 257 * 48, usage),
        (257, size, 257, 257 * 48 - 1, usage),
        (257, size, 257, 257 * 48, wgpu::BufferUsages::COPY_SRC),
    ] {
        assert!(check(&base, capacity, size, max_pixels, bytes, usage).is_err());
    }
    for limits in [
        wgpu::Limits {
            max_buffer_size: 257 * 48 - 1,
            ..base.clone()
        },
        wgpu::Limits {
            max_storage_buffer_binding_size: 257 * 48 - 1,
            ..base.clone()
        },
        wgpu::Limits {
            max_texture_dimension_2d: 16,
            ..base.clone()
        },
        wgpu::Limits {
            max_compute_workgroups_per_dimension: 1,
            ..base.clone()
        },
        wgpu::Limits {
            max_compute_workgroup_size_x: 7,
            ..base.clone()
        },
        wgpu::Limits {
            max_compute_workgroup_size_y: 7,
            ..base.clone()
        },
        wgpu::Limits {
            max_compute_workgroup_size_z: 0,
            ..base.clone()
        },
        wgpu::Limits {
            max_compute_invocations_per_workgroup: 63,
            ..base.clone()
        },
        wgpu::Limits {
            max_storage_textures_per_shader_stage: 1,
            ..base.clone()
        },
        wgpu::Limits {
            max_storage_buffers_per_shader_stage: 1,
            ..base.clone()
        },
        wgpu::Limits {
            max_bindings_per_bind_group: 3,
            ..base.clone()
        },
    ] {
        assert!(check(&limits, 257, size, 257, 257 * 48, usage).is_err());
    }
    if let Ok(capacity) = usize::try_from(u64::from(u32::MAX) + 1) {
        let huge = wgpu::Limits {
            max_buffer_size: u64::MAX,
            max_storage_buffer_binding_size: u64::MAX,
            ..base
        };
        assert!(matches!(
            check(&huge, capacity, UVec2::ONE, 1, capacity as u64 * 48, usage),
            Err(DiagnosticError::Overflow)
        ));
    }
}

fn constant(module: &naga::Module, expression: naga::Handle<naga::Expression>) -> u32 {
    match module.global_expressions[expression] {
        naga::Expression::Literal(naga::Literal::U32(value)) => value,
        naga::Expression::Constant(handle) => constant(module, module.constants[handle].init),
        naga::Expression::Binary {
            op: naga::BinaryOperator::ShiftLeft,
            left,
            right,
        } => constant(module, left) << constant(module, right),
        ref other => panic!("unexpected diagnostic constant expression: {other:?}"),
    }
}

#[test]
fn diagnostic_shader_is_baseline_wgsl_with_matching_hit_layout_and_flags() {
    let source = diagnostic_shader_source();
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
    assert_eq!(module.entry_points.len(), 1);
    assert_eq!(module.entry_points[0].name, "cm_diagnostic_main");
    assert_eq!(module.entry_points[0].workgroup_size, [8, 8, 1]);
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("CmHit"))
        .unwrap();
    let naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("CmHit must be a storage structure");
    };
    assert_eq!(*span, size_of::<CmHit>() as u32);
    assert_eq!(
        members
            .iter()
            .map(|member| member.offset)
            .collect::<Vec<_>>(),
        [0, 4, 8, 12, 16, 28, 32, 44]
    );
    for (name, value) in [
        ("CM_DIAG_STATUS_MASK", DIAGNOSTIC_STATUS_MASK),
        ("CM_DIAG_UNKNOWN", DIAGNOSTIC_UNKNOWN_STATUS),
        ("CM_DIAG_FACE_SHIFT", DIAGNOSTIC_FACE_SHIFT),
        ("CM_DIAG_FACE_MASK", DIAGNOSTIC_FACE_MASK),
        ("CM_DIAG_INITIAL", DIAGNOSTIC_INITIAL),
        ("CM_DIAG_MULTI", DIAGNOSTIC_MULTI),
        ("CM_DIAG_MALFORMED", DIAGNOSTIC_MALFORMED),
    ] {
        let (_, item) = module
            .constants
            .iter()
            .find(|(_, item)| item.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(constant(&module, item.init), value, "{name}");
    }
}
