//! Full-size B01/B09 correctness fixture, with optional device timing of
//! the verified orbit packets on one named discrete adapter.

#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_clock.rs"]
mod cm_clock;
#[path = "../support/cm_discrete.rs"]
mod cm_discrete;
#[path = "../support/cm_software.rs"]
mod cm_software;
#[path = "../support/cm_timing.rs"]
mod cm_timing;
#[path = "../support/cm_walk.rs"]
mod cm_walk;
mod fixture;
mod gpu;
mod measure;
mod preview;
mod rays;
mod time;

use cm_software::Result;
use fixture::Layout;
use glam::UVec2;
use gpu::Target;
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WORLD_LIMIT_CM};
use lithium_core::cm_tree::{ExportWindow, Query, SnapshotExport, TreeSnapshot};
use lithium_render::cm_gpu::{CmGpuError, CmRayQ12, HEADER_WORDS, PackedSnapshot, WideRayQ12};
use rays::Segment;

const REGIONS: [u32; 3] = [24, 11, 24];
const CENTER: [i64; 3] = [6160, 2560, 6160];
const HALF_EDGE: i64 = 6000;
const WORK: u32 = 256;

fn windows() -> Result<[ExportWindow; 2]> {
    let edge = WORLD_LIMIT_CM / REGION_EDGE_CM;
    let near = RegionKey::new([-12, -5, -12])?;
    let far = RegionKey::new([edge - 24, edge - 11, -edge])?;
    Ok([
        ExportWindow::new(near, REGIONS)?,
        ExportWindow::new(far, REGIONS)?,
    ])
}

struct Scene {
    window: ExportWindow,
    tree: TreeSnapshot,
}

impl Scene {
    fn build(window: ExportWindow) -> Result<Self> {
        let tree = fixture::build(window)?;
        fixture::check(&tree, window)?;
        Ok(Self { window, tree })
    }

    fn verify(&self, segment: Segment) -> Result<Option<u64>> {
        let ray = segment.exact(self.window)?;
        let expected = segment.entry()?;
        match (expected, self.tree.raycast(&ray, WORK as usize)) {
            (None, Query::Ready(None)) => Ok(None),
            (Some(entry), Query::Ready(Some(hit)))
                if hit.material == 3
                    && hit.revision == self.tree.revision()
                    && hit.faces.map(|f| f.normals()) == Some(entry.normal)
                    && hit.cell.cm()
                        == std::array::from_fn(|i| self.window.anchor_cm()[i] + entry.cell[i])
                    && close(hit.t_m, segment.length_m() * entry.fraction()) =>
            {
                Ok(Some(hit.t_m.to_bits()))
            }
            mismatch => Err(format!("plane mismatch {segment:?} {mismatch:?}").into()),
        }
    }
}

// The CPU distance is approximate. One tick moves the entry by at least
// 1/4096 of a centimetre, far beyond this relative tolerance.
fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-12 * expected.abs()
}

fn check(near: &Scene, far: &Scene, segments: &[Segment]) -> Result<()> {
    let mut hits = 0;
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    let mut peak = 0;
    for &ray in segments {
        let distance = near.verify(ray)?;
        if distance != far.verify(ray)? {
            return Err(format!("B09 distance differs for {ray:?}").into());
        }
        hits += usize::from(distance.is_some());
        for i in 0..3 {
            let start = ray.start[i];
            let end = start + i64::from(ray.delta[i]);
            lo[i] = lo[i].min(start).min(end);
            hi[i] = hi[i].max(start).max(end);
            peak = peak.max(ray.delta[i].unsigned_abs());
        }
    }
    if hits == 0 || hits == segments.len() {
        return Err("B01 needs both hits and misses".into());
    }
    eprintln!(
        "pairs={} hits={hits} misses={} min={lo:?} max={hi:?} max_delta={peak}",
        segments.len(),
        segments.len() - hits
    );
    Ok(())
}

// The wide camera must reproduce every oracle-checked orbit packet at
// both anchors, so preview images use exactly the verified segments.
fn check_camera(scenes: [&Scene; 2], radius: i64, segments: &[Segment]) -> Result<()> {
    let mut segments = segments.iter();
    for azimuth in rays::AZIMUTHS {
        let cameras = scenes.map(|s| rays::perspective(s.window, radius, azimuth, rays::SIZE));
        let [near, far] = cameras;
        let (near, far) = (near?, far?);
        for y in 0..rays::SIZE.y {
            for x in 0..rays::SIZE.x {
                let segment = segments.next().ok_or("missing orbit segment")?;
                let pixel = UVec2::new(x, y);
                let window = scenes[0].window;
                let expected = WideRayQ12::from_exact(window, &segment.exact(window)?, WORK)?;
                if near.sample(pixel, WORK)?.input != expected
                    || far.sample(pixel, WORK)?.input != expected
                {
                    return Err(format!("wide camera differs at {pixel} for r={radius}").into());
                }
            }
        }
    }
    Ok(())
}

/// Preview and timing need only the compact snapshots.
struct Prepared {
    near: Scene,
    far: Scene,
    compact: Exports,
}

struct Exports {
    layout: Layout,
    a: SnapshotExport,
    b: SnapshotExport,
    words: usize,
}

fn prepare() -> Result<Prepared> {
    let [near, far] = windows()?;
    let near = Scene::build(near)?;
    let far = Scene::build(far)?;
    let compact = exports(&near, &far, Layout::Compact)?;
    Ok(Prepared { near, far, compact })
}

fn exports(near: &Scene, far: &Scene, layout: Layout) -> Result<Exports> {
    let a = layout.export(&near.tree, near.window)?;
    let b = layout.export(&far.tree, far.window)?;
    if a.roots() != b.roots()
        || a.branches() != b.branches()
        || a.children() != b.children()
        || a.leaves() != b.leaves()
        || a.registry() != b.registry()
        || a.revision() != b.revision()
    {
        return Err("B09 translation changed the export".into());
    }
    let words = HEADER_WORDS + a.roots().len() + 4 * a.branches().len() + a.children().len();
    if !matches!(PackedSnapshot::new(&a, words), Err(CmGpuError::Window)) {
        return Err("V1 packer did not reject the B01 root grid".into());
    }
    eprintln!(
        "B01/B09 {} roots={} branches={} refs={} leaves={} bytes={} anchors={:?}/{:?}",
        layout.name(),
        a.roots().len(),
        a.branches().len(),
        a.children().len(),
        a.leaves().len(),
        4 * words,
        near.window.anchor_cm(),
        far.window.anchor_cm()
    );
    Ok(Exports {
        layout,
        a,
        b,
        words,
    })
}

/// Check the exact same ordered camera segments before parity or timing.
fn checked_orbits() -> Result<Vec<(i64, Vec<Segment>)>> {
    let mut orbits = Vec::new();
    for radius in [200, 1000, 5000] {
        let segments = rays::orbit(radius)?;
        if segments.len() != rays::COUNT {
            return Err("incomplete B01 orbit".into());
        }
        orbits.push((radius, segments));
    }
    let digest = rays::digest(orbits.iter().flat_map(|(_, segments)| segments));
    if digest != rays::ORBIT_DIGEST {
        return Err(format!("B01 camera packets changed: {digest:#018x}").into());
    }
    eprintln!("B01 camera packets: 24 views, FNV-1a {digest:#018x}");
    Ok(orbits)
}

fn run(target: Option<gpu::Target>) -> Result<()> {
    let Prepared { near, far, compact } = prepare()?;
    let copied = exports(&near, &far, Layout::Copied)?;
    let pair = target
        .map(|target| gpu::Pair::new(&target, &compact, Some(&copied)))
        .transpose()?;
    let mut native = 0;
    let mut verify = |segments: &[Segment]| -> Result<()> {
        for scene in [&near, &far] {
            let ray = segments[0].exact(scene.window)?;
            if !matches!(
                CmRayQ12::from_exact(scene.window, &ray, WORK),
                Err(CmGpuError::Window)
            ) {
                return Err("V1 accepted a wide camera segment".into());
            }
        }
        check(&near, &far, segments)?;
        if let Some(gpu) = &pair {
            native += gpu.check(&near, segments)?.hits.len();
        }
        Ok(())
    };
    for (radius, segments) in checked_orbits()? {
        eprint!("radius_cm={radius} ");
        verify(&segments)?;
        check_camera([&near, &far], radius, &segments)?;
    }
    eprint!("seams ");
    verify(&rays::seams())?;
    if pair.is_some() {
        eprintln!("B01/B09 native parity: {native} exact pairs and {native} one-probe-short pairs");
        eprintln!("B01/B09 copied parity: {native} exact pairs and {native} one-probe-short pairs");
    }
    Ok(())
}

const USAGE: &str = "usage: cm_b01 [--software | --hardware NAME | --measure | --preview OUTPUT_DIR [--hardware NAME] | --time --hardware NAME]";

/// Parsed command line: CPU-only checks, GPU parity, CPU work counts, the
/// full preview or device timing.
#[derive(Debug, PartialEq)]
enum Command {
    Check(Option<Target>),
    Measure,
    Preview(std::path::PathBuf, Target),
    Time(Target),
}

fn parse(args: &[String]) -> Result<Command> {
    let hardware = |name: &str| -> Result<Target> {
        if name.is_empty() || name.starts_with("--") {
            return Err(USAGE.into());
        }
        Ok(Target::Hardware(name.into()))
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    Ok(match args.as_slice() {
        [] => Command::Check(None),
        ["--software"] => Command::Check(Some(Target::Software)),
        ["--hardware", name] => Command::Check(Some(hardware(name)?)),
        ["--measure"] => Command::Measure,
        ["--preview", out] if !out.starts_with("--") => {
            Command::Preview(out.into(), Target::Software)
        }
        ["--preview", out, "--hardware", name] if !out.starts_with("--") => {
            Command::Preview(out.into(), hardware(name)?)
        }
        ["--time", "--hardware", name] => Command::Time(hardware(name)?),
        _ => return Err(USAGE.into()),
    })
}

fn main() -> Result<()> {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| USAGE))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    match parse(&args)? {
        Command::Check(target) => run(target),
        Command::Measure => measure::run(&prepare()?),
        Command::Preview(out, target) => {
            let prepared = prepare()?;
            preview::run(&target, &prepared, &out)
        }
        Command::Time(target) => time::run(&target, &prepare()?),
    }
}

#[test]
fn complete_b01_and_b09() -> Result<()> {
    run(None)
}

#[test]
fn compact_plane_fits_the_preview_budget() -> Result<()> {
    let prepared = prepare()?;
    assert_eq!(prepared.compact.words * 4, 26_604);
    let copied = exports(&prepared.near, &prepared.far, Layout::Copied)?;
    assert_eq!(copied.words * 4, 1_898_844);
    Ok(())
}

#[test]
fn command_line_selects_one_explicit_target() {
    let parse = |args: &[&str]| parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    let named = || Target::Hardware("NVIDIA GeForce RTX 3070 Ti".into());
    assert_eq!(parse(&[]).ok(), Some(Command::Check(None)));
    assert_eq!(parse(&["--measure"]).ok(), Some(Command::Measure));
    assert_eq!(
        parse(&["--software"]).ok(),
        Some(Command::Check(Some(Target::Software)))
    );
    assert_eq!(
        parse(&["--hardware", "NVIDIA GeForce RTX 3070 Ti"]).ok(),
        Some(Command::Check(Some(named())))
    );
    assert_eq!(
        parse(&["--preview", "out"]).ok(),
        Some(Command::Preview("out".into(), Target::Software))
    );
    assert_eq!(
        parse(&[
            "--preview",
            "out",
            "--hardware",
            "NVIDIA GeForce RTX 3070 Ti"
        ])
        .ok(),
        Some(Command::Preview("out".into(), named()))
    );
    assert_eq!(
        parse(&["--time", "--hardware", "NVIDIA GeForce RTX 3070 Ti"]).ok(),
        Some(Command::Time(named()))
    );
    for bad in [
        &["--hardware"][..],
        &["--hardware", ""],
        &["--hardware", "--software"],
        &["--software", "--hardware", "x"],
        &["--preview"],
        &["--preview", "--hardware", "x"],
        &["--preview", "out", "--software"],
        &["--measure", "--software"],
        &["--hardware", "x", "--preview", "out"],
        &["--time"],
        &["--time", "--software"],
        &["--time", "--hardware", ""],
        &["--hardware", "x", "--time"],
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
}
