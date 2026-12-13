//! Reproducible CPU laboratory: a branching channel, pulse CSV and stereo thunder.

#[path = "lightning_reference/audio_capture.rs"]
mod audio_capture;
#[path = "lightning_reference/visual_capture.rs"]
mod visual_capture;

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use lithium_atmosphere::lightning::field::{FieldConfig, FieldGrid, SolveConfig};
use lithium_atmosphere::lightning::graph::{ChannelGraph, LeaderPolarity, NodeId};
use lithium_atmosphere::lightning::growth::{
    ConductorMode, GrowthConfig, GrowthStop, SequentialGrowth,
};
use lithium_atmosphere::lightning::pulse::{HeidlerConfig, HeidlerPulse, MtleConfig, MtlePulse};
use lithium_atmosphere::lightning::refinement::{RefinedChannel, RefinementConfig};
use lithium_atmosphere::lightning::thunder::{AcousticPatch, ThunderConfig, ThunderPlan};

const SIDE: usize = 19;
const SPACING_M: f64 = 40.0;
const MAX_NODES: usize = 192;
const SAMPLE_RATE: u32 = 48_000;
const CAPTURE_SECONDS: usize = 6;
const VISUAL_DEPTH: u8 = 5;
const LISTENER_M: [f64; 3] = [100.0, 2.0, 500.0];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let output = args.next().map_or_else(
        || std::env::temp_dir().join("lithium-lightning-reference"),
        PathBuf::from,
    );
    let seed: u64 = args.next().map_or(Ok(7), |text| text.parse())?;
    if args.next().is_some() {
        return Err("usage: lightning_reference [output-directory] [seed]".into());
    }
    fs::create_dir_all(&output)?;
    let generation_start = Instant::now();
    let mut growth = fixture(seed)?;
    let stop = growth.run()?;
    if matches!(stop, GrowthStop::FieldNotConverged { .. }) {
        return Err(format!("reference refused growth: {stop:?}").into());
    }
    // A budget stop follows the last graph addition. Explicitly solve that
    // final geometry so the exported residual belongs to every exported node.
    let final_field = growth.solve_current_field()?;
    if !final_field.converged {
        return Err("final graph field did not converge within its configured budget".into());
    }
    let generation_ms = generation_start.elapsed().as_secs_f64() * 1000.0;
    let graph = growth.graph();
    let distances = graph.distances_from(NodeId(0))?;
    let shares = branch_shares(graph);
    let pulse = HeidlerPulse::new(HeidlerConfig {
        peak_current_a: 30_000.0,
        rise_time_s: 2.0e-6,
        decay_time_s: 50.0e-6,
        exponent: 3.0,
    })?;
    let latest_birth = graph
        .nodes()
        .iter()
        .map(|node| node.birth_time_us)
        .max()
        .unwrap_or(0);
    let pulse_time_us = latest_birth
        .checked_add(20_000)
        .ok_or("pulse time overflow")?;
    let plan = thunder_plan(graph, &distances, &shares, pulse, pulse_time_us, seed)?;
    let first_arrival = plan
        .earliest_arrival_s(LISTENER_M)
        .ok_or("no admitted sound sources")?;
    let refinement_start = Instant::now();
    let refined = RefinedChannel::new(
        graph,
        RefinementConfig {
            depth: VISUAL_DEPTH,
            seed,
            ..RefinementConfig::default()
        },
    )?;
    let refinement_ms = refinement_start.elapsed().as_secs_f64() * 1000.0;

    write_graph(&output.join("channel.csv"), graph, &distances, &shares)?;
    write_svg(&output.join("macro_lightning.svg"), graph, &shares, seed)?;
    visual_capture::write_csv(&output.join("refined_channel.csv"), &refined)?;
    visual_capture::write_svg(
        &output.join("lightning.svg"),
        graph,
        &refined,
        &shares,
        seed,
    )?;
    write_pulse(&output.join("pulse.csv"), &pulse)?;

    let audio_start = Instant::now();
    let mut samples = vec![[0.0_f32; 2]; SAMPLE_RATE as usize * CAPTURE_SECONDS];
    plan.render_stereo_into(&mut samples, 0.0, SAMPLE_RATE, LISTENER_M, [1.0, 0.0, 0.0])?;
    if samples.iter().flatten().any(|sample| !sample.is_finite()) {
        return Err("reference capture contains a non-finite sample".into());
    }
    let peak = samples
        .iter()
        .flatten()
        .map(|s| s.abs())
        .fold(0.0_f32, f32::max);
    if peak <= 0.0 || !peak.is_finite() {
        return Err("reference capture contains no finite audible signal".into());
    }
    // One capture-wide listening gain preserves every source's relative level.
    // This offline preview has no calibrated sound-pressure level.
    let capture_gain = 0.82 / peak;
    write_wav(&output.join("thunder.wav"), &samples, capture_gain)?;
    let audio_ms = audio_start.elapsed().as_secs_f64() * 1000.0;
    let children = child_counts(graph);
    let forks = children.iter().filter(|&&count| count > 1).count();
    let positive = graph
        .nodes()
        .iter()
        .filter(|node| node.polarity == Some(LeaderPolarity::Positive))
        .count();
    let negative = graph
        .nodes()
        .iter()
        .filter(|node| node.polarity == Some(LeaderPolarity::Negative))
        .count();
    let mut report = BufWriter::new(File::create(output.join("report.json"))?);
    writeln!(report, "{{")?;
    writeln!(
        report,
        "  \"model\": \"lithium-lightning-cpu-reference-v2\","
    )?;
    writeln!(report, "  \"seed\": {seed},")?;
    writeln!(report, "  \"stop\": \"{stop:?}\",")?;
    writeln!(report, "  \"grid_nodes_per_axis\": {SIDE},")?;
    writeln!(report, "  \"spacing_m\": {SPACING_M},")?;
    writeln!(report, "  \"graph_nodes\": {},", graph.nodes().len())?;
    writeln!(report, "  \"visual_depth\": {VISUAL_DEPTH},")?;
    writeln!(
        report,
        "  \"visual_segments\": {},",
        refined.segment_count()
    )?;
    writeln!(report, "  \"visual_points\": {},", refined.points().len())?;
    writeln!(
        report,
        "  \"refinement_allocated_bytes\": {},",
        refined.allocated_bytes()
    )?;
    writeln!(
        report,
        "  \"physical_channel_length_m\": {},",
        refined
            .edges()
            .iter()
            .map(|edge| edge.macro_length_m)
            .sum::<f64>()
    )?;
    writeln!(
        report,
        "  \"visual_channel_length_m\": {},",
        refined
            .edges()
            .iter()
            .map(|edge| edge.visual_length_m)
            .sum::<f64>()
    )?;
    writeln!(report, "  \"branch_points\": {forks},")?;
    writeln!(report, "  \"positive_nodes\": {positive},")?;
    writeln!(report, "  \"negative_nodes\": {negative},")?;
    writeln!(
        report,
        "  \"field_residual_v\": {},",
        final_field.residual_v
    )?;
    writeln!(
        report,
        "  \"floating_charge_c\": {},",
        final_field.floating_charge_c.unwrap_or(0.0)
    )?;
    writeln!(
        report,
        "  \"field_report_nodes\": {},",
        growth.last_solve_node_count().unwrap_or(0)
    )?;
    writeln!(
        report,
        "  \"growth_allocated_bytes\": {},",
        growth.allocated_bytes()
    )?;
    writeln!(report, "  \"acoustic_patches\": {},", plan.patches().len())?;
    writeln!(
        report,
        "  \"pressure_proxy_sum\": {},",
        plan.patches()
            .iter()
            .map(|patch| patch.pressure_weight)
            .sum::<f64>()
    )?;
    writeln!(
        report,
        "  \"audio_plan_bytes\": {},",
        plan.allocated_bytes()
    )?;
    writeln!(report, "  \"listener_m\": {LISTENER_M:?},")?;
    writeln!(report, "  \"pulse_time_us\": {pulse_time_us},")?;
    writeln!(report, "  \"first_arrival_s\": {first_arrival},")?;
    writeln!(
        report,
        "  \"pulse_i2_integral_a2_s\": {},",
        pulse.integral_current_squared(0.0, 0.02)?
    )?;
    writeln!(report, "  \"capture_sample_rate\": {SAMPLE_RATE},")?;
    writeln!(report, "  \"capture_pcm_bits\": 24,")?;
    writeln!(report, "  \"capture_seconds\": {CAPTURE_SECONDS},")?;
    writeln!(report, "  \"capture_raw_peak\": {peak},")?;
    writeln!(report, "  \"capture_master_gain\": {capture_gain},")?;
    writeln!(report, "  \"generation_wall_ms\": {generation_ms},")?;
    writeln!(report, "  \"refinement_wall_ms\": {refinement_ms},")?;
    writeln!(report, "  \"offline_audio_wall_ms\": {audio_ms},")?;
    writeln!(report, "  \"gpu_used\": false,")?;
    writeln!(report, "  \"production_audio_integrated\": false")?;
    writeln!(report, "}}")?;
    report.flush()?;
    writeln!(
        std::io::stdout().lock(),
        "{} nodes, {forks} branch points; first thunder {first_arrival:.6}s; output {}",
        graph.nodes().len(),
        output.display()
    )?;
    Ok(())
}

fn fixture(seed: u64) -> Result<SequentialGrowth, Box<dyn Error>> {
    let mut field = FieldGrid::new(FieldConfig {
        dimensions: [SIDE; 3],
        spacing_m: SPACING_M,
        origin_m: [-360.0, 300.0, -360.0],
        permittivity_f_per_m: 8.854_187_812_8e-12,
        max_cells: SIDE * SIDE * SIDE,
    })?;
    // Original authored two-lobe storm fixture. Outer faces retain zero
    // potential; this is not an inferred meteorological charge distribution.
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
    Ok(SequentialGrowth::new(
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
    )?)
}

fn child_counts(graph: &ChannelGraph) -> Vec<usize> {
    let mut counts = vec![0; graph.nodes().len()];
    for node in graph.nodes() {
        if let Some(parent) = node.parent {
            counts[parent.index()] += 1;
        }
    }
    counts
}

fn branch_shares(graph: &ChannelGraph) -> Vec<f64> {
    let children = child_counts(graph);
    let mut shares = vec![1.0; graph.nodes().len()];
    for node in graph.nodes() {
        if let Some(parent) = node.parent {
            shares[node.id.index()] = shares[parent.index()] / children[parent.index()] as f64;
        }
    }
    shares
}

fn thunder_plan(
    graph: &ChannelGraph,
    distances: &[f64],
    shares: &[f64],
    pulse: HeidlerPulse,
    pulse_time_us: u64,
    seed: u64,
) -> Result<ThunderPlan, Box<dyn Error>> {
    let propagated = MtlePulse::new(
        pulse,
        MtleConfig {
            speed_m_per_s: 1.0e8,
            attenuation_length_m: 1500.0,
        },
    )?;
    let mut patches = Vec::with_capacity(graph.nodes().len().saturating_sub(1));
    let mut total_weight = 0.0;
    for node in graph.nodes() {
        let Some(parent_id) = node.parent else {
            continue;
        };
        let parent = graph.node(parent_id)?;
        let s0 = distances[parent_id.index()];
        let s1 = distances[node.id.index()];
        let arclength = 0.5 * (s0 + s1);
        // One physical reference patch per macro edge. Visual refinement reuses
        // this plan; electrical subdivision needs a separate coherence contract.
        // The fixed scales make an uncalibrated pressure proxy, not pascals or
        // an acoustic-efficiency claim. Current and pulse shape affect raw gain.
        let i2 =
            propagated.integral_current_squared(arclength, 0.0, 0.02, shares[node.id.index()])?;
        let weight = (s1 - s0) / 1000.0 * (i2 / 100_000.0).sqrt();
        total_weight += weight;
        patches.push(AcousticPatch {
            position_m: std::array::from_fn(|axis| {
                0.5 * (parent.position_m[axis] + node.position_m[axis])
            }),
            emission_time_us: pulse_time_us + (arclength / 1.0e8 * 1.0e6).round() as u64,
            pressure_weight: weight,
            seed: seed ^ u64::from(node.id.0).wrapping_mul(0x9E37_79B9_7F4A_7C15),
        });
    }
    if total_weight <= 0.0 || !total_weight.is_finite() {
        return Err("no finite physical channel length for sound sources".into());
    }
    Ok(ThunderPlan::new(ThunderConfig::default(), patches)?)
}

fn write_graph(
    path: &Path,
    graph: &ChannelGraph,
    distances: &[f64],
    shares: &[f64],
) -> Result<(), Box<dyn Error>> {
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(
        file,
        "node,parent,x_m,y_m,z_m,birth_us,polarity,arclength_m,current_share"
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
            "{},{parent},{:.17},{:.17},{:.17},{},{polarity},{:.17},{:.17}",
            node.id.0,
            node.position_m[0],
            node.position_m[1],
            node.position_m[2],
            node.birth_time_us,
            distances[node.id.index()],
            shares[node.id.index()]
        )?;
    }
    Ok(file.flush()?)
}

fn write_pulse(path: &Path, pulse: &HeidlerPulse) -> Result<(), Box<dyn Error>> {
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(file, "time_us,current_a")?;
    for i in 0..=800 {
        let time_us = i as f64 * 0.5;
        writeln!(file, "{time_us},{:.17}", pulse.current_a(time_us * 1e-6))?;
    }
    Ok(file.flush()?)
}

fn write_svg(
    path: &Path,
    graph: &ChannelGraph,
    shares: &[f64],
    seed: u64,
) -> Result<(), Box<dyn Error>> {
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(
        file,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900" viewBox="0 0 1200 900">
<rect width="1200" height="900" fill="#07131f"/>
<g font-family="sans-serif" fill="#e5effb">
<text x="60" y="62" font-size="28">Lithium · intracloud branching reference</text>
<text x="60" y="94" font-size="17" fill="#96aabe">CPU field-driven topology · seed {seed} · stable 3D channel projection</text>
<text x="60" y="826" font-size="17" fill="#91cfff">Positive leader</text>
<text x="250" y="826" font-size="17" fill="#e4aaff">Negative leader</text>
<text x="60" y="858" font-size="15" fill="#96aabe">Accepted electrical tree; refined presentation is exported separately. No cloud rendering or voxel attachment.</text>
</g>"##
    )?;
    let project = |p: [f64; 3]| {
        [
            600.0 + 0.88 * (p[0] + 0.3 * p[2]),
            750.0 - 0.78 * (p[1] - 300.0) + 0.12 * p[2],
        ]
    };
    writeln!(file, r##"<g fill="none" stroke-linecap="round">"##)?;
    for node in graph.nodes() {
        let Some(parent) = node.parent else { continue };
        let a = project(graph.node(parent)?.position_m);
        let b = project(node.position_m);
        let color = if node.polarity == Some(LeaderPolarity::Positive) {
            "#91cfff"
        } else {
            "#e4aaff"
        };
        let width = 0.7 + 2.8 * shares[node.id.index()].sqrt();
        writeln!(
            file,
            r##"<path d="M {:.2} {:.2} L {:.2} {:.2}" stroke="{color}" stroke-width="{width:.2}"/>"##,
            a[0], a[1], b[0], b[1]
        )?;
    }
    let root = project(graph.node(NodeId(0))?.position_m);
    writeln!(
        file,
        r##"</g><circle cx="{:.2}" cy="{:.2}" r="5" fill="#ffffff"/></svg>"##,
        root[0], root[1]
    )?;
    Ok(file.flush()?)
}

fn write_wav(path: &Path, samples: &[[f32; 2]], gain: f32) -> Result<(), Box<dyn Error>> {
    let mut file = BufWriter::new(File::create(path)?);
    audio_capture::write_stereo_pcm24(&mut file, samples, SAMPLE_RATE, gain)?;
    Ok(file.flush()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_lod_preserves_physical_patches_and_raw_audio() {
        let mut graph = ChannelGraph::new([0; 3], [0.0, 600.0, 0.0], 0, 4).unwrap();
        let stem = graph
            .append(NodeId(0), [40.0, 600.0, 0.0], 500, LeaderPolarity::Positive)
            .unwrap();
        graph
            .append(stem, [40.0, 640.0, 0.0], 1000, LeaderPolarity::Positive)
            .unwrap();
        graph
            .append(stem, [40.0, 600.0, 40.0], 1500, LeaderPolarity::Positive)
            .unwrap();
        let distances = graph.distances_from(NodeId(0)).unwrap();
        let shares = branch_shares(&graph);
        let pulse = HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 30_000.0,
            rise_time_s: 2.0e-6,
            decay_time_s: 50.0e-6,
            exponent: 3.0,
        })
        .unwrap();
        let baseline = thunder_plan(&graph, &distances, &shares, pulse, 20_000, 7).unwrap();
        let times = [1.8, 1.9, 2.01, 2.1, 2.5, 3.2];
        let baseline_samples = times.map(|time| baseline.sample_mono(time, LISTENER_M));
        assert!(baseline_samples.iter().any(|sample| *sample != 0.0));
        for depth in [0, 2, 5, 8] {
            let visual = RefinedChannel::new(
                &graph,
                RefinementConfig {
                    depth,
                    seed: 13,
                    ..RefinementConfig::default()
                },
            )
            .unwrap();
            assert_eq!(visual.segment_count(), 3 << depth);
            // Physical source placement/weights use the accepted macro graph,
            // even when a presentation curve has a different metric length.
            let plan = thunder_plan(&graph, &distances, &shares, pulse, 20_000, 7).unwrap();
            assert_eq!(baseline.patches(), plan.patches());
            assert_eq!(
                baseline_samples,
                times.map(|time| plan.sample_mono(time, LISTENER_M))
            );
            assert_eq!(visual.edges().len(), plan.patches().len());
        }
    }

    #[test]
    fn pulse_peak_scales_raw_thunder_pressure_without_event_normalization() {
        let mut graph = ChannelGraph::new([0; 3], [0.0, 600.0, 0.0], 0, 2).unwrap();
        graph
            .append(NodeId(0), [40.0, 600.0, 0.0], 500, LeaderPolarity::Positive)
            .unwrap();
        let distances = graph.distances_from(NodeId(0)).unwrap();
        let shares = branch_shares(&graph);
        let pulse = |peak_current_a| {
            HeidlerPulse::new(HeidlerConfig {
                peak_current_a,
                rise_time_s: 2.0e-6,
                decay_time_s: 50.0e-6,
                exponent: 3.0,
            })
            .unwrap()
        };
        let base = thunder_plan(&graph, &distances, &shares, pulse(30_000.0), 1000, 7).unwrap();
        let doubled = thunder_plan(&graph, &distances, &shares, pulse(60_000.0), 1000, 7).unwrap();
        let base_weight = base.patches()[0].pressure_weight;
        assert!(base_weight > 0.0);
        assert!((doubled.patches()[0].pressure_weight / base_weight - 2.0).abs() < 1.0e-12);
        let time = base.earliest_arrival_s(LISTENER_M).unwrap() + 0.1;
        let base_sample = base.sample_mono(time, LISTENER_M);
        assert!(base_sample.abs() > 0.0);
        assert!((doubled.sample_mono(time, LISTENER_M) / base_sample - 2.0).abs() < 1.0e-12);
    }
}
