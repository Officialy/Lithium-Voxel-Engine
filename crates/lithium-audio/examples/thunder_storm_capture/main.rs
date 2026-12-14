//! Actual Kira output driven by one physical discharge, listener and cm snapshot.

mod render;
mod scene;

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use lithium_atmosphere::lightning::laboratory::{DipoleConfig, DipoleDischarge};
use lithium_atmosphere::lightning::pulse::{HeidlerConfig, HeidlerPulse};
use lithium_atmosphere::lightning::thunder::mapping::{
    MappedThunder, MappingConfig, MappingLimits, SourcePalette,
};
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, PreparedThunderBank, SourceKey, SourceKind,
};

use scene::Result;

const RATE: u32 = 48_000;
const CLAPS: [SourceKey; 1] = [SourceKey {
    kind: SourceKind::Clap,
    seed: 42,
}];
const ROLLS: [SourceKey; 2] = [
    SourceKey {
        kind: SourceKind::Roll,
        seed: 7,
    },
    SourceKey {
        kind: SourceKind::Roll,
        seed: 1234,
    },
];

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let output = args.next().map_or_else(
        || std::env::temp_dir().join("lithium-thunder-engine-r06"),
        PathBuf::from,
    );
    let seed = args.next().map_or(Ok(7), |arg| arg.parse::<u64>())?;
    if args.next().is_some() {
        return Err("usage: thunder_storm_capture [output_directory] [seed]".into());
    }
    fs::create_dir_all(&output)?;
    let start = Instant::now();
    let miniature = DipoleDischarge::generate(DipoleConfig::centimetre(seed))?;
    let miniature_growth_ms = start.elapsed().as_secs_f64() * 1000.0;
    let pulse = miniature.pulse(30_000.0)?;
    let mut restrike = miniature.pulse(18_000.0)?;
    restrike.pulse_id = 2;
    restrike.onset_time_us += 40_000;
    restrike.envelope = HeidlerPulse::new(HeidlerConfig {
        peak_current_a: 18_000.0,
        rise_time_s: 2.0e-6,
        decay_time_s: 50.0e-6,
        exponent: 3.0,
    })?;
    let mini = MappedThunder::prepare(
        miniature.graph(),
        &[pulse, restrike],
        SourcePalette {
            claps: &CLAPS,
            rolls: &ROLLS,
        },
        MappingConfig {
            cell_size_m: 2.0,
            max_edge_length_m: 1.0,
            clap_distance_m: 100.0 / 128.0,
            reference_heating_a2_s_m: 1.0e4,
            pressure_scale: 0.65,
            max_total_pressure_gain: 4.0,
            seed,
        },
        MappingLimits {
            max_nodes: 192,
            max_pulses: 2,
            max_regions: 64,
            max_edge_visits: 4096,
            max_bytes: 1 << 20,
        },
    )?;
    let bank_start = Instant::now();
    let bank = Arc::new(PreparedThunderBank::prepare(
        RATE,
        &[CLAPS[0], ROLLS[0], ROLLS[1]],
        BankLimits::default(),
    )?);
    let bank_ms = bank_start.elapsed().as_secs_f64() * 1000.0;
    let clear = scene::snapshot(false)?;
    let wall = scene::snapshot(true)?;
    let clear_table = scene::table(&clear)?;
    let wall_table = scene::table(&wall)?;
    let mut captures = Vec::new();
    for (name, geometry, table, moving) in [
        ("centimetre_open.wav", &clear, &clear_table, false),
        ("centimetre_wall.wav", &wall, &wall_table, false),
        ("centimetre_moving.wav", &wall, &wall_table, true),
    ] {
        captures.push(render::capture(
            name,
            Arc::clone(&bank),
            &mini,
            Some((geometry, table)),
            moving,
            false,
        )?);
    }
    let full = DipoleDischarge::generate(DipoleConfig {
        seed,
        ..DipoleConfig::default()
    })?;
    let full_map = MappedThunder::prepare(
        full.graph(),
        &[full.pulse(30_000.0)?],
        SourcePalette {
            claps: &CLAPS,
            rolls: &ROLLS,
        },
        MappingConfig {
            cell_size_m: 500.0,
            max_edge_length_m: 80.0,
            clap_distance_m: 100.0,
            reference_heating_a2_s_m: 1.0e6,
            pressure_scale: 1.0,
            max_total_pressure_gain: 4.0,
            seed,
        },
        MappingLimits {
            max_nodes: 192,
            max_pulses: 1,
            max_regions: 32,
            max_edge_visits: 4096,
            max_bytes: 1 << 20,
        },
    )?;
    captures.push(render::capture(
        "engine_thunder.wav",
        Arc::clone(&bank),
        &full_map,
        None,
        false,
        true,
    )?);
    let peak = captures
        .iter()
        .map(|capture| capture.peak())
        .fold(0.0_f32, f32::max);
    if !peak.is_finite() || peak <= 0.0 || peak >= lithium_audio::mixer::limiter::CEILING {
        return Err("captured mix was silent, nonfinite or reached the engine limiter".into());
    }
    let gain = 0.82 / peak;
    let mut reports = Vec::new();
    for capture in &captures {
        capture.write_wav(&output, gain)?;
        capture.write_paths(&output)?;
        println!(
            "{}: peak {:.6}, {} material paths, {:.3} ms Kira render, completed {:?}",
            capture.name,
            capture.peak(),
            capture.path_queries,
            capture.render_ms,
            capture.completion
        );
        reports.push(capture.report(gain));
    }
    let mut graph = BufWriter::new(File::create(output.join("channel.csv"))?);
    writeln!(graph, "node,parent,x_m,y_m,z_m,birth_us")?;
    for node in miniature.graph().nodes() {
        writeln!(
            graph,
            "{},{},{:.17},{:.17},{:.17},{}",
            node.id.0,
            node.parent.map_or(String::new(), |id| id.0.to_string()),
            node.position_m[0],
            node.position_m[1],
            node.position_m[2],
            node.birth_time_us
        )?;
    }
    graph.flush()?;
    let report = serde_json::json!({
        "model": "lithium-thunder-engine-r06", "seed": seed, "sample_rate_hz": RATE,
        "pcm_bits": 24, "real_kira_mixer": true, "hardware_audio_device": false,
        "recorded_audio_used": false, "calibrated_pressure_or_material_coefficients": false,
        "source_revision": "thunder-synth-55f6059-bounded-v1-pcm16", "shared_export_gain": gain,
        "agent_listening_assessment_performed": false,
        "bank_bytes": bank.allocated_bytes(), "bank_prepare_ms": bank_ms,
        "miniature": {"nodes": miniature.graph().nodes().len(), "branch_points": miniature.branch_points(),
            "field_residual_v": miniature.final_field().residual_v, "growth_ms": miniature_growth_ms,
            "grid_spacing_m": 0.3125, "anchor_cm": [0,0,0], "regions": mini.emissions().len(),
            "pulse_onsets_us": [pulse.onset_time_us, restrike.onset_time_us],
            "listener_position_m": [-3.8,2.8,-3.8], "gpu_reference_seed": 7,
            "gpu_capture_uses_same_graph_and_pulses": seed == 7},
        "captures": reports,
    });
    fs::write(
        output.join("report.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    Ok(())
}
