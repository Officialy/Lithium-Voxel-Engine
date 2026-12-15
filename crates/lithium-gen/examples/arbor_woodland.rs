//! Reproducible 128 m stand. Graph-derived previews are sampled centre lines,
//! not voxel data. Each raw binary record holds eight little-endian i16s:
//! tree id, endpoint XYZ twice (world cm), average width in millimetres.
use glam::Vec3;
use lithium_gen::arbor::{Planting, TreeAsset, TreeCatalogue, Woodland, grow_in_stand};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const EDGE: i64 = 6400;
const WOOD: usize = 4096;
const FOLIAGE: usize = 8192;

fn segment(
    out: &mut impl Write,
    id: i16,
    base: [i64; 3],
    a: Vec3,
    b: Vec3,
    width: f32,
) -> Result<()> {
    out.write_all(&id.to_le_bytes())?;
    for p in [a, b] {
        for (origin, d) in base.into_iter().zip(p.to_array()) {
            let v = i16::try_from(origin + (d * 100.).round() as i64)?;
            out.write_all(&v.to_le_bytes())?;
        }
    }
    out.write_all(&i16::try_from((width * 1000.).round() as i64)?.to_le_bytes())?;
    Ok(())
}

fn preview(
    asset: &TreeAsset,
    id: i16,
    base: [i64; 3],
    wood: &mut impl Write,
    leaves: &mut impl Write,
) -> Result<()> {
    let mut pairs = asset
        .branches
        .iter()
        .flat_map(|b| b.points.windows(2))
        .filter(|s| s[0].radius_m + s[1].radius_m >= 0.02)
        .collect::<Vec<_>>();
    if pairs.len() > WOOD {
        // Prefer trunk and scaffold segments. Break equal-width ties by
        // original branch order to keep the file reproducible.
        pairs.sort_by(|a, b| {
            (b[0].radius_m + b[1].radius_m).total_cmp(&(a[0].radius_m + a[1].radius_m))
        });
        pairs.truncate(WOOD);
    }
    for pair in pairs {
        let (a, b) = (pair[0], pair[1]);
        segment(
            wood,
            id,
            base,
            a.position,
            b.position,
            a.radius_m + b.radius_m,
        )?;
    }
    let n = asset.foliage.len().min(FOLIAGE);
    for i in 0..n {
        let f = asset.foliage[(i as u64 * asset.foliage.len() as u64 / n as u64) as usize];
        let d = f.axis * (f.length_m * 0.5);
        segment(leaves, id, base, f.centre - d, f.centre + d, f.width_m)?;
    }
    Ok(())
}

// Independently query the 16 tiles in reverse order. Compare full recipe and
// base records, including at negative and non-cell-aligned boundaries.
fn check_tiles(w: &Woodland, whole: &[Planting]) -> Result<()> {
    let mut tiled = Vec::new();
    let edges = [-EDGE, -3257, -17, 3195, EDGE];
    for z in edges.windows(2).rev() {
        for x in edges.windows(2).rev() {
            tiled.extend(w.sites([x[0], z[0]], [x[1], z[1]])?);
        }
    }
    let records = |sites: &[Planting]| {
        let mut entries: Vec<_> = sites
            .iter()
            .map(|s| (s.base.cm(), s.recipe.clone()))
            .collect();
        entries.sort_by_key(|r| r.0);
        entries
    };
    if records(&tiled) != records(whole) {
        return Err("tiled and full layouts differ".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("new output directory required")?);
    let seed = args
        .next()
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or(20261215);
    if args.next().is_some() {
        return Err("usage: arbor_woodland OUTPUT_DIR [SEED]".into());
    }
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))?;
    let w = Woodland::new(&catalogue, seed)?;
    let sites = w.sites([-EDGE; 2], [EDGE; 2])?;
    check_tiles(&w, &sites)?;
    fs::create_dir(&out)?;
    let create = |name: &str| File::create_new(out.join(name)).map(BufWriter::new);
    let mut ground = create("ground.bin")?;
    let mut path = create("trail.csv")?;
    writeln!(path, "x_cm,z_cm")?;
    // 25 cm cells, sampled at integer offset 12 from each lower edge.
    for z in (-EDGE + 12..EDGE).step_by(25) {
        writeln!(path, "{},{z}", w.trail_x(z))?;
        for x in (-EDGE + 12..EDGE).step_by(25) {
            ground.write_all(&i16::try_from(w.soil(x, z))?.to_le_bytes())?;
        }
    }
    let mut csv = create("sites.csv")?;
    let mut wood = create("branches.bin")?;
    let mut leaves = create("foliage.bin")?;
    writeln!(
        csv,
        "id,name,species,habit,seed,x_cm,y_cm,z_cm,height_m,width_m,depth_m,dbh_m,branches,foliage,neighbours,hash"
    )?;
    let mut hashes = BTreeSet::new();
    let mut crossings = 0;
    let mut capacity = 0;
    let mut branches = 0u64;
    let mut foliage = 0u64;
    for (id, site) in sites.iter().enumerate() {
        let group = w.neighbours(site)?;
        let tree = grow_in_stand(&group, 0, Default::default())?;
        let digest = tree.stable_hash();
        if !hashes.insert(digest) {
            return Err("duplicate graph".into());
        }
        let [x, y, z] = site.base.cm();
        crossings += group
            .iter()
            .skip(1)
            .filter(|s| {
                let [a, _, b] = s.base.cm();
                !(-EDGE..EDGE).contains(&a) || !(-EDGE..EDGE).contains(&b)
            })
            .count();
        let (lo, hi) = tree.bounds();
        let r = &site.recipe;
        writeln!(
            csv,
            "{id},{},{:?},{:?},{},{x},{y},{z},{:.4},{:.4},{:.4},{:.4},{},{},{},{digest:016x}",
            r.name,
            r.species,
            r.habit,
            r.seed,
            hi.y,
            hi.x - lo.x,
            hi.z - lo.z,
            r.dbh_m,
            tree.branches.len(),
            tree.foliage.len(),
            group.len() - 1
        )?;
        capacity = capacity.max(tree.geometry_bytes());
        branches += tree.branches.len() as u64;
        foliage += tree.foliage.len() as u64;
        preview(
            &tree,
            i16::try_from(id)?,
            site.base.cm(),
            &mut wood,
            &mut leaves,
        )?;
    }
    for file in [&mut ground, &mut path, &mut csv, &mut wood, &mut leaves] {
        file.flush()?;
    }
    println!(
        "seed={seed} sites={} distinct={} tiles_checked=16 external_neighbour_pairs={crossings} branches={branches} foliage={foliage} largest_graph_bytes={capacity}",
        sites.len(),
        hashes.len()
    );
    Ok(())
}
