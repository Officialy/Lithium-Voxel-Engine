//! Generate a catalogue sequentially, retaining bounded statistics rather than geometry.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use lithium_gen::arbor::{GenerationLimits, TreeCatalogue, generate};

use super::{Result, output};

pub(super) fn catalogue(catalogue: &TreeCatalogue, out: &Path) -> Result<()> {
    let mut report = BufWriter::new(File::create_new(out.join("validation.csv"))?);
    writeln!(
        report,
        "name,species,seed,branches,points,buds,foliage,height_m,width_m,depth_m,dbh_m,geometry_capacity_bytes,generation_ms,skeleton_hash,asset_hash"
    )?;
    let total = Instant::now();
    let mut hashes = BTreeSet::new();
    let mut times = Vec::with_capacity(catalogue.specimens.len());
    let mut peak_graph_capacity = 0;
    for (index, recipe) in catalogue.specimens.iter().enumerate() {
        let started = Instant::now();
        let asset = generate(recipe, GenerationLimits::default())
            .map_err(|error| format!("{}: {error}", recipe.name))?;
        let generation_ms = started.elapsed().as_secs_f64() * 1000.0;
        times.push(generation_ms);
        let hash = asset.stable_hash();
        if !hashes.insert(hash) {
            return Err(format!("duplicate geometry digest for {}", recipe.name).into());
        }
        let (lo, hi) = asset.bounds();
        let points: usize = asset
            .branches
            .iter()
            .map(|branch| branch.points.len())
            .sum();
        let bytes = asset.geometry_bytes();
        peak_graph_capacity = peak_graph_capacity.max(bytes);
        let dbh = output::dbh(&asset).ok_or("root trunk does not cross DBH plane")?;
        writeln!(
            report,
            "{},{:?},{},{},{},{},{},{:.6},{:.6},{:.6},{:.6},{},{:.4},{:016x},{:016x}",
            output::csv(&recipe.name),
            recipe.species,
            recipe.seed,
            asset.branches.len(),
            points,
            asset.buds.len(),
            asset.foliage.len(),
            hi.y,
            hi.x - lo.x,
            hi.z - lo.z,
            dbh,
            bytes,
            generation_ms,
            asset.skeleton_hash(),
            hash
        )?;
        if (index + 1) % 1000 == 0 || index + 1 == catalogue.specimens.len() {
            report.flush()?;
            println!(
                "generated and validated {} / {} graphs in {:.1}s",
                index + 1,
                catalogue.specimens.len(),
                total.elapsed().as_secs_f64()
            );
        }
    }
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    times.sort_by(f64::total_cmp);
    let p99 = times[(times.len() * 99).div_ceil(100).saturating_sub(1)];
    println!(
        "generation mean {mean:.3} ms, p99 {p99:.3} ms; peak single-graph vector capacity {peak_graph_capacity} bytes; {} distinct geometry digests",
        hashes.len()
    );
    println!("retained recipes and validation.csv only; no full-tree voxels were baked");
    Ok(())
}
