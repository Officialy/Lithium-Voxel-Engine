//! Audit bounded tree occupancy; this does not install assets in the world.

mod connectivity;
mod fixtures;
mod leaves;

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use lithium_gen::arbor::{TreeCatalogue, VOXELIZER_VERSION, VoxelCrop, VoxelSampler};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let mut out = PathBuf::from("target/arbor-support");
    let mut catalogue = PathBuf::from("crates/lithium-content/pack/arbor-specimens.toml");
    let mut samples = 256usize;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--out" => out = args.next().ok_or("--out requires a path")?.into(),
            "--catalogue" => {
                catalogue = args.next().ok_or("--catalogue requires a path")?.into();
            }
            "--leaf-samples" => {
                samples = args
                    .next()
                    .ok_or("--leaf-samples requires a count")?
                    .parse()?;
            }
            _ => {
                return Err(format!(
                    "unknown option {argument}; use --out DIR --catalogue PATH --leaf-samples N"
                )
                .into());
            }
        }
    }
    if !(1..=4096).contains(&samples) {
        return Err("--leaf-samples must be in 1..=4096 per specimen".into());
    }
    let mut source = String::new();
    File::open(catalogue)?
        .take(16 * 1024 * 1024 + 1)
        .read_to_string(&mut source)?;
    let catalogue = TreeCatalogue::from_toml(&source)?;
    if catalogue.specimens.len() > 12 {
        return Err("support audit admits at most 12 specimen templates".into());
    }
    fs::create_dir_all(&out)?;
    let mut summary = BufWriter::new(File::create_new(out.join("fixtures.csv"))?);
    writeln!(
        summary,
        "file,voxelizer_version,asset_hash,wood_cells,wood_components_6,foliage_cells,supported_foliage_cells_26,unsupported_foliage_cells_26,boundary_foliage_cells_26,crop_hash,crop_ms"
    )?;
    for (name, asset, min, dimensions) in fixtures::all() {
        let sampler = VoxelSampler::new(&asset)?;
        let start = Instant::now();
        let crop = sampler.rasterize_crop(min, dimensions, 128 * 128 * 128)?;
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        let report = connectivity::inspect(&crop);
        write_crop(&out.join(format!("{name}.cmvox")), &crop)?;
        writeln!(
            summary,
            "{name},{VOXELIZER_VERSION},{:016x},{},{},{},{},{},{},{:016x},{elapsed:.4}",
            asset.stable_hash(),
            report.wood_cells,
            report.wood_components,
            report.foliage_cells,
            report.supported,
            report.unsupported,
            report.boundary,
            crop.stable_hash()
        )?;
    }
    summary.flush()?;
    leaves::audit(&catalogue, samples, &out)?;
    println!(
        "wrote version {VOXELIZER_VERSION} coverage and support evidence to {}",
        out.display()
    );
    Ok(())
}

fn write_crop(path: &Path, crop: &VoxelCrop) -> Result<()> {
    let mut out = BufWriter::new(File::create_new(path)?);
    out.write_all(b"LTCMVOX\0")?;
    out.write_all(&VOXELIZER_VERSION.to_le_bytes())?;
    for value in crop.min_cm {
        out.write_all(&value.to_le_bytes())?;
    }
    for value in crop.dimensions {
        out.write_all(&value.to_le_bytes())?;
    }
    out.write_all(&crop.cells)?;
    out.flush()?;
    Ok(())
}

fn csv(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}
