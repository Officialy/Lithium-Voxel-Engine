//! Field-grown channel fixture and diagnostic exports for the sound pipeline.

use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use lithium_atmosphere::lightning::field::{FieldConfig, FieldGrid, SolveConfig, SolveReport};
use lithium_atmosphere::lightning::graph::{ChannelGraph, LeaderPolarity, NodeId};
use lithium_atmosphere::lightning::growth::{
    ConductorMode, GrowthConfig, GrowthStop, SequentialGrowth,
};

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
    let mut field = FieldGrid::new(FieldConfig {
        dimensions: [SIDE; 3],
        spacing_m: SPACING_M,
        origin_m: [-360.0, 300.0, -360.0],
        permittivity_f_per_m: 8.854_187_812_8e-12,
        max_cells: SIDE * SIDE * SIDE,
    })?;
    // This authored charge distribution drives the sequential field solver;
    // channel positions and acoustic region locations are not authored.
    for z in 1..SIDE - 1 {
        for y in 1..SIDE - 1 {
            for x in 1..SIDE - 1 {
                let radial = (x as f64 - 9.0).powi(2) + (z as f64 - 9.0).powi(2);
                let upper = (-(radial + (y as f64 - 13.0).powi(2)) / 18.0).exp();
                let lower = (-(radial + (y as f64 - 5.0).powi(2)) / 18.0).exp();
                field.set_charge_density([x, y, z], 6.0e-10 * (upper - lower))?;
            }
        }
    }
    let mut growth = SequentialGrowth::new(
        field,
        GrowthConfig {
            seed_cell: [9; 3],
            random_seed: seed,
            anchor_cm: [0; 3],
            max_nodes: MAX_NODES,
            exponent: 2.0,
            threshold_v_per_m: 0.0,
            reference_field_v_per_m: 1000.0,
            seed_time_us: 0,
            step_time_us: 500,
            solve: SolveConfig {
                max_iterations: 3000,
                tolerance_v: 0.05,
            },
            conductor: ConductorMode::FloatingBidirectional { charge_c: 0.0 },
            attachment_cells: Vec::new(),
        },
    )?;
    let stop = growth.run()?;
    if matches!(stop, GrowthStop::FieldNotConverged { .. }) {
        return Err(
            format!("field-grown capture refused an unconverged growth step: {stop:?}").into(),
        );
    }
    let field = growth.solve_current_field()?;
    if !field.converged || growth.last_solve_node_count() != Some(growth.graph().nodes().len()) {
        return Err("final field solve does not cover the complete accepted graph".into());
    }
    let graph = growth.graph();
    let mut children = vec![0usize; graph.nodes().len()];
    for node in graph.nodes() {
        if let Some(parent) = node.parent {
            children[parent.index()] += 1;
        }
    }
    let branch_points = children.iter().filter(|&&count| count > 1).count();
    if branch_points == 0 {
        return Err("the generated capture fixture has no branch points".into());
    }
    let latest_birth_us = graph
        .nodes()
        .iter()
        .map(|node| node.birth_time_us)
        .max()
        .ok_or("generated graph has no nodes")?;
    Ok(Scene {
        growth,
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
