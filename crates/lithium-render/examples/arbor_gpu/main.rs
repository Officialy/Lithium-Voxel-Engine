//! Native wide tree captures with per-ray CPU parity. No implicit adapter fallback.
#[path = "../support/cm_discrete.rs"]
mod cm_discrete;
#[path = "../support/cm_software.rs"]
mod cm_software;
mod forest;
mod view;

use cm_software::Result;
use glam::DVec3;
use lithium_core::{
    centimetres::WorldVoxel,
    cm_store::RegistryKey,
    cm_tree::{ExportLimits, REGION_GENERATION_WORK, TreeLimits},
};
use lithium_gen::arbor::{BakeLimits, GenerationLimits, TreeCatalogue, VoxelSampler, generate};
use lithium_render::cm_gpu::WideSnapshotGpu;
use std::time::Instant;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let name = args.next().ok_or("specimen required")?;
    if name == "woodland-walk" {
        if args.next().is_some() {
            return Err("woodland-walk takes no arguments".into());
        }
        return forest::walk::run();
    }
    if name == "stand-stream" {
        if args.next().is_some() {
            return Err("stand-stream takes no arguments".into());
        }
        return forest::route::run();
    }
    let output = args.next().ok_or("output PNG required")?;
    let size: u32 = args.next().ok_or("height in pixels required")?.parse()?;
    if !(64..=2048).contains(&size) {
        return Err("height must be 64..2048".into());
    }
    let mode = args.next().ok_or("use full, walk or bark")?;
    let features = wgpu::Features::SHADER_INT64;
    let (device, queue) = match args.next().as_deref() {
        Some("--software") => cm_software::software_device(features)?,
        Some("--hardware") => {
            let adapter = cm_discrete::adapter(&args.next().ok_or("named discrete GPU required")?)?;
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_features: features,
                ..Default::default()
            }))?
        }
        _ => return Err("explicit --software or --hardware NAME required".into()),
    };
    let flag = args.next();
    let compact = flag.as_deref() == Some("--compact");
    let translate = match flag.as_deref() {
        None => false,
        Some("--translate") => true,
        Some("--compact")
            if matches!(
                name.as_str(),
                "stand" | "stand-near" | "stand-lod" | "stand-canopy"
            ) =>
        {
            false
        }
        _ => return Err("unexpected argument".into()),
    };
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let catalogue = TreeCatalogue::from_toml(include_str!(
        "../../../lithium-content/pack/arbor-specimens.toml"
    ))?;
    if name == "woodland-plot" {
        if translate {
            return Err("woodland plot uses fixed coordinates".into());
        }
        return forest::plot::capture(&catalogue, &device, &queue, &output, size, &mode);
    }
    let detail = match name.as_str() {
        "stand" => Some(forest::Detail::Full),
        "stand-lod" => Some(forest::Detail::Compact),
        "stand-canopy" => Some(forest::Detail::Canopy),
        "stand-near" => Some(forest::Detail::Near),
        _ => None,
    };
    if let Some(detail) = detail {
        if translate {
            return Err("stand uses a fixed signed window".into());
        }
        let (snapshot, export) = forest::build(&catalogue, detail, compact)?;
        let gpu = WideSnapshotGpu::new(&device, &export, 32 << 20)?;
        println!("stand upload_bytes={}", gpu.size_bytes());
        drop(export);
        let dir = std::path::Path::new(&output);
        std::fs::create_dir(dir)?;
        let views = if mode == "suite" {
            vec!["trail", "crown", "overlook", "above"]
        } else {
            vec![mode.as_str()]
        };
        for v in views {
            let camera = view::Camera::stand(v, size)?;
            let begin = Instant::now();
            let frame = view::capture(&device, &queue, &gpu, &snapshot, camera)?;
            println!(
                "view={v} checked_rays={} probes={} material_hits={:?} capture_and_check_ms={}",
                frame.rays,
                frame.probes,
                frame.hits,
                begin.elapsed().as_millis()
            );
            frame.image.save(dir.join(format!("{v}.png")))?;
        }
        return Ok(());
    }
    let recipe = catalogue
        .specimens
        .iter()
        .find(|r| r.name == name)
        .ok_or("unknown tree")?;
    let asset = generate(recipe, GenerationLimits::default())?;
    let sampler = VoxelSampler::new(&asset)?.with_bark_relief();
    let lift = 1 - (f64::from(sampler.bounds().0.y) * 100.).floor() as i64;
    let limits = BakeLimits {
        storage: TreeLimits {
            leaf_bytes: 192 << 20,
            leaf_entries: 2_000_000,
            branches: 200_000,
            regions: 512,
            edits: 0,
        },
        region_work: 512 * REGION_GENERATION_WORK,
        sample_work: 4_200_000_000,
    };
    let mut first = None;
    for shift in [0, 512 * 2_000_000i64]
        .into_iter()
        .take(if translate { 2 } else { 1 })
    {
        let base = WorldVoxel::new([shift, lift - shift, shift])?;
        let baked = sampler.bake_cm(base, RegistryKey([0xa4; 32]), [1, 2, 3, 4], limits)?;
        let export = baked.export(ExportLimits {
            roots: 512,
            branches: 200_000,
            child_refs: 4_000_000,
            leaves: 2_000_000,
            leaf_bytes: 192 << 20,
        })?;
        let gpu = WideSnapshotGpu::new(&device, &export, 32 << 20)?;
        let anchor = baked.window().anchor_cm();
        let local = DVec3::from_array(std::array::from_fn(|i| (base.cm()[i] - anchor[i]) as f64));
        let camera = view::Camera::new(local, recipe, &mode, size)?;
        let begin = Instant::now();
        let frame = view::capture(&device, &queue, &gpu, baked.snapshot(), camera)?;
        println!(
            "{name} shift_cm={shift} cells={} upload_bytes={} checked_rays={} probes={} material_hits={:?} capture_and_check_ms={}",
            baked.occupied,
            gpu.size_bytes(),
            frame.rays,
            frame.probes,
            &frame.hits[..5],
            begin.elapsed().as_millis()
        );
        if let Some(reference) = &first {
            if reference != &frame {
                return Err("translated records differ".into());
            }
        } else {
            first = Some(frame);
        }
    }
    let mut output = std::io::BufWriter::new(std::fs::File::create_new(output)?);
    first
        .ok_or("no frame")?
        .image
        .write_to(&mut output, image::ImageFormat::Png)?;
    std::io::Write::flush(&mut output)?;
    Ok(())
}
