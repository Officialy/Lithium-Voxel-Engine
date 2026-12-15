//! Full-size B01/B09 correctness fixture. No performance measurements.

#[path = "../support/cm_software.rs"]
mod cm_software;
mod fixture;
mod gpu;
mod rays;

use cm_software::Result;
use lithium_core::centimetres::{REGION_EDGE_CM, RegionKey, WORLD_LIMIT_CM};
use lithium_core::cm_tree::{ExportWindow, Query, TreeSnapshot};
use lithium_render::cm_gpu::{CmGpuError, CmRayQ12, HEADER_WORDS, PackedSnapshot};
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
        Ok(Self {
            window,
            tree: fixture::build(window)?,
        })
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

fn run(software: bool) -> Result<()> {
    let [near, far] = windows()?;
    let near = Scene::build(near)?;
    let far = Scene::build(far)?;
    let a = fixture::export(&near.tree, near.window)?;
    let b = fixture::export(&far.tree, far.window)?;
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
        "B01/B09 roots={} branches={} refs={} leaves={} bytes={} anchors={:?}/{:?}",
        a.roots().len(),
        a.branches().len(),
        a.children().len(),
        a.leaves().len(),
        4 * words,
        near.window.anchor_cm(),
        far.window.anchor_cm()
    );
    let pair = software
        .then(|| gpu::Pair::new(&a, &b, words))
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
            native += gpu.check(&near, segments)?;
        }
        Ok(())
    };
    for radius in [200, 1000, 5000] {
        eprint!("radius_cm={radius} ");
        let segments = rays::orbit(radius)?;
        if segments.len() != rays::COUNT {
            return Err("incomplete B01 orbit".into());
        }
        verify(&segments)?;
    }
    eprint!("seams ");
    verify(&rays::seams())?;
    if software {
        eprintln!("B01/B09 native parity: {native} exact pairs and {native} one-probe-short pairs");
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (None, None) => run(false),
        (Some(flag), None) if flag == "--software" => run(true),
        _ => Err("usage: cm_b01 [--software]".into()),
    }
}

#[test]
fn complete_b01_and_b09() -> Result<()> {
    run(false)
}
