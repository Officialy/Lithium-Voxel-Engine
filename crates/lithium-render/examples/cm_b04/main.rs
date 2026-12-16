//! B04: one test building, then the 64 m city of eight blocks with
//! repeated brick walls and windows, at two anchors. Every ray is checked
//! against an independent brute-force walk over the integer membership
//! function. Exports are compared by leaf codec and record counts. Build
//! and export times are printed for information only.
//! B06 uses the single building with --destructible or the full two-storey
//! fixture with --b06. The latter also supports a ten-minute churn check.

mod city;
#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_clock.rs"]
mod cm_clock;
#[path = "../support/cm_compare.rs"]
mod cm_compare;
#[path = "../support/cm_discrete.rs"]
mod cm_discrete;
#[path = "../support/cm_segment.rs"]
mod cm_segment;
#[path = "../support/cm_software.rs"]
mod cm_software;
#[path = "../support/cm_timing.rs"]
mod cm_timing;
#[path = "../support/cm_walk.rs"]
mod cm_walk;
mod destructible;
#[path = "../support/cm_scene_gpu.rs"]
mod gpu;
#[path = "../support/cm_scene_oracle.rs"]
mod oracle;
mod rays;
#[path = "../support/cm_scene_time.rs"]
mod time;

use city::Scene;
use cm_segment::Segment;
use cm_software::Result;
use gpu::Target;
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WORLD_LIMIT_CM};
use lithium_core::cm_leaf::LeafCodec;
use lithium_core::cm_tree::{
    CellBox, ExportLimits, ExportWindow, Query, SnapshotExport, TreeLimits,
};
use std::time::Instant;

/// Prefix of every summary and error line from the shared scene modules.
const SCENE: &str = "B04";
/// Material groups in the hit summaries.
const GROUPS: [(&str, &[u8]); 7] = [
    ("ground", &[city::GROUND]),
    ("mortar", &[city::MORTAR]),
    ("frame", &[city::FRAME]),
    ("floor", &[city::FLOOR]),
    ("brick", &city::BRICK_IDS),
    ("mosaic", &city::MOSAIC_IDS),
    ("sign", &city::SIGN_IDS),
];

const LIMITS: TreeLimits = TreeLimits {
    leaf_bytes: 1 << 28,
    leaf_entries: 1 << 20,
    branches: 1 << 23,
    regions: 13 * 4 * 13,
    edits: 0,
};
const EXPORT: ExportLimits = ExportLimits {
    roots: 13 * 4 * 13,
    branches: 1 << 23,
    child_refs: 1 << 26,
    leaves: 1 << 23,
    leaf_bytes: 1 << 30,
};

/// Windows near the origin and against the world edge.
fn windows(regions: [u32; 3], near: [i64; 3]) -> Result<[ExportWindow; 2]> {
    let edge = WORLD_LIMIT_CM / REGION_EDGE_CM;
    let [nx, ny, _] = regions.map(i64::from);
    Ok([
        ExportWindow::new(RegionKey::new(near)?, regions)?,
        ExportWindow::new(RegionKey::new([edge - nx, edge - ny, -edge])?, regions)?,
    ])
}

fn whole(window: ExportWindow) -> Result<CellBox> {
    let anchor = window.anchor_cm();
    let extent = window.extent_cm().map(i64::from);
    Ok(CellBox::new(
        anchor,
        std::array::from_fn(|i| anchor[i] + extent[i]),
    )?)
}

fn export_shape(export: &SnapshotExport) -> [usize; 4] {
    [
        export.branches().len(),
        export.children().len(),
        export.leaves().len(),
        export.leaves().iter().map(|leaf| leaf.encoded_len()).sum(),
    ]
}

fn same_export(a: &SnapshotExport, b: &SnapshotExport) -> bool {
    a.roots() == b.roots()
        && a.branches() == b.branches()
        && a.children() == b.children()
        && a.leaves() == b.leaves()
}

/// Distinct leaves by codec: binary, palette2, palette4, raw8, sparse.
fn codecs(export: &SnapshotExport) -> [usize; 5] {
    let mut counts = [0; 5];
    for leaf in export.leaves() {
        let slot = match leaf.codec() {
            LeafCodec::Binary => 0,
            LeafCodec::Palette2 => 1,
            LeafCodec::Palette4 => 2,
            LeafCodec::Raw8 => 3,
            LeafCodec::Sparse => 4,
            // Uniform content collapses to uniform nodes, never leaves.
            LeafCodec::Uniform => continue,
        };
        counts[slot] += 1;
    }
    counts
}

/// What to build, where, and which rays to check.
struct Plan {
    label: &'static str,
    regions: [u32; 3],
    near: [i64; 3],
    scene: Scene,
    segments: Vec<Segment>,
    /// Also export a copy per occurrence and upload it.
    copied: bool,
}

fn one() -> Result<Plan> {
    let scene = city::one();
    let mut segments = rays::grid(&rays::ONE_EYES, rays::ONE_RANGE_CM)?;
    segments.extend(rays::seams(&scene.buildings[0]));
    Ok(Plan {
        label: "building",
        regions: city::ONE_REGIONS,
        near: [-1, -1, -1],
        scene,
        segments,
        copied: true,
    })
}

fn city() -> Result<Plan> {
    let scene = city::city();
    let mut segments = rays::grid(&rays::CITY_EYES, rays::CITY_RANGE_CM)?;
    segments.extend(rays::seams(&scene.buildings[0]));
    Ok(Plan {
        label: "city",
        regions: city::CITY_REGIONS,
        near: [-6, -1, -6],
        scene,
        segments,
        copied: false,
    })
}

/// Build both anchors, check volume, exports and every ray against the
/// brute-force walk, then GPU parity of every export form if a target is
/// given, and timing of the shared and compact forms on a named discrete
/// adapter.
fn run(plan: Plan, target: Option<Target>) -> Result<()> {
    let Plan {
        label,
        regions,
        near,
        scene,
        segments,
        copied,
    } = plan;
    let material = |p: [i64; 3]| scene.material(p);
    let mut forms = Vec::new();
    if copied {
        forms.push("copied");
    }
    forms.extend(["shared", "compact"]);
    let mut tallies = Vec::new();
    let mut exports: Vec<Vec<SnapshotExport>> = Vec::new();
    let mut snapshots = Vec::new();
    let mut cells = None;
    for window in windows(regions, near)? {
        let clock = Instant::now();
        let world = city::build(window, &scene, LIMITS)?;
        let built = clock.elapsed().as_secs_f64();
        let stats = world.leaf_stats();
        let snapshot = world.snapshot();
        let expected = *cells.get_or_insert_with(|| scene.cells(window));
        if snapshot.present_count(whole(window)?, oracle::WORK) != Query::Ready(expected) {
            return Err(format!("B04 {label} volume differs from {expected} cells").into());
        }
        let clock = Instant::now();
        let mut forms_out = Vec::new();
        if copied {
            forms_out.push(snapshot.export(window, EXPORT)?);
        }
        forms_out.push(snapshot.export_shared(window, EXPORT)?);
        forms_out.push(snapshot.export_compact(window, EXPORT)?);
        let exported = clock.elapsed().as_secs_f64();
        let shapes: Vec<_> = forms_out.iter().map(export_shape).collect();
        let [shared, compact] = [&shapes[shapes.len() - 2], &shapes[shapes.len() - 1]];
        if shared[2] != stats.live_entries
            || shared[3] != stats.serialized_payload
            || compact[2..] != shared[2..]
            || compact[0] > shared[0]
        {
            return Err(
                format!("B04 {label} shared or compact export differs from the interner").into(),
            );
        }
        let [binary, palette2, palette4, raw8, sparse] = codecs(&forms_out[forms_out.len() - 1]);
        if palette2 == 0 || palette4 == 0 || raw8 == 0 {
            return Err(format!("B04 {label} lacks a multi-material codec").into());
        }
        eprintln!(
            "B04 {label} anchor={:?} cells={expected} unique_leaves={} serialized={} codecs binary={binary} palette2={palette2} palette4={palette4} raw8={raw8} sparse={sparse} (build {built:.1} s, exports {exported:.1} s)",
            window.anchor_cm(),
            shared[2],
            shared[3],
        );
        for (form, shape) in forms.iter().zip(&shapes) {
            eprintln!(
                "B04 {label} {form} branches={} child_refs={} leaves={} leaf_bytes={}",
                shape[0], shape[1], shape[2], shape[3]
            );
        }
        tallies.push(oracle::check(window, &snapshot, &segments, &material)?);
        exports.push(forms_out);
        snapshots.push(snapshot);
    }
    if !(0..forms.len()).all(|f| same_export(&exports[0][f], &exports[1][f]))
        || tallies[0] != tallies[1]
    {
        return Err(format!("B04 {label} translation changed the export or hits").into());
    }
    let t = &tallies[0];
    if t.faces[3] == 0 || t.faces[4] == 0 {
        return Err(
            format!("B04 {label} seams must enter through two and three tied faces").into(),
        );
    }
    let flat = oracle::flat_walks(&segments, &material);
    eprintln!("B04 {label} rays={} {}", segments.len(), t.summary(&GROUPS));
    if [city::FRAME, city::FLOOR]
        .iter()
        .any(|&id| t.materials[usize::from(id)] == 0)
    {
        return Err(format!("B04 {label} rays must reach window frames and floors").into());
    }
    eprintln!(
        "B04 {label} flat walks 1cm={} 32cm={} 512cm={}",
        flat[0], flat[1], flat[2]
    );
    if let Some(target) = target {
        let anchor = |i: usize| gpu::Anchor {
            snapshot: &snapshots[i],
            exports: exports[i].iter().collect(),
        };
        let parity = gpu::check(&target, [anchor(0), anchor(1)], &segments, false)?;
        let probes = &parity.probes;
        let total = probes.total() as f64;
        eprintln!(
            "B04 {label} cells_per_probe 1cm={:.2} 32cm={:.2} 512cm={:.3} lane_utilization_proxy={:.3}",
            flat[0] as f64 / total,
            flat[1] as f64 / total,
            flat[2] as f64 / total,
            probes.lane_utilization()
        );
        if matches!(target, Target::Hardware(_)) {
            time::run(&parity, &forms, &pitch_sets(segments.len()))?;
        }
    }
    Ok(())
}

/// All packets, then each pitch's view packets. Views are ordered eye,
/// yaw, pitch, so a view packet's pitch is its view index modulo the pitch
/// count; the trailing seams belong only to the full set.
fn pitch_sets(count: usize) -> Vec<time::Set> {
    let pixels = (rays::SIZE.x * rays::SIZE.y) as usize;
    let pitches = rays::PITCHES.len();
    let views = count - count % pixels;
    let pitch = |p: usize| (0..views).filter(|i| (i / pixels) % pitches == p).collect();
    vec![
        time::Set {
            name: "all",
            indices: (0..count).collect(),
        },
        time::Set {
            name: "lowered",
            indices: pitch(0),
        },
        time::Set {
            name: "level",
            indices: pitch(1),
        },
        time::Set {
            name: "raised",
            indices: pitch(2),
        },
    ]
}

const USAGE: &str =
    "usage: cm_b04 [--city | --destructible | --b06 [--churn]] [--software | --hardware NAME]";

#[derive(Debug, PartialEq)]
enum Fixture {
    Building,
    City,
    Destructible,
    Full { churn: bool },
}

fn parse(args: &[&str]) -> Result<(Fixture, Option<Target>)> {
    let (fixture, rest) = match args {
        ["--city", rest @ ..] => (Fixture::City, rest),
        ["--destructible", rest @ ..] => (Fixture::Destructible, rest),
        ["--b06", "--churn", rest @ ..] => (Fixture::Full { churn: true }, rest),
        ["--b06", rest @ ..] => (Fixture::Full { churn: false }, rest),
        rest => (Fixture::Building, rest),
    };
    let target = match rest {
        [] => None,
        ["--software"] => Some(Target::Software),
        ["--hardware", name] if !name.is_empty() && !name.starts_with("--") => {
            Some(Target::Hardware((*name).into()))
        }
        _ => return Err(USAGE.into()),
    };
    Ok((fixture, target))
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match parse(&args)? {
        (Fixture::Building, target) => run(one()?, target),
        (Fixture::City, target) => run(city()?, target),
        (Fixture::Destructible, target) => destructible::run(target),
        (Fixture::Full { churn }, target) => destructible::run_full(target, churn),
    }
}

#[test]
fn arguments_select_scene_and_target_without_fallback() {
    assert_eq!(
        parse(&["--b06"]).ok(),
        Some((Fixture::Full { churn: false }, None))
    );
    assert_eq!(
        parse(&["--b06", "--churn"]).ok(),
        Some((Fixture::Full { churn: true }, None))
    );
    assert_eq!(
        parse(&["--b06", "--software"]).ok(),
        Some((Fixture::Full { churn: false }, Some(Target::Software)))
    );
    assert_eq!(
        parse(&["--b06", "--churn", "--hardware", "RTX"]).ok(),
        Some((
            Fixture::Full { churn: true },
            Some(Target::Hardware("RTX".into()))
        ))
    );
    assert!(matches!(
        parse(&["--destructible", "--software"]),
        Ok((Fixture::Destructible, Some(Target::Software)))
    ));
    assert!(matches!(parse(&[]), Ok((Fixture::Building, None))));
    assert!(matches!(parse(&["--city"]), Ok((Fixture::City, None))));
    assert!(matches!(
        parse(&["--city", "--software"]),
        Ok((Fixture::City, Some(Target::Software)))
    ));
    assert_eq!(
        parse(&["--hardware", "NVIDIA GeForce RTX 3070 Ti"]).ok(),
        Some((
            Fixture::Building,
            Some(Target::Hardware("NVIDIA GeForce RTX 3070 Ti".into()))
        ))
    );
    for bad in [
        &["--churn"][..],
        &["--destructible", "--churn"],
        &["--b06", "--city"],
        &["--b06", "--churn", "--churn"],
        &["--hardware"][..],
        &["--hardware", ""],
        &["--software", "--city"],
        &["--city", "--city"],
        &["--city", "--destructible"],
        &["--destructible", "--city"],
        &["--hardware", "x", "--software"],
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn one_building_matches_the_brute_force_walk_at_both_anchors() -> Result<()> {
    run(one()?, None)
}
