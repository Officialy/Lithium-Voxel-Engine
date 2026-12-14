//! Portable diagnostic export, separate from the engine's persistence format.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use glam::Vec3;
use lithium_gen::arbor::{ARBOR_VERSION, FoliageKind, TreeAsset, VOXELIZER_VERSION, VoxelCrop};

use super::Result;

pub(super) fn csv(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            ch if ch.is_control() => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn vector(v: Vec3) -> String {
    format!("[{},{},{}]", v.x, v.y, v.z)
}

pub(super) fn graph(path: &Path, asset: &TreeAsset) -> Result<()> {
    let mut out = BufWriter::new(File::create_new(path)?);
    let (lo, hi) = asset.bounds();
    writeln!(
        out,
        "{{\"version\":{ARBOR_VERSION},\"units\":\"metres\",\"representation\":\"branch_graph\",\"name\":{},\"species\":{},\"seed\":\"{}\",\"hash\":\"{:016x}\",\"bounds\":[{},{}],\"branches\":[",
        quoted(&asset.recipe.name),
        quoted(&format!("{:?}", asset.recipe.species)),
        asset.recipe.seed,
        asset.stable_hash(),
        vector(lo),
        vector(hi)
    )?;
    for (index, branch) in asset.branches.iter().enumerate() {
        if index != 0 {
            writeln!(out, ",")?;
        }
        let parent = branch.parent.map_or_else(
            || "null".into(),
            |p| format!("[{},{},{}]", p.branch_id, p.segment, p.t),
        );
        write!(
            out,
            "{{\"id\":{},\"parent\":{},\"order\":{},\"dead\":{},\"points\":[",
            branch.id, parent, branch.order, branch.dead
        )?;
        for (i, point) in branch.points.iter().enumerate() {
            if i != 0 {
                write!(out, ",")?;
            }
            write!(
                out,
                "[{},{},{},{}]",
                point.position.x, point.position.y, point.position.z, point.radius_m
            )?;
        }
        write!(out, "]}}")?;
    }
    writeln!(out, "],\"foliage\":[")?;
    for (index, leaf) in asset.foliage.iter().enumerate() {
        if index != 0 {
            writeln!(out, ",")?;
        }
        let kind = match leaf.kind {
            FoliageKind::OakLeaf => 0,
            FoliageKind::RedwoodSpray => 1,
        };
        write!(
            out,
            "[{},{},{},{},{},{},{},{},{},{}]",
            kind,
            vector(leaf.centre),
            vector(leaf.axis),
            vector(leaf.side),
            leaf.length_m,
            leaf.width_m,
            leaf.leaf_length_m,
            leaf.leaf_width_m,
            leaf.shade,
            leaf.attachment.branch_id
        )?;
    }
    writeln!(out, "]}}")?;
    out.flush()?;
    Ok(())
}

pub(super) fn crop(path: &Path, crop: &VoxelCrop) -> Result<()> {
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

pub(super) fn dbh(asset: &TreeAsset) -> Option<f32> {
    let root = asset.branches.first()?;
    root.points.windows(2).find_map(|pair| {
        let [a, b] = [pair[0], pair[1]];
        if a.position.y <= 1.3 && b.position.y >= 1.3 && b.position.y > a.position.y {
            let t = (1.3 - a.position.y) / (b.position.y - a.position.y);
            Some(2.0 * (a.radius_m + (b.radius_m - a.radius_m) * t))
        } else {
            None
        }
    })
}

/// Prefer a real fork whose parent and child can both fit in a detail crop.
pub(super) fn junction(asset: &TreeAsset) -> Option<Vec3> {
    asset
        .branches
        .iter()
        .filter(|branch| branch.order >= 2 && !branch.dead)
        .find(|branch| {
            let Some(attachment) = branch.parent else {
                return false;
            };
            let parent = &asset.branches[attachment.branch_id as usize];
            let a = parent.points[attachment.segment as usize];
            let b = parent.points[attachment.segment as usize + 1];
            let radius = a.radius_m + (b.radius_m - a.radius_m) * attachment.t;
            let parent_direction = (b.position - a.position).normalize();
            let child_direction =
                (branch.points[1].position - branch.points[0].position).normalize();
            (0.012..=0.09).contains(&radius)
                && branch.points[0].radius_m >= 0.006
                && parent_direction.dot(child_direction) < 0.85
        })
        .or_else(|| asset.branches.get(1))
        .map(|branch| branch.points[0].position)
}
