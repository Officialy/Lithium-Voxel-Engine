//! Export standalone tree graphs and explicitly bounded 1 cm detail crops.

mod output;
mod study;
mod validation;

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::PathBuf;
use std::time::Instant;

use glam::Vec3;
use lithium_gen::arbor::{GenerationLimits, TreeCatalogue, VoxelSampler, generate};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Options {
    catalogue: PathBuf,
    out: PathBuf,
    count: Option<usize>,
    seed: u64,
    manifest_only: bool,
    validate_only: bool,
    crop_edge: u32,
    relief: bool,
    study: bool,
}

fn options() -> Result<Options> {
    let mut parsed = Options {
        catalogue: "crates/lithium-content/pack/arbor-specimens.toml".into(),
        out: "target/arbor-preview".into(),
        count: None,
        seed: 1,
        manifest_only: false,
        validate_only: false,
        crop_edge: 96,
        relief: false,
        study: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--catalogue" => parsed.catalogue = args.next().ok_or("--catalogue requires a path")?.into(),
            "--out" => parsed.out = args.next().ok_or("--out requires a path")?.into(),
            "--count" => parsed.count = Some(args.next().ok_or("--count requires a number")?.parse()?),
            "--seed" => parsed.seed = args.next().ok_or("--seed requires a number")?.parse()?,
            "--manifest-only" => parsed.manifest_only = true,
            "--validate-only" => parsed.validate_only = true,
            "--relief"=>parsed.relief=true,
            "--competition-study"=>parsed.study=true,
            "--crop-edge" => parsed.crop_edge = args.next().ok_or("--crop-edge requires a number")?.parse()?,
            _ => return Err(format!("unknown option {argument}; use --catalogue PATH --out DIR [--count N --seed N --manifest-only --validate-only --crop-edge CM]").into()),
        }
    }
    if !(16..=128).contains(&parsed.crop_edge) {
        return Err("--crop-edge must be between 16 and 128 centimetre cells".into());
    }
    if parsed.manifest_only && parsed.validate_only {
        return Err("choose either --manifest-only or --validate-only".into());
    }
    Ok(parsed)
}

fn main() -> Result<()> {
    let options = options()?;
    let mut source = String::new();
    File::open(&options.catalogue)?
        .take(16 * 1024 * 1024 + 1)
        .read_to_string(&mut source)?;
    let catalogue = TreeCatalogue::from_toml(&source)?;
    if options.study {
        if options.count.is_some()
            || options.manifest_only
            || options.validate_only
            || options.relief
        {
            return Err("study requires a specimen catalogue without batch or crop modes".into());
        }
        return study::export(&catalogue, &options.out);
    }
    let catalogue = match options.count {
        Some(count) => catalogue.variants(count, options.seed)?,
        None => catalogue,
    };
    fs::create_dir_all(&options.out)?;
    let mut manifest = File::create_new(options.out.join("recipes.toml"))?;
    manifest.write_all(toml::to_string_pretty(&catalogue)?.as_bytes())?;
    if options.manifest_only {
        println!(
            "wrote {} reproducible recipes to {}",
            catalogue.specimens.len(),
            options.out.display()
        );
        return Ok(());
    }
    if options.validate_only {
        return validation::catalogue(&catalogue, &options.out);
    }
    let mut summary = BufWriter::new(File::create_new(options.out.join("summary.csv"))?);
    writeln!(
        summary,
        "file,name,species,seed,branches,points,buds,foliage,height_m,width_m,depth_m,dbh_m,geometry_capacity_bytes,index_capacity_bytes,generation_ms,index_ms,crop_ms,skeleton_hash,asset_hash,junction_voxels,foliage_voxels"
    )?;
    for (index, recipe) in catalogue.specimens.iter().enumerate() {
        let started = Instant::now();
        let asset = generate(recipe, GenerationLimits::default())
            .map_err(|error| format!("{}: {error}", recipe.name))?;
        let generation_ms = started.elapsed().as_secs_f64() * 1000.0;
        let (lo, hi) = asset.bounds();
        let started = Instant::now();
        let sampler = VoxelSampler::new(&asset)?;
        let sampler = if options.relief {
            sampler.with_bark_relief()
        } else {
            sampler
        };
        let index_ms = started.elapsed().as_secs_f64() * 1000.0;
        let filename = format!("{index:03}");
        output::graph(&options.out.join(format!("{filename}.tree.json")), &asset)?;

        let junction = output::junction(&asset).ok_or("generated tree has no detail branch")?;
        let foliage_point = asset.foliage.first().map_or(junction, |f| f.centre);
        let dimensions = [options.crop_edge; 3];
        let crop_min = |point: Vec3| {
            point
                .to_array()
                .map(|v| (v * 100.0).floor() as i64 - i64::from(options.crop_edge / 2))
        };
        let started = Instant::now();
        let junction_crop =
            sampler.rasterize_crop(crop_min(junction), dimensions, 128 * 128 * 128)?;
        let foliage_crop =
            sampler.rasterize_crop(crop_min(foliage_point), dimensions, 128 * 128 * 128)?;
        let crop_ms = started.elapsed().as_secs_f64() * 1000.0;
        output::crop(
            &options.out.join(format!("{filename}.junction.cmvox")),
            &junction_crop,
        )?;
        output::crop(
            &options.out.join(format!("{filename}.foliage.cmvox")),
            &foliage_crop,
        )?;
        let points: usize = asset.branches.iter().map(|b| b.points.len()).sum();
        let dbh = output::dbh(&asset).ok_or("root trunk does not cross DBH plane")?;
        writeln!(
            summary,
            "{filename},{},{:?},{},{},{},{},{},{:.6},{:.6},{:.6},{:.6},{},{},{:.4},{:.4},{:.4},{:016x},{:016x},{},{}",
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
            asset.geometry_bytes(),
            sampler.index_bytes(),
            generation_ms,
            index_ms,
            crop_ms,
            asset.skeleton_hash(),
            asset.stable_hash(),
            junction_crop.non_air_count(),
            foliage_crop.non_air_count()
        )?;
        println!(
            "{}: {} branches, {} foliage records; graph {:.1} ms, crops {:.1} ms; {:016x}",
            recipe.name,
            asset.branches.len(),
            asset.foliage.len(),
            generation_ms,
            crop_ms,
            asset.stable_hash()
        );
    }
    summary.flush()?;
    Ok(())
}
