//! Native centimetre crop from the same seed and site set as the route.
use super::{BRANCHES, LEAVES, PAYLOAD, Placed, Result, combine, hash, merge, walk};
use crate::view;
use glam::DVec3;
use lithium_core::{
    centimetres::{RegionKey, WorldVoxel},
    cm_store::RegistryKey,
    cm_tree::{
        ExportLimits, ExportWindow, Query, REGION_GENERATION_WORK, TreeLimits, TreeSnapshot,
        TreeWorld,
    },
};
use lithium_gen::arbor::{TreeCatalogue, Woodland};
use lithium_render::cm_gpu::WideSnapshotGpu;
use std::path::Path;

const START: [i64; 3] = [-3, 0, -5];
const EDGE: i64 = 2560;
const LIMIT: usize = 768 << 20;
fn local(point: [i64; 3]) -> DVec3 {
    DVec3::from_array(std::array::from_fn(|i| (point[i] - START[i] * 512) as f64))
}

fn snapshot(field: &Woodland) -> Result<TreeSnapshot> {
    let min = START.map(|v| v * 512);
    let mut assets = Vec::new();
    let mut bytes = 0;
    for site in field.sites([-6400; 2], [6400; 2])? {
        let tree = field.grow(&site, Default::default())?;
        let (lo, hi) = walk::low_box(&tree, site.base.cm(), EDGE);
        if [0, 2]
            .iter()
            .all(|&i| lo[i] < min[i] + EDGE && hi[i] > min[i])
        {
            bytes += tree.geometry_bytes();
            if bytes > LIMIT {
                return Err("plot graph capacity".into());
            }
            assets.push((site, tree));
        }
    }
    let mut trees = Vec::new();
    for (site, t) in &assets {
        let placed = Placed::new(t, site)?;
        bytes += placed.index.index_bytes();
        if bytes > LIMIT {
            return Err("plot index capacity".into());
        }
        trees.push(placed);
    }
    println!("candidates={} vectors={bytes}", trees.len());
    let mut world = TreeWorld::new(
        RegistryKey([0xa7; 32]),
        TreeLimits {
            leaf_bytes: PAYLOAD,
            leaf_entries: LEAVES,
            branches: BRANCHES,
            regions: 125,
            edits: 0,
        },
    );
    let mut revision = 0;
    let mut work = 4_200_000_000usize;
    let mut overlaps = 0;
    for z in -5..0 {
        for x in -3..2 {
            let mut columns = Vec::with_capacity(512 * 512);
            for k in 0..512 {
                for i in 0..512 {
                    columns.push(walk::column(field, x * 512 + i, z * 512 + k));
                }
            }
            for y in 0..5 {
                let key = RegionKey::new([x, y, z])?;
                let base = key.components().map(|v| v * 512);
                let active: Vec<_> = trees.iter().filter(|p| p.touches(base, 512)).collect();
                if active.is_empty() && y > 0 {
                    revision = world.fill_region(revision, key, 0)?;
                    continue;
                }
                let mut failure = None;
                revision = world.generate_region(revision, key, REGION_GENERATION_WORK, |off| {
                    if failure.is_some() {
                        return [0; 512];
                    }
                    let p = std::array::from_fn(|a| base[a] + i64::from(off[a]));
                    if p[1] < 104 {
                        return [5; 512];
                    }
                    let cells = walk::terrain(&columns, off, p[1]);
                    match combine(cells, p, &active, &mut work, &mut overlaps) {
                        Ok(v) => v,
                        Err(e) => {
                            failure = Some(e);
                            [0; 512]
                        }
                    }
                })?;
                if let Some(e) = failure {
                    return Err(e);
                }
            }
        }
    }
    let snapshot = world.snapshot();
    let mut counts = [0usize; 8];
    for i in 0..65536 {
        let p = std::array::from_fn(|a| min[a] + i64::from(hash(i, a as i64)) % EDGE);
        let (level, kind) = walk::column(field, p[0], p[2]);
        let mut expected = walk::material(p[1], level, kind);
        for t in trees.iter().filter(|t| t.touches(p, 1)) {
            expected = merge(expected, t.index.sample_cm(t.local(p)));
        }
        if snapshot.voxel(WorldVoxel::new(p)?) != Query::Ready(expected) {
            return Err(format!("plot mismatch {p:?}").into());
        }
        counts[expected as usize] += 1;
    }
    println!(
        "union_checks=65536 counts={counts:?} overlaps={overlaps} leaf_bytes={}",
        world.leaf_stats().charged_payload
    );
    Ok(snapshot)
}

pub(crate) fn capture(
    catalogue: &TreeCatalogue,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    out: &str,
    h: u32,
    mode: &str,
) -> Result<()> {
    let steps = match mode {
        "trail" => 1,
        "steps" => 3,
        _ => return Err("woodland-plot expects trail or steps".into()),
    };
    let field = Woodland::new(catalogue, 20261215)?;
    let dir = Path::new(out);
    std::fs::create_dir(dir)?;
    let cpu = snapshot(&field)?;
    let window = ExportWindow::new(RegionKey::new(START)?, [5; 3])?;
    let export = cpu.export_shared(
        window,
        ExportLimits {
            roots: 125,
            branches: BRANCHES,
            leaves: LEAVES,
            leaf_bytes: PAYLOAD,
            child_refs: 5_000_000,
        },
    )?;
    let gpu = WideSnapshotGpu::new(device, &export, 32 << 20)?;
    drop(export);
    println!("upload_bytes={}", gpu.size_bytes());
    for i in 0..steps {
        let z = -180 - i * 400;
        let x = field.trail_x(z);
        let y = field.soil(x, z) + 164;
        let eye = local([x, y, z]);
        let aim = local([field.trail_x(z - 900), y + 155, z - 900]);
        let frame = view::capture(device, queue, &gpu, &cpu, view::Camera::trail(eye, aim, h))?;
        println!(
            "step={i} eye_cm={x},{y},{z} rays={} probes={} hits={:?}",
            frame.rays, frame.probes, frame.hits
        );
        frame.image.save(dir.join(format!("step{i}.png")))?;
    }
    Ok(())
}
