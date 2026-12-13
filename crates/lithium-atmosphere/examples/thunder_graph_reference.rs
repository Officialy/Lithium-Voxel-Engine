//! Field-grown lightning through bounded source mapping and device-frame playback.

#[path = "lightning_reference/audio_capture.rs"]
mod audio_capture;
#[path = "thunder_graph_reference/render.rs"]
mod render;
#[path = "thunder_graph_reference/report.rs"]
mod report;
#[path = "thunder_graph_reference/scene.rs"]
mod scene;

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::Instant;

use lithium_atmosphere::lightning::graph::{ChannelGraph, NodeId};
use lithium_atmosphere::lightning::pulse::{HeidlerConfig, HeidlerPulse, MtleConfig};
use lithium_atmosphere::lightning::refinement::{RefinedChannel, RefinementConfig};
use lithium_atmosphere::lightning::thunder::mapping::{
    MappedThunder, MappingConfig, MappingLimits, MappingPulse, SourcePalette,
};
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, ListenerPose, PreparedThunderBank, PropagationConfig, SourceKey, SourceKind,
};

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
const NEAR_LISTENER: ListenerPose = ListenerPose {
    position_m: [100.0, 2.0, 500.0],
    right: [1.0, 0.0, 0.0],
};
const FAR_LISTENER: ListenerPose = ListenerPose {
    position_m: [100.0, 2.0, 4000.0],
    right: [1.0, 0.0, 0.0],
};

struct MappedCapture {
    filename: &'static str,
    description: &'static str,
    listener: ListenerPose,
    peak_current_a: f64,
    mapping: MappedThunder,
    mapping_ms: f64,
    audio: render::Capture,
    partition_identical: bool,
}

struct Validation {
    zero_current_is_empty: bool,
    full_to_half_heat_ratio: f64,
    half_current_max_sample_error: f64,
    visual_detail_segment_counts: [usize; 2],
    visual_detail_mapping_identical: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let output = args.next().map_or_else(
        || std::env::temp_dir().join("lithium-thunder-graph-r05"),
        PathBuf::from,
    );
    let seed: u64 = args.next().map_or(Ok(7), |value| value.parse())?;
    if args.next().is_some() {
        return Err("usage: thunder_graph_reference [output-directory] [graph-seed]".into());
    }
    fs::create_dir_all(&output)?;
    let scene = scene::generate(seed)?;
    let graph = scene.growth.graph();
    let onset_us = scene
        .latest_birth_us
        .checked_add(20_000)
        .ok_or("pulse onset overflow")?;
    let (full, full_map_ms) = map(graph, onset_us, 30_000.0, seed)?;
    let (half, half_map_ms) = map(graph, onset_us, 15_000.0, seed)?;
    let (zero, _) = map(graph, onset_us, 0.0, seed)?;
    if !zero.emissions().is_empty() || zero.total_heating_proxy_a2_s_m() != 0.0 {
        return Err("zero current unexpectedly produced sound sources".into());
    }
    if full.emissions().is_empty() || full.emissions().len() != half.emissions().len() {
        return Err("full and half current have inconsistent source support".into());
    }
    for (a, b) in full.emissions().iter().zip(half.emissions()) {
        if a.source != b.source
            || a.position_m != b.position_m
            || a.emission_time_us != b.emission_time_us
            || (f64::from(b.gain) - 0.5 * f64::from(a.gain)).abs() > 1e-7
        {
            return Err(
                "current scaling changed source identity, geometry, timing or linear gain".into(),
            );
        }
    }
    let heat_ratio = half.total_heating_proxy_a2_s_m() / full.total_heating_proxy_a2_s_m();
    if (heat_ratio - 0.25).abs() > 1e-12 {
        return Err("half current did not produce one-quarter heating proxy".into());
    }
    let mut visual_detail_segment_counts = [0; 2];
    for (slot, depth) in visual_detail_segment_counts.iter_mut().zip([0, 5]) {
        let visual = RefinedChannel::new(
            graph,
            RefinementConfig {
                depth,
                seed,
                ..RefinementConfig::default()
            },
        )?;
        *slot = visual.segment_count();
        let (remapped, _) = map(graph, onset_us, 30_000.0, seed)?;
        if remapped.emissions() != full.emissions() || remapped.regions() != full.regions() {
            return Err("presentation detail changed physical sound mapping".into());
        }
    }
    let bank_start = Instant::now();
    let keys = [CLAPS[0], ROLLS[0], ROLLS[1]];
    let bank = PreparedThunderBank::prepare(render::SAMPLE_RATE, &keys, BankLimits::default())?;
    let bank_ms = bank_start.elapsed().as_secs_f64() * 1000.0;
    let propagation = PropagationConfig {
        near_distance_m: 200.0,
        distance_lowpass_hz: Some(12_000.0),
        ..PropagationConfig::default()
    };
    let (far, far_map_ms) = map(graph, onset_us, 30_000.0, seed)?;
    let definitions = [
        (
            "strike.wav",
            "Field-grown channel, 30 kA pulse, nearby listener",
            NEAR_LISTENER,
            30_000.0,
            full,
            full_map_ms,
        ),
        (
            "half_current.wav",
            "Same channel and listener, 15 kA pulse, same export gain",
            NEAR_LISTENER,
            15_000.0,
            half,
            half_map_ms,
        ),
        (
            "distant.wav",
            "Same 30 kA event at a farther listener, same export gain",
            FAR_LISTENER,
            30_000.0,
            far,
            far_map_ms,
        ),
    ];
    let mut captures = Vec::new();
    captures.try_reserve_exact(definitions.len())?;
    for (filename, description, listener, peak_current_a, mapping, mapping_ms) in definitions {
        let audio = render::capture(
            &bank,
            mapping.emissions(),
            listener,
            propagation,
            render::BLOCK_FRAMES,
        )?;
        let alternate = render::capture(&bank, mapping.emissions(), listener, propagation, 1024)?;
        if audio.samples != alternate.samples {
            return Err(
                "257- and 1024-frame callback partitions produced different samples".into(),
            );
        }
        captures.push(MappedCapture {
            filename,
            description,
            listener,
            peak_current_a,
            mapping,
            mapping_ms,
            audio,
            partition_identical: true,
        });
    }
    if captures[0].audio.samples.len() != captures[1].audio.samples.len() {
        return Err("current scaling changed capture duration".into());
    }
    let half_current_max_sample_error = captures[0]
        .audio
        .samples
        .iter()
        .flatten()
        .zip(captures[1].audio.samples.iter().flatten())
        .map(|(&a, &b)| (f64::from(b) - 0.5 * f64::from(a)).abs())
        .fold(0.0, f64::max);
    if half_current_max_sample_error > f64::from(captures[0].audio.raw_peak) * 1e-6 {
        return Err("prepared propagation or playback broke linear current scaling".into());
    }
    let validation = Validation {
        zero_current_is_empty: true,
        full_to_half_heat_ratio: heat_ratio,
        half_current_max_sample_error,
        visual_detail_segment_counts,
        visual_detail_mapping_identical: true,
    };
    let peak = captures
        .iter()
        .map(|c| c.audio.raw_peak)
        .fold(0.0, f32::max);
    let export_gain = 0.82 / peak;
    for capture in &captures {
        let mut wav = BufWriter::new(File::create(output.join(capture.filename))?);
        audio_capture::write_stereo_pcm24(
            &mut wav,
            capture.audio.audible_samples(),
            render::SAMPLE_RATE,
            export_gain,
        )?;
        wav.flush()?;
        let sources_file = if capture.filename == "strike.wav" {
            "sources.csv".to_owned()
        } else {
            capture.filename.replace(".wav", "_sources.csv")
        };
        report::write_regions(&output.join(sources_file), capture)?;
        println!(
            "{}: {} regions, {} frames, map {:.3} ms, prepare {:.3} ms, render {:.3} ms",
            capture.filename,
            capture.mapping.emissions().len(),
            capture.audio.audible_samples().len(),
            capture.mapping_ms,
            capture.audio.preparation_ms,
            capture.audio.render_ms
        );
    }
    scene::write_graph(&output.join("channel.csv"), graph)?;
    report::write_svg(
        &output.join("sources.svg"),
        graph,
        &captures[0].mapping,
        seed,
    )?;
    report::write(
        &output.join("report.json"),
        report::Report {
            scene: &scene,
            seed,
            onset_us,
            bank: &bank,
            bank_ms,
            propagation,
            captures: &captures,
            validation: &validation,
            export_gain,
        },
    )?;
    println!(
        "{} field-grown nodes / {} branch points; shared export gain {:.6}; {}",
        graph.nodes().len(),
        scene.branch_points,
        export_gain,
        output.display()
    );
    Ok(())
}

fn map(
    graph: &ChannelGraph,
    onset_time_us: u64,
    peak_current_a: f64,
    seed: u64,
) -> Result<(MappedThunder, f64), Box<dyn Error>> {
    let start = Instant::now();
    let envelope = HeidlerPulse::new(HeidlerConfig {
        peak_current_a,
        rise_time_s: 2.0e-6,
        decay_time_s: 50.0e-6,
        exponent: 3.0,
    })?;
    let mapped = MappedThunder::prepare(
        graph,
        &[MappingPulse {
            pulse_id: 1,
            origin: NodeId(0),
            onset_time_us,
            envelope,
            propagation: MtleConfig {
                speed_m_per_s: 1.0e8,
                attenuation_length_m: 1500.0,
            },
            integration_duration_s: 0.02,
            initial_current_share: 1.0,
        }],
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
            max_nodes: scene::MAX_NODES,
            max_pulses: 1,
            max_regions: 32,
            max_edge_visits: 4096,
            max_bytes: 1024 * 1024,
        },
    )?;
    Ok((mapped, start.elapsed().as_secs_f64() * 1000.0))
}
