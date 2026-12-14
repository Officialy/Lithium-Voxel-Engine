//! Field-grown channel fixture and diagnostic exports for the sound pipeline.

use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use lithium_atmosphere::lightning::field::SolveReport;
use lithium_atmosphere::lightning::graph::{ChannelGraph, LeaderPolarity, NodeId};
use lithium_atmosphere::lightning::growth::{GrowthStop, SequentialGrowth};
use lithium_atmosphere::lightning::laboratory::{DipoleConfig, DipoleDischarge};

pub(super) const SIDE: usize = 19;
pub(super) const SPACING_M: f64 = 40.0;
pub(super) const MAX_NODES: usize = 192;

pub(super) struct Scene {
    pub growth: SequentialGrowth,
    pub stop: GrowthStop,
    pub field: SolveReport,
    pub elapsed_ms: f64,
    pub branch_points: usize,
    pub latest_birth_us: u64,
}

pub(super) fn generate(seed: u64) -> Result<Scene, Box<dyn Error>> {
    let start = Instant::now();
    let discharge = DipoleDischarge::generate(DipoleConfig {
        seed,
        ..DipoleConfig::default()
    })?;
    if discharge.branch_points() == 0 {
        return Err("the generated capture fixture has no branch points".into());
    }
    let stop = discharge.stop().clone();
    let field = discharge.final_field();
    let branch_points = discharge.branch_points();
    let latest_birth_us = discharge.latest_birth_us();
    Ok(Scene {
        growth: discharge.into_growth(),
        stop,
        field,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        branch_points,
        latest_birth_us,
    })
}

pub(super) fn write_graph(path: &Path, graph: &ChannelGraph) -> Result<(), Box<dyn Error>> {
    let distances = graph.distances_from(NodeId(0))?;
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(
        file,
        "node,parent,x_m,y_m,z_m,birth_us,polarity,root_arclength_m"
    )?;
    for node in graph.nodes() {
        let parent = node.parent.map_or_else(String::new, |p| p.0.to_string());
        let polarity = match node.polarity {
            Some(LeaderPolarity::Positive) => "positive",
            Some(LeaderPolarity::Negative) => "negative",
            None => "seed",
        };
        writeln!(
            file,
            "{},{parent},{:.17},{:.17},{:.17},{},{polarity},{:.17}",
            node.id.0,
            node.position_m[0],
            node.position_m[1],
            node.position_m[2],
            node.birth_time_us,
            distances[node.id.index()],
        )?;
    }
    Ok(file.flush()?)
}
