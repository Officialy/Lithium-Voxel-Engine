//! Check a 1,024 m square on two grids. Optionally grow the forest in
//! bounded parallel batches, keeping only measurements and site recipes.
use lithium_gen::arbor::{Planting, Species, TreeCatalogue, TreeError, Woodland, grow_in_stand};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufWriter, Write},
    thread,
    time::Instant,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn layout(field: &Woodland) -> Result<Vec<Planting>> {
    let mut by_base = BTreeMap::new();
    let mut seeds = BTreeSet::new();
    for z in -4..4 {
        for x in -4..4 {
            let lo = [x * 12800, z * 12800];
            for site in field.sites(lo, lo.map(|c| c + 12800))? {
                if !seeds.insert(site.recipe.seed)
                    || by_base.insert(site.base, site.recipe).is_some()
                {
                    return Err("duplicate seed or position".into());
                }
            }
        }
    }
    let mut sites = Vec::with_capacity(seeds.len());
    for z in (-8..8).rev() {
        for x in (-8..8).rev() {
            let lo = [x * 6400, z * 6400];
            for site in field.sites(lo, lo.map(|c| c + 6400))? {
                if by_base.remove(&site.base).as_ref() != Some(&site.recipe) {
                    return Err("partition mismatch".into());
                }
                sites.push(site);
            }
        }
    }
    if !by_base.is_empty() {
        return Err("missing trees".into());
    }
    Ok(sites)
}

struct Measurement {
    shape: [f32; 3],
    counts: [usize; 3],
    digest: u64,
}

// Preserve CSV order across worker counts. Each worker drops its graph
// before starting the next site. No worker owns the entire forest.
fn grow(field: &Woodland, sites: &[Planting]) -> Result<Vec<Measurement>> {
    let workers = thread::available_parallelism()?.get().min(6);
    thread::scope(|scope| {
        let mut jobs = Vec::new();
        for chunk in sites.chunks(sites.len().div_ceil(workers).max(1)) {
            jobs.push(scope.spawn(move || {
                chunk
                    .iter()
                    .map(|site| {
                        let nearby = field.neighbours(site)?;
                        let tree = grow_in_stand(&nearby, 0, Default::default())?;
                        let (lo, hi) = tree.bounds();
                        Ok(Measurement {
                            shape: [hi.y, hi.x - lo.x, hi.z - lo.z],
                            counts: [tree.branches.len(), tree.foliage.len(), nearby.len() - 1],
                            digest: tree.stable_hash(),
                        })
                    })
                    .collect::<std::result::Result<Vec<_>, TreeError>>()
            }));
        }
        let mut measured = Vec::with_capacity(sites.len());
        for job in jobs {
            measured.extend(job.join().map_err(|_| "growth worker panicked")??);
        }
        let unique: BTreeSet<_> = measured.iter().map(|m| m.digest).collect();
        if unique.len() != sites.len() {
            return Err("missing or duplicate tree graph".into());
        }
        Ok(measured)
    })
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("output CSV required")?;
    let seed = args
        .next()
        .map(|s| s.parse::<u64>())
        .transpose()?
        .unwrap_or(20261215);
    let measure = match (args.next().as_deref(), args.next()) {
        (None, None) => false,
        (Some("--grow"), None) => true,
        _ => return Err("usage: arbor_atlas FILE [SEED [--grow]]".into()),
    };
    let recipes = TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))?;
    let field = Woodland::new(&recipes, seed)?;
    let start = Instant::now();
    let sites = layout(&field)?;
    let placement_ms = start.elapsed().as_millis();
    let oak = sites
        .iter()
        .filter(|s| s.recipe.species == Species::PedunculateOak)
        .count();
    let mut out = BufWriter::new(File::create_new(path)?);
    let extra = if measure {
        ",height_m,width_m,depth_m,branches,foliage,neighbours,hash"
    } else {
        ""
    };
    writeln!(
        out,
        "x_cm,y_cm,z_cm,name,species,habit,seed,target_height_m,target_width_m,dbh_m,trail_x_cm{extra}"
    )?;
    let graphs = if measure {
        grow(&field, &sites)?
    } else {
        Vec::new()
    };
    for (i, site) in sites.iter().enumerate() {
        let r = &site.recipe;
        let [a, b, c] = site.base.cm();
        write!(
            out,
            "{a},{b},{c},{},{:?},{:?},{},{:.4},{:.4},{:.4},{}",
            r.name,
            r.species,
            r.habit,
            r.seed,
            r.height_m,
            r.crown_width_m,
            r.dbh_m,
            field.trail_x(c)
        )?;
        if let Some(m) = graphs.get(i) {
            let [h, w, d] = m.shape;
            let [branches, foliage, neighbours] = m.counts;
            write!(
                out,
                ",{h:.4},{w:.4},{d:.4},{branches},{foliage},{neighbours},{:016x}",
                m.digest
            )?;
        }
        writeln!(out)?;
    }
    out.flush()?;
    println!(
        "seed={seed} tiles=64 reverse_tiles=256 distinct={} oaks={oak} redwoods={} graphs={} placement_ms={placement_ms} elapsed_ms={}",
        sites.len(),
        sites.len() - oak,
        graphs.len(),
        start.elapsed().as_millis()
    );
    Ok(())
}
