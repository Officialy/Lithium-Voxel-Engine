//! A controlled comparison of the same woodland oak, with a neighbour and a cut.
use super::{Result, output};
use lithium_core::centimetres::WorldVoxel;
use lithium_gen::arbor::{BranchCuts, Planting, TreeCatalogue, grow_in_stand};
use std::{fs, path::Path};

pub(super) fn export(catalogue: &TreeCatalogue, dir: &Path) -> Result<()> {
    let site = |name: &str, x| -> Result<Planting> {
        Ok(Planting {
            base: WorldVoxel::new([x, 0, 0])?,
            recipe: catalogue
                .specimens
                .iter()
                .find(|r| r.name == name)
                .ok_or("study specimen missing")?
                .clone(),
        })
    };
    let sites = [site("woodland_oak", 0)?, site("mature_coast_redwood", 650)?];
    let alone = grow_in_stand(&sites[..1], 0, Default::default())?;
    let grouped = grow_in_stand(&sites, 0, Default::default())?;
    let mut leaves = vec![0usize; grouped.branches.len()];
    for l in &grouped.foliage {
        leaves[l.attachment.branch_id as usize] += 1;
    }
    for b in grouped.branches.iter().rev() {
        if let Some(a) = b.parent {
            leaves[a.branch_id as usize] += leaves[b.id as usize];
        }
    }
    let limb = grouped
        .branches
        .iter()
        .filter(|b| b.order == 1 && !b.dead && b.points[0].position.y > 0.)
        .max_by_key(|b| leaves[b.id as usize])
        .ok_or("missing study limb")?;
    let cuts = BranchCuts {
        original: format!("{:016x}", grouped.stable_hash()),
        branches: vec![limb.id],
    };
    let text = toml::to_string(&cuts)?;
    let edited = toml::from_str::<BranchCuts>(&text)?.replay(&grouped)?;
    fs::create_dir(dir)?;
    fs::write(dir.join("cuts.toml"), text)?;
    for (name, tree) in [("alone", alone), ("grouped", grouped), ("edited", edited)] {
        println!(
            "{name} branches={} foliage={} hash={:016x}",
            tree.branches.len(),
            tree.foliage.len(),
            tree.stable_hash()
        );
        output::graph(&dir.join(format!("{name}.tree.json")), &tree)?;
    }
    Ok(())
}
