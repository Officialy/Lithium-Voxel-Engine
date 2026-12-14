//! Isolate a sampled leaf and its own supporting branch segment before auditing.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use glam::Vec3;
use lithium_gen::arbor::{
    Attachment, Branch, GenerationLimits, TreeAsset, TreeCatalogue, VOXELIZER_VERSION,
    VoxelSampler, generate,
};

use super::{Result, connectivity, csv, write_crop};

pub(super) fn audit(catalogue: &TreeCatalogue, requested: usize, out: &Path) -> Result<()> {
    let mut details = BufWriter::new(File::create_new(out.join("leaves.csv"))?);
    writeln!(
        details,
        "specimen,foliage_index,foliage_id,kind,wood_cells,foliage_cells,supported_foliage_cells_26,unsupported_foliage_cells_26,boundary_foliage_cells_26"
    )?;
    let mut summary = BufWriter::new(File::create_new(out.join("leaf_summary.csv"))?);
    writeln!(
        summary,
        "name,voxelizer_version,asset_hash,leaves_checked,leaves_without_foliage_cells,leaves_with_unsupported_cells,foliage_cells,supported_foliage_cells_26,unsupported_foliage_cells_26,boundary_foliage_cells_26"
    )?;
    for (specimen, recipe) in catalogue.specimens.iter().enumerate() {
        let asset = generate(recipe, GenerationLimits::default())?;
        let count = requested.min(asset.foliage.len());
        let mut missing = 0;
        let mut failures = 0;
        let mut total = connectivity::Report::default();
        for sample in 0..count {
            let index = if count <= 1 {
                0
            } else {
                sample * (asset.foliage.len() - 1) / (count - 1)
            };
            let leaf = asset.foliage[index];
            let parent = &asset.branches[leaf.attachment.branch_id as usize];
            let segment = leaf.attachment.segment as usize;
            let isolated = TreeAsset {
                recipe: recipe.clone(),
                branches: vec![Branch {
                    id: 0,
                    parent: None,
                    order: 0,
                    dead: parent.dead,
                    points: parent.points[segment..segment + 2].to_vec(),
                }],
                buds: Vec::new(),
                foliage: vec![lithium_gen::arbor::Foliage {
                    attachment: Attachment {
                        branch_id: 0,
                        segment: 0,
                        t: leaf.attachment.t,
                    },
                    ..leaf
                }],
            };
            let sampler = VoxelSampler::new(&isolated)?;
            let axis = leaf.axis.normalize();
            let side = (leaf.side - axis * axis.dot(leaf.side)).normalize();
            let half = axis.abs() * (leaf.length_m * 0.5).max(0.005)
                + side.abs() * (leaf.width_m * 0.5).max(0.005)
                + axis.cross(side).abs() * 0.005
                + Vec3::splat(0.02);
            let lo = (leaf.centre - half)
                .to_array()
                .map(|v| (f64::from(v) * 100.0).floor() as i64);
            let hi = (leaf.centre + half)
                .to_array()
                .map(|v| (f64::from(v) * 100.0).ceil() as i64);
            let mut dimensions = [0u32; 3];
            for axis in 0..3 {
                dimensions[axis] = u32::try_from(hi[axis] - lo[axis])?;
            }
            let crop = sampler.rasterize_crop(lo, dimensions, 128 * 128 * 128)?;
            let report = connectivity::inspect(&crop);
            missing += usize::from(report.foliage_cells == 0);
            failures += usize::from(report.unsupported != 0);
            if sample == 0 || (report.unsupported != 0 && failures == 1) {
                let suffix = if sample == 0 { "first" } else { "unsupported" };
                write_crop(
                    &out.join(format!("leaf_{specimen:03}_{suffix}.cmvox")),
                    &crop,
                )?;
            }
            writeln!(
                details,
                "{},{index},{},{:?},{},{},{},{},{}",
                csv(&recipe.name),
                leaf.id,
                leaf.kind,
                report.wood_cells,
                report.foliage_cells,
                report.supported,
                report.unsupported,
                report.boundary
            )?;
            total.foliage_cells += report.foliage_cells;
            total.supported += report.supported;
            total.unsupported += report.unsupported;
            total.boundary += report.boundary;
        }
        writeln!(
            summary,
            "{},{VOXELIZER_VERSION},{:016x},{count},{missing},{failures},{},{},{},{}",
            csv(&recipe.name),
            asset.stable_hash(),
            total.foliage_cells,
            total.supported,
            total.unsupported,
            total.boundary
        )?;
        println!(
            "{}: {count} isolated leaves/sprays, {failures} with unsupported cells, {missing} without foliage cells",
            recipe.name
        );
    }
    details.flush()?;
    summary.flush()?;
    Ok(())
}
