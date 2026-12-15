//! Stream ground-level Tree64 regions along the 128 m woodland path.
//! Offline worker/consumer experiment. No game state or GPU access.
use super::{Placed, Result, hash, merge};
use lithium_core::{
    centimetres::{RegionKey, WorldVoxel},
    cm_store::RegistryKey,
    cm_tree::{
        ExportLimits, ExportWindow, Query, REGION_GENERATION_WORK, SnapshotExport, TreeLimits,
        TreeSnapshot, TreeWorld,
    },
};
use lithium_gen::arbor::{Planting, TreeAsset, TreeCatalogue, Woodland};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Instant,
};

const EDGE: i64 = 512;
const SLOT: usize = 12 << 20;
const LIVE: usize = 4;
const STAGE: usize = 2;
const MAX_VECTORS: usize = 384 << 20;

struct Sector {
    key: RegionKey,
    sites: Vec<Planting>,
}
impl Sector {
    fn origin(&self) -> [i64; 3] {
        self.key.components().map(|v| v * EDGE)
    }
}

// This directory covers only trunks rooted in the authored patch. Competition
// still includes external trees. Budget a single growth prepass and discard
// each graph before processing the next. Narrow XZ bounds to lower shoots.
fn directory(field: &Woodland) -> Result<Vec<Sector>> {
    let mut sectors = Vec::new();
    for z in -13..13 {
        let x = field.trail_x(z * EDGE + EDGE / 2);
        sectors.push(Sector {
            key: RegionKey::new([x.div_euclid(EDGE), 0, z])?,
            sites: Vec::new(),
        });
    }
    let sites = field.sites([-6400; 2], [6400; 2])?;
    for site in &sites {
        let tree = field.grow(site, Default::default())?;
        let (lo, hi) = low_box(&tree, site.base.cm(), EDGE);
        for sector in &mut sectors {
            let p = sector.origin();
            if [0, 2].iter().all(|&a| p[a] < hi[a] && p[a] + EDGE > lo[a]) {
                sector.sites.push(site.clone());
            }
        }
    }
    println!(
        "directory trees={} sectors={} candidates={}",
        sites.len(),
        sectors.len(),
        sectors.iter().map(|s| s.sites.len()).sum::<usize>()
    );
    Ok(sectors)
}

pub(super) fn low_box(t: &TreeAsset, base: [i64; 3], ceiling: i64) -> ([i64; 3], [i64; 3]) {
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    // The same maximum taper radius is used at both ends. Include both
    // endpoints of any segment straddling the top of the region.
    let mut extend = |a: [f32; 3], b: [f32; 3], r: f32| {
        let d = (100. * r).ceil() as i64 + 3;
        if base[1] + (a[1].min(b[1]) * 100.).floor() as i64 - d > ceiling {
            return;
        }
        for i in 0..3 {
            lo[i] = lo[i].min(base[i] + (a[i].min(b[i]) * 100.).floor() as i64 - d);
            hi[i] = hi[i].max(base[i] + (a[i].max(b[i]) * 100.).ceil() as i64 + d);
        }
    };
    for b in &t.branches {
        for p in b.points.windows(2) {
            extend(
                p[0].position.to_array(),
                p[1].position.to_array(),
                p[0].radius_m.max(p[1].radius_m),
            );
        }
    }
    for l in &t.foliage {
        extend(l.centre.to_array(), l.centre.to_array(), l.length_m);
    }
    (lo, hi)
}

struct Page {
    key: RegionKey,
    snapshot: TreeSnapshot,
    bytes: usize,
    vectors: usize,
    checked: usize,
}
impl Page {
    fn export(&self) -> Result<SnapshotExport> {
        Ok(self.snapshot.export_shared(
            ExportWindow::new(self.key, [1; 3])?,
            ExportLimits {
                roots: 1,
                branches: 5000,
                leaves: 160000,
                leaf_bytes: SLOT,
                child_refs: 400000,
            },
        )?)
    }
}

pub(super) fn material(y: i64, level: i64, top: u8) -> u8 {
    if y >= level {
        0
    } else if y < level - 4 {
        5
    } else {
        top
    }
}
pub(super) fn column(field: &Woodland, x: i64, z: i64) -> (i64, u8) {
    let h = hash(x.div_euclid(4), z.div_euclid(4));
    let path = (x - field.trail_x(z)).abs() < 78 + (h % 9) as i64;
    let tuft = !path && h % 17 < 3;
    (
        field.soil(x, z) + if tuft { 2 + (h % 4) as i64 } else { 0 },
        if path {
            5
        } else if tuft {
            7
        } else {
            6
        },
    )
}

pub(super) fn terrain(columns: &[(i64, u8)], off: [u32; 3], height: i64) -> [u8; 512] {
    let mut cells = [0; 512];
    if height < 432 {
        for z in 0..8 {
            for x in 0..8 {
                let (level, kind) = columns[(off[2] as usize + z) * 512 + off[0] as usize + x];
                for y in 0..8 {
                    cells[x + 8 * y + 64 * z] = material(height + y as i64, level, kind);
                }
            }
        }
    }

    cells
}

fn build(field: &Woodland, s: &Sector, mut stop: impl FnMut() -> bool) -> Result<Option<Page>> {
    let origin = s.origin();
    let mut assets = Vec::new();
    let mut vectors = 0;
    for site in &s.sites {
        if stop() {
            return Ok(None);
        }
        let t = field.grow(site, Default::default())?;
        vectors += t.geometry_bytes();
        if vectors > MAX_VECTORS {
            return Err("route graph capacity".into());
        }
        assets.push(t);
    }
    let mut trees = Vec::new();
    for (t, site) in assets.iter().zip(&s.sites) {
        if stop() {
            return Ok(None);
        }
        let placed = Placed::new(t, site)?;
        vectors += placed.index.index_bytes();
        if vectors > MAX_VECTORS {
            return Err("route index capacity".into());
        }
        trees.push(placed);
    }
    let mut world = TreeWorld::new(
        RegistryKey([0xa7; 32]),
        TreeLimits {
            leaf_bytes: SLOT,
            leaf_entries: 160000,
            branches: 5000,
            regions: 1,
            edits: 2,
        },
    );
    let mut error = None;
    let mut aborted = false;
    let mut work = 500_000_000;
    let mut columns = Vec::with_capacity(512 * 512);
    for z in 0..512 {
        if stop() {
            return Ok(None);
        }
        for x in 0..512 {
            columns.push(column(field, origin[0] + x, origin[2] + z));
        }
    }
    let revision = world.generate_region(0, s.key, REGION_GENERATION_WORK, |off| {
        let mut cells = [0; 512];
        if aborted || error.is_some() {
            return cells;
        }
        aborted = stop();
        if aborted {
            return cells;
        }
        let p = std::array::from_fn(|a| origin[a] + i64::from(off[a]));
        if p[1] < 104 {
            return [5; 512];
        }
        cells = terrain(&columns, off, p[1]);
        for t in trees.iter().filter(|t| t.touches(p, 8)) {
            match t.index.sample_block_cm(t.local(p), &mut work) {
                Ok(add) if add != [0; 512] => {
                    for (a, b) in cells.iter_mut().zip(add) {
                        *a = merge(*a, b);
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        cells
    })?;
    if let Some(e) = error {
        return Err(e.into());
    }
    if aborted || stop() {
        return Ok(None);
    }
    let mut edits = Vec::new();
    if origin[2] == 0 {
        let x = field.trail_x(256);
        let y = field.soil(x, 256);
        edits.push((WorldVoxel::new([x, y - 1, 256])?, 0));
        edits.push((WorldVoxel::new([x, y + 1, 256])?, 9));
        world.edit(revision, &edits)?;
    }
    let snapshot = world.snapshot();
    for &(pos, value) in &edits {
        if snapshot.voxel(pos) != Query::Ready(value) {
            return Err("missing route edit".into());
        }
    }
    // Compare at soil, at signed block boundaries and at every trunk in the page.
    let mut probes = Vec::new();
    for i in 0..512 {
        let x = origin[0] + i;
        let z = origin[2] + i64::from(hash(x, i) % 512);
        let y = field.soil(x, z);
        for level in [y - 1, y, y + 5, ((i * 8) % 512)] {
            probes.push([x, level, z]);
        }
    }
    for site in &s.sites {
        let [x, y, z] = site.base.cm();
        if (x - origin[0]).div_euclid(512) == 0 && (z - origin[2]).div_euclid(512) == 0 {
            probes.push([x, y + 40, z]);
        }
    }
    for &p in &probes {
        let (level, kind) = column(field, p[0], p[2]);
        let mut expected = material(p[1], level, kind);
        for t in &trees {
            expected = merge(expected, t.index.sample_cm(t.local(p)));
        }
        let pos = WorldVoxel::new(p)?;
        if let Some(e) = edits.iter().find(|e| e.0 == pos) {
            expected = e.1;
        }
        if snapshot.voxel(pos) != Query::Ready(expected) {
            return Err(format!("walk mismatch {p:?}").into());
        }
    }
    Ok(Some(Page {
        key: s.key,
        snapshot,
        bytes: world.leaf_stats().charged_payload,
        vectors,
        checked: probes.len() + edits.len(),
    }))
}

// One bounded batch per decision. A worker checks its generation token at
// graph, index, column and leaf boundaries. A private partial root is never
// installed. Publication follows priority order even if workers finish backwards.
#[derive(Default)]
struct Cache {
    entries: VecDeque<Page>,
    epoch: AtomicU64,
    peak: usize,
    max_vectors: usize,
    checks: usize,
    misses: usize,
    hits: usize,
}

impl Cache {
    fn load(&mut self, field: &Woodland, request: &[&Sector], reverse: bool) -> Result<bool> {
        if request.is_empty()
            || request.len() > STAGE
            || request
                .iter()
                .enumerate()
                .any(|(i, s)| request[..i].iter().any(|p| p.key == s.key))
        {
            return Err("invalid window".into());
        }
        let token = &self.epoch;
        let start = token.load(Ordering::Acquire);
        let staged = thread::scope(|scope| -> Result<Vec<Page>> {
            let mut workers = Vec::new();
            for &sector in request {
                if self.entries.iter().any(|p| p.key == sector.key) {
                    continue;
                }
                workers.push(thread::Builder::new().spawn_scoped(scope, move || {
                    let mut polls = 0;
                    build(field, sector, || {
                        polls += 1;
                        // Deterministic cancellation injection, after sampler and terrain
                        // preparation. One worker invalidates the entire in-flight request.
                        if reverse && polls == 8192 {
                            token.fetch_add(1, Ordering::AcqRel);
                        }
                        token.load(Ordering::Acquire) != start
                    })
                    .map_err(|e| e.to_string())
                })?);
            }
            let mut batch = Vec::new();
            for worker in workers {
                if let Some(p) = worker.join().map_err(|_| "worker failed")?? {
                    batch.push(p);
                }
            }
            Ok(batch)
        })?;
        let reserved = self
            .entries
            .iter()
            .chain(&staged)
            .map(|p| p.bytes)
            .sum::<usize>();
        if reserved > (LIVE + STAGE) * SLOT {
            return Err("route storage cap".into());
        }
        self.peak = self.peak.max(reserved);
        if token.load(Ordering::Acquire) != start {
            return Ok(false);
        }
        for s in request {
            if !self.entries.iter().chain(&staged).any(|p| p.key == s.key) {
                return Err("incomplete working set".into());
            }
        }
        self.max_vectors = self.max_vectors.max(staged.iter().map(|p| p.vectors).sum());
        self.checks += staged.iter().map(|p| p.checked).sum::<usize>();
        self.misses += staged.len();
        self.hits += request.len() - staged.len();
        self.entries.extend(staged);
        for s in request.iter().rev() {
            let i = self
                .entries
                .iter()
                .position(|p| p.key == s.key)
                .ok_or("missing page")?;
            self.entries.make_contiguous()[..=i].rotate_right(1);
        }
        self.entries.truncate(LIVE);
        Ok(true)
    }
}

pub(crate) fn run() -> Result<()> {
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../../../lithium-content/pack/arbor-specimens.toml"
    ))?;
    let field = Woodland::new(&catalogue, 20261215)?;
    let begin = Instant::now();
    let route = directory(&field)?;
    let mut cache = Cache::default();
    let mut saved = None;
    let mut replayed = false;
    let mut changed = false;
    // Walk south, reverse after passing the edited sector, then resume to
    // the far end. At the turn invalidate an in-flight forward lookahead.
    let steps = (0..19).chain((13..18).rev()).chain(14..26);
    for (tick, i) in steps.enumerate() {
        if tick == 19 {
            let before = cache.entries.iter().map(|p| p.key).collect::<Vec<_>>();
            // A prefetched return can be a hit. Check eviction at the turn.
            if before.contains(&route[13].key) {
                return Err("edited sector was never evicted".into());
            }
            if cache.load(&field, &[&route[20], &route[21]], true)?
                || cache.entries.iter().map(|p| p.key).ne(before)
            {
                return Err("stale turn published".into());
            }
            changed = true;
        }
        let current = &route[i];
        let next = if (19..23).contains(&tick) {
            i - 1
        } else {
            i + 1
        };
        let mut request = vec![current];
        if let Some(s) = route.get(next) {
            request.push(s);
        }
        let now = Instant::now();
        let hit = cache.entries.iter().any(|p| p.key == current.key);
        if !cache.load(&field, &request, false)? {
            return Err("unexpected cancellation".into());
        }
        let page = cache.entries.front().ok_or("empty window")?;
        if page.key != current.key {
            return Err("route priority".into());
        }
        if i == 13 {
            let export = page.export()?;
            if let Some(first) = &saved {
                if first != &export {
                    return Err("edited region replay".into());
                }
                replayed = true;
            } else {
                saved = Some(export);
            }
        }
        let [x, _, z] = current.key.components();
        println!(
            "tick={tick} x={x} z={z} hit={hit} candidates={} bytes={} elapsed_us={}",
            current.sites.len(),
            page.bytes,
            now.elapsed().as_micros()
        );
    }
    if !replayed || !changed {
        return Err("incomplete route".into());
    }
    println!(
        "checks={} hits={} misses={} peak_published_and_staged_leaf_bytes={} max_batch_vectors={} replay_equal={replayed} cancelled={changed} elapsed_ms={}",
        cache.checks,
        cache.hits,
        cache.misses,
        cache.peak,
        cache.max_vectors,
        begin.elapsed().as_millis()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_batch_never_publishes() {
        let c = TreeCatalogue::from_toml(include_str!(
            "../../../../lithium-content/pack/arbor-specimens.toml"
        ))
        .unwrap();
        let field = Woodland::new(&c, 20261215).unwrap();
        let s = Sector {
            key: RegionKey::new([1, 0, 1]).unwrap(),
            sites: vec![],
        };
        let mut cache = Cache::default();
        assert!(cache.load(&field, &[&s, &s], false).is_err());
        assert!(!cache.load(&field, &[&s], true).unwrap());
        assert!(cache.entries.is_empty());
    }
}
