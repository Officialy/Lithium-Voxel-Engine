//! CPU-only walk with a bounded two-root cache and one private staging slot.
//! All entries belong to this immutable set of plantings and edit overlay.
use super::{Placed, Result, compose, plantings};
use lithium_core::{
    centimetres::{RegionKey, WorldVoxel},
    cm_store::RegistryKey,
    cm_tree::{Query, REGION_GENERATION_WORK, TreeLimits, TreeSnapshot, TreeWorld},
};
use lithium_gen::arbor::{TreeCatalogue, grow_in_stand};
use std::collections::VecDeque;

const SLOT: usize = 8 << 20;

struct Entry {
    key: RegionKey,
    snapshot: TreeSnapshot,
    bytes: usize,
}

#[derive(Default)]
struct Cache {
    entries: VecDeque<Entry>,
    peak: usize,
}

impl Cache {
    fn request(
        &mut self,
        key: RegionKey,
        trees: &[Placed<'_>],
        edits: &[(WorldVoxel, u8)],
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Option<bool>> {
        if cancelled() {
            return Ok(None);
        }
        if let Some(i) = self.entries.iter().position(|e| e.key == key) {
            self.entries.make_contiguous()[..=i].rotate_right(1);
            return Ok(Some(true));
        }
        let origin = key.components().map(|c| c * 512);
        let relevant: Vec<_> = trees.iter().filter(|t| t.touches(origin, 512)).collect();
        let mut world = TreeWorld::new(
            RegistryKey([0xa6; 32]),
            TreeLimits {
                leaf_bytes: SLOT,
                leaf_entries: 90_000,
                branches: 5000,
                regions: 1,
                edits: 16,
            },
        );
        let mut work = 350_000_000;
        let mut failure = None;
        let mut stop = false;
        let rev = world.generate_region(0, key, REGION_GENERATION_WORK, |offset| {
            if failure.is_some() || stop {
                return [0; 512];
            }
            stop = cancelled();
            if stop {
                return [0; 512];
            }
            let p = std::array::from_fn(|i| origin[i] + i64::from(offset[i]));
            match compose(p, &relevant, &mut work, &mut 0) {
                Ok(cells) => cells,
                Err(e) => {
                    failure = Some(e);
                    [0; 512]
                }
            }
        })?;
        if let Some(e) = failure {
            return Err(e);
        }
        self.observe(world.leaf_stats().charged_payload);
        if stop || cancelled() {
            return Ok(None);
        }
        let overlay: Vec<_> = edits
            .iter()
            .copied()
            .filter(|(p, _)| p.cm().map(|v| v.div_euclid(512)) == key.components())
            .collect();
        if !overlay.is_empty() {
            world.edit(rev, &overlay)?;
        }
        let bytes = world.leaf_stats().charged_payload;
        self.observe(bytes);
        if cancelled() {
            return Ok(None);
        }
        if self.entries.len() == 2 {
            self.entries.pop_back();
        }
        self.entries.push_front(Entry {
            key,
            snapshot: world.snapshot(),
            bytes,
        });
        Ok(Some(false))
    }
    fn observe(&mut self, stage: usize) {
        self.peak = self
            .peak
            .max(stage + self.entries.iter().map(|e| e.bytes).sum::<usize>());
    }
}

pub(crate) fn run() -> Result<()> {
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../../../lithium-content/pack/arbor-specimens.toml"
    ))?;
    let sites = plantings(&catalogue)?;
    let assets = (0..sites.len())
        .map(|i| grow_in_stand(&sites, i, Default::default()))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let trees = assets
        .iter()
        .zip(&sites)
        .map(|(t, s)| Placed::new(t, s))
        .collect::<Result<Vec<_>>>()?;
    let edits = [
        (WorldVoxel::new([-335, 180, 605])?, 0),
        (WorldVoxel::new([-334, 180, 605])?, 9),
    ];
    let mut cache = Cache::default();
    let mut checks = 0;
    let mut hits = 0;
    // Travel alongside the trail, double back, then cross both eviction boundaries.
    for (i, (z, hit)) in [
        (1, false),
        (0, false),
        (1, true),
        (-1, false),
        (0, false),
        (1, false),
        (1, true),
    ]
    .into_iter()
    .enumerate()
    {
        let key = RegionKey::new([-1, 0, z])?;
        if i == 2 {
            let prior = cache.entries.iter().map(|e| e.key).collect::<Vec<_>>();
            let mut calls = 0;
            let result = cache.request(RegionKey::new([-1, 0, -1])?, &trees, &edits, || {
                calls += 1;
                calls > 8192
            })?;
            if result.is_some() || cache.entries.iter().map(|e| e.key).ne(prior) {
                return Err("cancelled stage changed cache".into());
            }
            println!("cancelled after {calls} polls, both roots retained");
        }
        if cache.request(key, &trees, &edits, || false)? != Some(hit) {
            return Err("unexpected route hit".into());
        }
        hits += usize::from(hit);
        let entry = cache.entries.front().ok_or("missing cached root")?;
        if z == 1 {
            for &(pos, value) in &edits {
                if entry.snapshot.voxel(pos) != Query::Ready(value) {
                    return Err("overlay lost".into());
                }
                checks += 1;
            }
        }
        println!("z={z} hit={hit} leaf_bytes={}", entry.bytes);
    }
    println!(
        "hits={hits} misses={} overlay_checks={checks} peak_observed_leaf_bytes={} reserved_leaf_ceiling={}",
        7 - hits,
        cache.peak,
        3 * SLOT
    );
    Ok(())
}
