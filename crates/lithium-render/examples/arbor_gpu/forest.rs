//! A bounded shared centimetre world. The fixture has a flat world coordinate
//! frame, an undulating soil surface and a path along the negative Z axis.
use super::{Result, WorldVoxel};
use lithium_core::{
    centimetres::RegionKey,
    cm_leaf::DenseLeaf,
    cm_store::RegistryKey,
    cm_tree::{
        ExportLimits, ExportWindow, Query, REGION_GENERATION_WORK, SnapshotExport, TreeLimits,
        TreeSnapshot, TreeWorld,
    },
};
use lithium_gen::arbor::{
    GenerationLimits, Planting, TreeAsset, TreeCatalogue, VoxelSampler, generate, grow_in_stand,
};
use std::time::Instant;

mod canopy;
pub(super) mod plot;
pub(super) mod route;
pub(super) mod walk;

const XZ: i64 = 1536;
const ROOTS: usize = 180;
const PAYLOAD: usize = 120 << 20;
const LEAVES: usize = 1_600_000;
const BRANCHES: usize = 240_000;
const EYE: [i64; 3] = [0, 0, 1130];

// (template index, deterministic seed, X cm, Z cm, target height cm).
const SITES: [(usize, u64, i64, i64, i64); 14] = [
    (0, 101, -335, 605, 910),
    (3, 201, 408, 686, 1620),
    (0, 113, 265, 198, 830),
    (3, 216, -492, 112, 1750),
    (0, 121, -937, 323, 720),
    (0, 128, 911, 384, 865),
    (0, 136, -184, -238, 1060),
    (3, 225, 536, -356, 1840),
    (0, 147, -874, -425, 755),
    (0, 152, 981, -157, 740),
    (3, 237, -622, -892, 1920),
    (0, 163, 353, -917, 890),
    (3, 262, 865, -938, 1550),
    (0, 179, -115, -1045, 685),
];

fn hash(x: i64, z: i64) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9e3779b1) ^ (z as u32).wrapping_mul(0x85ebca77);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h ^ (h >> 15)
}
fn path(z: i64) -> i64 {
    let t = (z + 1900).rem_euclid(1600) - 800;
    (t.abs() - 400) / 4
}
fn soil(x: i64, z: i64) -> i64 {
    let a = ((x + 2 * z).rem_euclid(1800) - 900).abs();
    let b = ((3 * x - z).rem_euclid(2800) - 1400).abs();
    96 + 2 * (a / 58 + b / 88 + ((x - path(z)).abs().min(205)) / 26)
}
fn surface(x: i64, z: i64) -> (i64, u8) {
    let h = hash(x.div_euclid(4), z.div_euclid(4));
    let clump = hash(x.div_euclid(19), z.div_euclid(19));
    let trail = (x - path(z)).abs() < 65 + (clump % 26) as i64;
    let grass = !trail && h % 17 < 4 && clump % 10 < 4;
    (
        soil(x, z) + if grass { 2 + (h % 5) as i64 } else { 0 },
        if trail {
            5
        } else if grass {
            7
        } else {
            6
        },
    )
}
pub(super) fn eye() -> [i64; 3] {
    [EYE[0], soil(EYE[0], EYE[2]) + 164, EYE[2]]
}
fn plantings(catalogue: &TreeCatalogue) -> Result<Vec<Planting>> {
    SITES
        .iter()
        .map(|&(i, seed, x, z, h)| {
            let mut recipe = catalogue
                .specimens
                .get(i)
                .ok_or("missing template")?
                .clone();
            let scale = h as f32 * 0.01 / recipe.height_m;
            recipe.seed = seed;
            recipe.height_m *= scale;
            recipe.dbh_m *= scale;
            recipe.crown_width_m *= scale;
            recipe.crown_base_m *= scale;
            Ok(Planting {
                base: WorldVoxel::new([x, soil(x, z), z])?,
                recipe,
            })
        })
        .collect()
}

struct Placed<'a> {
    index: VoxelSampler<'a>,
    base: [i64; 3],
    lo: [i64; 3],
    hi: [i64; 3],
}
impl<'a> Placed<'a> {
    fn new(tree: &'a TreeAsset, site: &Planting) -> Result<Self> {
        let index = VoxelSampler::new(tree)?.with_bark_relief();
        let base = site.base.cm();
        let (a, b) = index.bounds();
        let lo = std::array::from_fn(|i| base[i] + (f64::from(a[i]) * 100.).floor() as i64 - 1);
        let hi = std::array::from_fn(|i| base[i] + (f64::from(b[i]) * 100.).ceil() as i64 + 1);
        Ok(Self {
            index,
            base,
            lo,
            hi,
        })
    }
    fn touches(&self, p: [i64; 3], s: i64) -> bool {
        (0..3).all(|i| p[i] + s > self.lo[i] && p[i] < self.hi[i])
    }
    fn local(&self, p: [i64; 3]) -> [i64; 3] {
        std::array::from_fn(|i| p[i] - self.base[i])
    }
}

// Preserve soil, then prefer inner wood, bark, leaf and spray in that order.
fn merge(a: u8, b: u8) -> u8 {
    if a >= 5 || b == 0 {
        a
    } else if a == 0 {
        b
    } else {
        a.min(b)
    }
}

fn ground(p: [i64; 3]) -> DenseLeaf {
    if p[1] >= 192 {
        return [0; 512];
    }
    if p[1] + 8 <= 80 {
        return [5; 512];
    }
    let mut cells = [0; 512];
    for z in 0..8 {
        for x in 0..8 {
            let (level, kind) = surface(p[0] + x as i64, p[2] + z as i64);
            for y in 0..(level - p[1]).clamp(0, 8) as usize {
                cells[x + 8 * y + 64 * z] = if p[1] + (y as i64) < level - 4 {
                    5
                } else {
                    kind
                };
            }
        }
    }
    cells
}

fn compose(
    p: [i64; 3],
    trees: &[&Placed<'_>],
    work: &mut usize,
    overlaps: &mut u64,
) -> Result<DenseLeaf> {
    combine(ground(p), p, trees, work, overlaps)
}

fn combine(
    mut cells: DenseLeaf,
    p: [i64; 3],
    trees: &[&Placed<'_>],
    work: &mut usize,
    overlaps: &mut u64,
) -> Result<DenseLeaf> {
    for tree in trees {
        if !tree.touches(p, 8) {
            continue;
        }
        let add = tree.index.sample_block_cm(tree.local(p), work)?;
        if add == [0; 512] {
            continue;
        }
        if cells == [0; 512] {
            cells = add;
            continue;
        }
        for (a, b) in cells.iter_mut().zip(add) {
            if (1..=4).contains(a) && b != 0 {
                *overlaps += 1;
            }
            *a = merge(*a, b);
        }
    }
    Ok(cells)
}

// Coarse cubes still occupy the native centimetre lattice. The non-air
// plurality wins when at least one eighth of the cube is occupied.
fn reduce(cells: &mut DenseLeaf, step: usize) {
    if step == 1 || cells.iter().all(|v| *v == cells[0]) {
        return;
    }
    for z in (0..8).step_by(step) {
        for y in (0..8).step_by(step) {
            for x in (0..8).step_by(step) {
                let mut n = [0usize; 8];
                for k in z..z + step {
                    for j in y..y + step {
                        let first = x + 8 * j + 64 * k;
                        for &v in &cells[first..first + step] {
                            n[v as usize] += 1
                        }
                    }
                }
                let mut best = 1;
                for m in 2..8 {
                    if n[m] > n[best] {
                        best = m
                    }
                }
                let class = if n[0] * 8 > step * step * step * 7 {
                    0
                } else {
                    best as u8
                };
                for k in z..z + step {
                    for j in y..y + step {
                        let first = x + 8 * j + 64 * k;
                        cells[first..first + step].fill(class);
                    }
                }
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Detail {
    Full,
    Near,
    Compact,
    Canopy,
}
fn band(p: [i64; 3], lod: Detail) -> usize {
    if lod == Detail::Full {
        return 0;
    }
    let eye = eye();
    let d2: i64 = (0..3)
        .map(|i| {
            let d = p[i] + 4 - eye[i];
            d * d
        })
        .sum();
    let edges: &[i64] = match lod {
        Detail::Full => &[],
        Detail::Near => &[1200, 2000],
        Detail::Compact | Detail::Canopy => &[600, 1200, 1800],
    };
    edges.iter().filter(|&&edge| d2 >= edge * edge).count()
}

pub(super) fn build(
    catalogue: &TreeCatalogue,
    lod: Detail,
    compact: bool,
) -> Result<(TreeSnapshot, SnapshotExport)> {
    let start = Instant::now();
    let sites = plantings(catalogue)?;
    let mut assets = vec![];
    for (i, site) in sites.iter().enumerate() {
        let asset = grow_in_stand(&sites, i, GenerationLimits::default())?;
        let alone = generate(&site.recipe, GenerationLimits::default())?;
        println!(
            "tree seed={} x={} z={} base={} height={} isolated={} grouped={} hash={:016x}",
            site.recipe.seed,
            site.base.cm()[0],
            site.base.cm()[2],
            site.base.cm()[1],
            site.recipe.height_m,
            alone.foliage.len(),
            asset.foliage.len(),
            asset.stable_hash()
        );
        assets.push(asset);
    }
    let trees = assets
        .iter()
        .zip(&sites)
        .map(|(t, s)| Placed::new(t, s))
        .collect::<Result<Vec<_>>>()?;
    let graph: usize = assets.iter().map(TreeAsset::geometry_bytes).sum();
    let index: usize = trees.iter().map(|t| t.index.index_bytes()).sum();
    if graph + index > 256 << 20 {
        return Err("stand graph/index ceiling".into());
    }
    for t in &trees {
        if (0..3).any(|i| t.lo[i] < [-XZ, 0, -XZ][i] || t.hi[i] > [XZ, 2560, XZ][i]) {
            return Err(format!("tree crosses window {:?} {:?}", t.lo, t.hi).into());
        }
    }
    let window = ExportWindow::new(RegionKey::new([-3, 0, -3])?, [6, 5, 6])?;
    let mut world = TreeWorld::new(
        RegistryKey([0xa6; 32]),
        TreeLimits {
            leaf_bytes: PAYLOAD,
            leaf_entries: LEAVES,
            branches: BRANCHES,
            regions: ROOTS,
            edits: 0,
        },
    );
    let mut revision = 0;
    let mut work = 4_200_000_000usize;
    let mut overlaps = 0;
    let mut bands = [0u64; 4];
    for z in -3..3 {
        for y in 0..5 {
            for x in -3..3 {
                let key = RegionKey::new([x, y, z])?;
                let origin = key.components().map(|c| c * 512);
                let relevant: Vec<_> = trees.iter().filter(|t| t.touches(origin, 512)).collect();
                if relevant.is_empty() && y != 0 {
                    revision = world.fill_region(revision, key, 0)?;
                    continue;
                }
                let mut failure = None;
                revision =
                    world.generate_region(revision, key, REGION_GENERATION_WORK, |offset| {
                        if failure.is_some() {
                            return [0; 512];
                        }
                        let p = std::array::from_fn(|i| origin[i] + i64::from(offset[i]));
                        match compose(p, &relevant, &mut work, &mut overlaps) {
                            Ok(mut cells) => {
                                if cells != [0; 512] {
                                    let tier = band(p, lod);
                                    bands[tier] += 1;
                                    if lod == Detail::Canopy {
                                        canopy::reduce(&mut cells, 1 << tier, p);
                                    } else {
                                        reduce(&mut cells, 1 << tier);
                                    }
                                }
                                cells
                            }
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
    let limits = ExportLimits {
        roots: ROOTS,
        branches: BRANCHES,
        leaves: LEAVES,
        leaf_bytes: PAYLOAD,
        child_refs: 5_000_000,
    };
    let export = if compact {
        snapshot.export_compact(window, limits)?
    } else {
        snapshot.export_shared(window, limits)?
    };
    println!(
        "compact={compact} exported_branches={} exported_refs={}",
        export.branches().len(),
        export.children().len()
    );
    println!(
        "stand graph_bytes={graph} index_bytes={index} leaves={} leaf_bytes={} branches={} overlaps={overlaps} bands={bands:?} elapsed_ms={}",
        export.leaves().len(),
        world.leaf_stats().charged_payload,
        world.live_branches(),
        start.elapsed().as_millis()
    );
    verify(&snapshot, &trees, lod)?;
    Ok((snapshot, export))
}

fn verify(snapshot: &TreeSnapshot, trees: &[Placed<'_>], lod: Detail) -> Result<()> {
    let mut tested = 0;
    let mut counts = [0u32; 8];
    for tree in trees {
        for i in 0..if lod == Detail::Full { 8192 } else { 512 } {
            let p = std::array::from_fn(|a| {
                tree.lo[a] + i64::from(hash(i, a as i64)) % (tree.hi[a] - tree.lo[a])
            });
            let step = 1i64 << band(p.map(|v| v.div_euclid(8) * 8), lod);
            let base = p.map(|v| v.div_euclid(step) * step);
            let mut hist = [0; 8];
            for i in 0..step * step * step {
                let p = [
                    base[0] + i % step,
                    base[1] + i / step % step,
                    base[2] + i / step / step,
                ];
                let (height, top) = surface(p[0], p[2]);
                let mut expected = if p[1] >= height {
                    0
                } else if p[1] < height - 4 {
                    5
                } else {
                    top
                };
                for t in trees.iter().filter(|t| t.touches(p, 1)) {
                    expected = merge(expected, t.index.sample_cm(t.local(p)));
                }

                hist[expected as usize] += 1;
            }
            let expected = if lod == Detail::Canopy {
                canopy::classify(hist.map(|n| n as usize), step as usize, base)
            } else if hist[1..].iter().sum::<i64>() * 8 < step * step * step {
                0
            } else {
                (1u8..8)
                    .rev()
                    .max_by_key(|&v| hist[v as usize])
                    .ok_or("empty histogram")?
            };
            if snapshot.voxel(WorldVoxel::new(p)?) != Query::Ready(expected) {
                return Err(format!("union mismatch {p:?}").into());
            }
            counts[expected as usize] += 1;
            tested += 1;
        }
    }
    println!("union_checks={tested} classes={counts:?}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bands_use_the_block_centre_and_include_the_boundary() {
        let at = |d| {
            let mut p = eye().map(|c| c - 4);
            p[0] += d;
            p
        };
        assert_eq!(band(at(599), Detail::Compact), 0);
        assert_eq!(band(at(600), Detail::Compact), 1);
        assert_eq!(band(at(-1200), Detail::Compact), 2);
        assert_eq!(band(at(1800), Detail::Compact), 3);
        assert_eq!(band(at(1199), Detail::Near), 0);
        assert_eq!(band(at(1200), Detail::Near), 1);
        assert_eq!(band(at(2000), Detail::Near), 2);
        assert_eq!(band(at(2000), Detail::Full), 0);
    }
    #[test]
    fn preserve_soil_and_resolve_wood_before_foliage() {
        for ground in 5..8 {
            assert_eq!(merge(ground, 1), ground);
        }
        for a in 0..5 {
            for b in 0..5 {
                assert_eq!(merge(a, b), merge(b, a));
            }
        }
        assert_eq!(merge(4, 2), 2);
    }
    #[test]
    fn coarse_threshold_includes_equality_and_prefers_wood_on_ties() {
        let mut cells = [0; 512];
        cells[..32].fill(2);
        cells[32..63].fill(3);
        let mut sparse = cells;
        reduce(&mut sparse, 8);
        assert_eq!(sparse, [0; 512]);
        cells[63] = 3;
        reduce(&mut cells, 8);
        assert_eq!(cells, [2; 512]);
    }
}
