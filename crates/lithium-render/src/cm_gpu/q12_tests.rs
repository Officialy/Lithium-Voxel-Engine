use super::*;
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_scale::WORLD_LIMIT_CM;
use lithium_core::cm_tree::ExportWindow;

const Q: i32 = Q12_TICKS_PER_CM as i32;

fn window(anchor: [i64; 3], dimensions: [u32; 3]) -> ExportWindow {
    ExportWindow::new(RegionKey::new(anchor).unwrap(), dimensions).unwrap()
}

fn exact(window: ExportWindow, input: CmRayQ12) -> ExactRay {
    let cell = WorldVoxel::new(std::array::from_fn(|axis| {
        window.anchor_cm()[axis] + i64::from(input.cell[axis])
    }))
    .unwrap();
    ExactRay::segment(
        RayOrigin::new(
            cell,
            input.fraction_q12.map(|v| f64::from(v) / f64::from(Q)),
        )
        .unwrap(),
        input.displacement_q12.map(|v| f64::from(v) / f64::from(Q)),
    )
    .unwrap()
}

fn packet() -> CmRayQ12 {
    CmRayQ12 {
        cell: [17, 18, 19],
        work: 77,
        fraction_q12: [1, 2047, 4095],
        pad0: 0,
        displacement_q12: [-1, 65537, -4096],
        pad1: 0,
    }
}

#[test]
fn cm_q12_shader_has_baseline_capabilities_and_exact_wire_layout() {
    assert_eq!(Q12_TICKS_PER_CM, 4096);
    assert_eq!(size_of::<CmRayQ12>(), 48);
    assert_eq!(
        bytemuck::cast_slice::<CmRayQ12, u32>(&[packet()]),
        &[
            17,
            18,
            19,
            77,
            1,
            2047,
            4095,
            0,
            u32::MAX,
            65537,
            0xffff_f000,
            0
        ]
    );
    let source = shader_source_q12();
    assert_eq!(
        source,
        shader_source_q12_for(wgpu::Features::TIMESTAMP_QUERY)
    );
    let module = validate_q12(&source, naga::valid::Capabilities::empty());
    assert!(!module.types.iter().any(|(_, ty)| matches!(
        ty.inner.scalar(),
        Some(naga::Scalar::U64 | naga::Scalar::I64)
    )));
}

#[test]
fn cm_q12_native_products_require_shader_int64() {
    let source =
        shader_source_q12_for(wgpu::Features::SHADER_INT64 | wgpu::Features::TIMESTAMP_QUERY);
    let module = validate_q12(&source, naga::valid::Capabilities::SHADER_INT64);
    let result = module
        .functions
        .iter()
        .find(|(_, f)| f.name.as_deref() == Some("cm_q12_product"))
        .and_then(|(_, f)| f.result.as_ref())
        .expect("native cross product has a result");
    assert_eq!(
        module.types[result.ty].inner,
        naga::TypeInner::Scalar(naga::Scalar::U64)
    );
    assert!(
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .is_err()
    );
}

#[test]
fn cm_q12_wide_module_keeps_native_products_and_a_distinct_version() {
    let wide = validate_q12(&wide::source(), naga::valid::Capabilities::SHADER_INT64);
    let v1 = validate_q12(&shader_source_q12(), naga::valid::Capabilities::empty());
    for (module, version, limit) in [
        (&wide, wide::WIDE_VERSION, wide::ROOT_LIMIT),
        (&v1, SNAPSHOT_VERSION, 2),
    ] {
        for (name, value) in [("CM_GPU_VERSION", version), ("CM_ROOT_LIMIT", limit)] {
            let (_, constant) = module
                .constants
                .iter()
                .find(|(_, c)| c.name.as_deref() == Some(name))
                .unwrap();
            assert!(
                matches!(module.global_expressions[constant.init], naga::Expression::Literal(naga::Literal::U32(n)) if n == value)
            );
        }
    }
    assert_ne!(wide::WIDE_VERSION, SNAPSHOT_VERSION);
    assert!(
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty()
        )
        .validate(&wide)
        .is_err()
    );
}

fn validate_q12(source: &str, capabilities: naga::valid::Capabilities) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), capabilities)
        .validate(&module)
        .unwrap();
    let (_, ticks) = module
        .constants
        .iter()
        .find(|(_, constant)| constant.name.as_deref() == Some("CM_Q12_TICKS"))
        .unwrap();
    let naga::Expression::Literal(naga::Literal::U32(shader_ticks)) =
        &module.global_expressions[ticks.init]
    else {
        panic!("Q12 shader scale must be an explicit u32 literal");
    };
    assert_eq!(*shader_ticks, Q12_TICKS_PER_CM);
    assert_eq!(module.entry_points.len(), 1);
    assert_eq!(module.entry_points[0].name, "cm_trace_q12_main");
    assert_eq!(module.entry_points[0].workgroup_size, [64, 1, 1]);
    for (name, expected) in [
        ("CmRayQ12", &[0, 12, 16, 28, 32, 44][..]),
        ("CmHit", &[0, 4, 8, 12, 16, 28, 32, 44][..]),
    ] {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(name))
            .unwrap();
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("{name} must be a structure");
        };
        assert_eq!(*span, 48);
        let offsets: Vec<_> = members.iter().map(|member| member.offset).collect();
        assert_eq!(offsets, expected, "{name}");
    }
    module
}

#[test]
fn cm_q12_roundtrip_preserves_ticks_at_negative_and_far_anchors() {
    for anchor in [
        [-1; 3],
        [WORLD_LIMIT_CM / 512 - 3; 3],
        [-WORLD_LIMIT_CM / 512; 3],
    ] {
        let window = window(anchor, [2; 3]);
        for fraction in [0, 1, 2, 1023, 1024, 2047, 2048, 4094, 4095] {
            let input = CmRayQ12 {
                cell: [511, 1, 1023],
                fraction_q12: [fraction, 4095, 2048],
                displacement_q12: [512 * Q, -2 * Q + 2, -1023 * Q],
                ..packet()
            };
            let cpu = exact(window, input);
            assert_eq!(
                CmRayQ12::from_exact(window, &cpu, input.work).unwrap(),
                input
            );
            let decoded = input.to_exact(window).unwrap();
            assert_eq!(decoded.origin(), cpu.origin());
            assert_eq!(decoded.displacement_cm(), cpu.displacement_cm());
        }
    }
}

#[test]
fn cm_q12_adaptation_rejects_rounding_and_outside_endpoints() {
    let window = window([0; 3], [2; 3]);
    let cell = WorldVoxel::new([1; 3]).unwrap();
    for (fraction, displacement) in [
        ([0.1, 0.0, 0.0], [1.0, 0.0, 0.0]),
        ([1.0 / 8192.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        ([0.0; 3], [1.0 / 8192.0, 0.0, 0.0]),
        ([0.0; 3], [0.1, 0.0, 0.0]),
        ([0.0; 3], [1024.0, 0.0, 0.0]),
        ([0.0; 3], [-1.0 - 1.0 / 4096.0, 0.0, 0.0]),
    ] {
        let ray = ExactRay::segment(RayOrigin::new(cell, fraction).unwrap(), displacement).unwrap();
        assert!(CmRayQ12::from_exact(window, &ray, 10).is_err());
    }
    let boundary = CmRayQ12 {
        cell: [0; 3],
        fraction_q12: [0; 3],
        displacement_q12: [1024 * Q, 0, 0],
        ..packet()
    };
    assert!(boundary.to_exact(window).is_ok());
    let negative = CmRayQ12 {
        cell: [1023, 1, 1],
        fraction_q12: [4095, 0, 0],
        displacement_q12: [-1024 * Q + 1, 0, 0],
        ..packet()
    };
    assert!(negative.to_exact(window).is_ok());
    let one = self::window([0; 3], [1; 3]);
    let half = CmRayQ12 {
        displacement_q12: [512 * Q, 0, 0],
        ..boundary
    };
    assert!(half.to_exact(one).is_ok());
    assert!(boundary.to_exact(one).is_err());
    let wide = self::window([0; 3], [3, 1, 1]);
    assert!(CmRayQ12::from_exact(wide, &exact(window, boundary), 10).is_err());
}

#[test]
fn cm_q12_raw_packet_validation_precedes_integer_arithmetic() {
    let window = window([0; 3], [2; 3]);
    let ordinary = packet();
    let mut bad = Vec::new();
    for cell in [[-1, 0, 0], [1024, 0, 0], [i32::MIN, 0, 0], [i32::MAX, 0, 0]] {
        bad.push(CmRayQ12 { cell, ..ordinary });
    }
    for fraction in [4096, u32::MAX] {
        bad.push(CmRayQ12 {
            fraction_q12: [fraction, 0, 0],
            ..ordinary
        });
    }
    for displacement in [1024 * Q + 1, -1024 * Q - 1, i32::MIN, i32::MAX] {
        bad.push(CmRayQ12 {
            displacement_q12: [displacement, 0, 0],
            ..ordinary
        });
    }
    bad.extend([
        CmRayQ12 {
            pad0: 1,
            ..ordinary
        },
        CmRayQ12 {
            pad1: 1,
            ..ordinary
        },
        CmRayQ12 {
            displacement_q12: [0; 3],
            ..ordinary
        },
    ]);
    for input in bad {
        assert!(input.to_exact(window).is_err(), "{input:?}");
    }
    assert!(
        CmRayQ12 {
            work: 0,
            ..ordinary
        }
        .to_exact(window)
        .is_ok()
    );
}

#[test]
fn cm_q12_preserves_every_quarter_origin_and_integer_displacement() {
    let window = window([-1; 3], [2; 3]);
    for qz in 0..4 {
        for qy in 0..4 {
            for qx in 0..4 {
                let old = CmRay {
                    cell: [512; 3],
                    work: 91,
                    fraction_q: [qx, qy, qz],
                    pad0: 0,
                    displacement: [-511, 7, 511],
                    pad1: 0,
                };
                let cpu = old.to_exact(window).unwrap();
                let new = CmRayQ12::from_exact(window, &cpu, old.work).unwrap();
                assert_eq!(new.cell, old.cell);
                assert_eq!(new.fraction_q12, old.fraction_q.map(|q| q * 1024));
                assert_eq!(new.displacement_q12, old.displacement.map(|d| d * Q));
                let decoded = new.to_exact(window).unwrap();
                assert_eq!(decoded.origin(), cpu.origin());
                assert_eq!(decoded.displacement_cm(), cpu.displacement_cm());
            }
        }
    }
}
