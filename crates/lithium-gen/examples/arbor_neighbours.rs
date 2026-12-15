//! Exercise a full recipe catalogue in independent mixed six-tree plots.
//! Keep at most three tree graphs alive and write records in catalogue order.
use lithium_core::centimetres::WorldVoxel;
use lithium_gen::arbor::{Planting, TreeCatalogue, TreeRecipe, grow_in_stand};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{BufWriter, Write},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn plot(recipes: &[TreeRecipe]) -> Result<Vec<(u64, String)>> {
    let spacing = 480 + (recipes[0].seed % 481) as i64;
    let ring = [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)];
    let sites = recipes
        .iter()
        .zip(ring)
        .map(|(r, (x, z))| {
            Ok(Planting {
                base: WorldVoxel::new([
                    x * spacing + z * spacing / 2,
                    0,
                    z * spacing * 866 / 1000,
                ])?,
                recipe: r.clone(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut rows = Vec::new();
    for (i, site) in sites.iter().enumerate() {
        let tree = grow_in_stand(&sites, i, Default::default())?;
        let hash = tree.stable_hash();
        let (lo, hi) = tree.bounds();
        let [x, _, z] = site.base.cm();
        let dead = tree.branches.iter().filter(|b| b.dead).count();
        rows.push((
            hash,
            format!(
                "{},{},{x},{z},{},{dead},{},{:.5},{:.5},{:.5},{hash:016x}",
                site.recipe.name,
                site.recipe.seed,
                tree.branches.len(),
                tree.foliage.len(),
                hi.y,
                hi.x - lo.x,
                hi.z - lo.z
            ),
        ));
    }
    Ok(rows)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let output = args.next().ok_or("output CSV required")?;
    let count = args.next().ok_or("count required")?.parse()?;
    let seed = args.next().ok_or("master seed required")?.parse()?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../lithium-content/pack/arbor-specimens.toml"
    ))?
    .variants(count, seed)?;
    let mut out = BufWriter::new(File::create_new(output)?);
    writeln!(
        out,
        "name,seed,x_cm,z_cm,branches,dead,foliage,height_m,width_m,depth_m,asset_hash"
    )?;
    let mut seen = BTreeSet::new();
    for batch in catalogue.specimens.chunks(18) {
        std::thread::scope(|scope| -> Result<()> {
            let mut tasks = Vec::new();
            for group in batch.chunks(6) {
                tasks.push(std::thread::Builder::new().spawn_scoped(scope, move || plot(group))?);
            }
            for job in tasks {
                for (hash, row) in job.join().map_err(|_| "plot worker stopped")?? {
                    if !seen.insert(hash) {
                        return Err("duplicate asset digest".into());
                    }
                    writeln!(out, "{row}")?;
                }
            }
            Ok(())
        })?;
    }
    out.flush()?;
    println!(
        "{} distinct grouped graphs in {} independent plots",
        seen.len(),
        count.div_ceil(6)
    );
    Ok(())
}
