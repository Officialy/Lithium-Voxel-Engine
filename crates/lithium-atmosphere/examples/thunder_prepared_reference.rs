//! Offline listening fixtures for the bounded, worker-prepared thunder source.

#[path = "lightning_reference/audio_capture.rs"]
mod audio_capture;

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::time::Instant;

use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EmissionInfo, EventLimits, ListenerPose, PreparedThunderBank, PreparedThunderEvent,
    PropagationConfig, SOURCE_MODEL_REVISION, SourceKey, SourceKind, TextureEmission,
};

const SAMPLE_RATE: u32 = 48_000;
const AUDITION_LEAD_FRAMES: u64 = 21_600;
const QUIET_TAIL_FRAMES: u64 = 12_000;
const MAX_CAPTURE_FRAMES: usize = SAMPLE_RATE as usize * 20;
const BLOCK_FRAMES: usize = 257;
const BASELINE_FRAMES: usize = 398_400;
const MAX_FIXTURE_EMISSIONS: usize = 6;

struct CaptureDefinition<'a> {
    filename: &'static str,
    description: &'static str,
    emissions: &'a [TextureEmission],
    propagation: PropagationConfig,
    trim_travel_silence: bool,
    fixed_frames: Option<usize>,
}

struct CaptureReport {
    frames: usize,
    first_frame: u64,
    earliest_arrival_frame: u64,
    end_frame: u64,
    retained_event_bytes: usize,
    retained_capture_bytes: usize,
    raw_peak: f32,
    listening_gain: f32,
    preparation_ms: f64,
    render_ms: f64,
    emission_info: [Option<EmissionInfo>; MAX_FIXTURE_EMISSIONS],
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let output = args.next().map_or_else(
        || std::env::temp_dir().join("lithium-thunder-prepared-r04"),
        PathBuf::from,
    );
    let variant_seed: u64 = args.next().map_or(Ok(29), |value| value.parse())?;
    if args.next().is_some() {
        return Err("usage: thunder_prepared_reference [output-directory] [variant-seed]".into());
    }
    let variant_roll_seed = variant_seed.checked_add(1).ok_or("variant seed overflow")?;
    let variant_tail_seed = variant_seed.checked_add(2).ok_or("variant seed overflow")?;
    let baseline_keys = [
        key(SourceKind::Clap, 42),
        key(SourceKind::Roll, 7),
        key(SourceKind::Roll, 1234),
    ];
    let variant_keys = [
        key(SourceKind::Clap, variant_seed),
        key(SourceKind::Roll, variant_roll_seed),
        key(SourceKind::Roll, variant_tail_seed),
    ];
    let mut requests = Vec::new();
    requests.try_reserve_exact(6)?;
    for source in baseline_keys.into_iter().chain(variant_keys) {
        if !requests.contains(&source) {
            requests.push(source);
        }
    }

    let bank_start = Instant::now();
    let bank = PreparedThunderBank::prepare(SAMPLE_RATE, &requests, BankLimits::default())?;
    let bank_ms = bank_start.elapsed().as_secs_f64() * 1000.0;
    let baseline = near_event(baseline_keys);
    let variant = near_event(variant_keys);
    let cloud = cloud_event(baseline_keys, variant_keys);
    let near_propagation = PropagationConfig {
        sound_speed_m_per_s: 343.0,
        near_distance_m: 154.35,
        max_distance_m: 30_000.0,
        distance_lowpass_hz: None,
        filter_tail_s: 0.35,
    };
    let cloud_propagation = PropagationConfig {
        sound_speed_m_per_s: 343.0,
        near_distance_m: 450.0,
        max_distance_m: 30_000.0,
        distance_lowpass_hz: Some(12_000.0),
        filter_tail_s: 0.35,
    };
    let captures = [
        CaptureDefinition {
            filename: "preserved_b.wav",
            description: "R03 B source keys and arrangement, now prepared and rendered in Rust",
            emissions: &baseline,
            propagation: near_propagation,
            trim_travel_silence: false,
            fixed_frames: Some(BASELINE_FRAMES),
        },
        CaptureDefinition {
            filename: "seed_variant.wav",
            description: "The same event arrangement with three different procedural source seeds",
            emissions: &variant,
            propagation: near_propagation,
            trim_travel_silence: false,
            fixed_frames: Some(BASELINE_FRAMES),
        },
        CaptureDefinition {
            filename: "intracloud.wav",
            description: "Authored cloud-source fixture with geometric arrival spread and distance filtering",
            emissions: &cloud,
            propagation: cloud_propagation,
            trim_travel_silence: true,
            fixed_frames: None,
        },
    ];

    fs::create_dir_all(&output)?;
    let mut report = BufWriter::new(File::create(output.join("report.json"))?);
    write_header(&mut report, &bank, bank_ms, variant_seed)?;
    for (index, definition) in captures.iter().enumerate() {
        let capture = capture(&output, &bank, definition)?;
        write_capture_report(&mut report, definition, &capture)?;
        writeln!(
            report,
            "{}",
            if index + 1 == captures.len() { "" } else { "," }
        )?;
        println!(
            "{}: {} frames, event {} bytes, one capture gain {:.6}, worker {:.3} ms, block render {:.3} ms",
            definition.filename,
            capture.frames,
            capture.retained_event_bytes,
            capture.listening_gain,
            capture.preparation_ms,
            capture.render_ms,
        );
    }
    writeln!(report, "  ]\n}}")?;
    report.flush()?;
    println!(
        "Prepared {} cached sources at {} Hz: {} retained bytes, {:.3} ms on this host",
        bank.source_count(),
        bank.sample_rate_hz(),
        bank.allocated_bytes(),
        bank_ms,
    );
    Ok(())
}

fn key(kind: SourceKind, seed: u64) -> SourceKey {
    SourceKey { kind, seed }
}

fn emission(
    source: SourceKey,
    position_m: [f64; 3],
    emission_time_us: u64,
    gain: f32,
) -> TextureEmission {
    TextureEmission {
        source,
        position_m,
        emission_time_us,
        gain,
    }
}

fn near_event(keys: [SourceKey; 3]) -> [TextureEmission; 3] {
    // A stationary source at this distance has 0.45 s of geometric travel time.
    // Emission offsets preserve the clap/roll arrangement's source identities.
    let position = [0.0, 0.0, 154.35];
    [
        emission(keys[0], position, 0, 1.0),
        emission(keys[1], position, 2_000_000, 0.32),
        emission(keys[2], position, 4_490_000, 0.15),
    ]
}

fn cloud_event(baseline: [SourceKey; 3], variant: [SourceKey; 3]) -> [TextureEmission; 6] {
    // Source locations are authored acoustic clusters, not visual tessellation
    // points or an electrically solved cloud channel. Their common lateral
    // bearing gives constant centre pan while arrival times remain geometric.
    [
        emission(baseline[1], [0.0, 2800.0, 1000.0], 0, 0.65),
        emission(variant[0], [0.0, 3200.0, 1800.0], 100_000, 0.80),
        emission(baseline[2], [0.0, 3600.0, 2600.0], 300_000, 0.55),
        emission(variant[1], [0.0, 4100.0, 1800.0], 700_000, 0.38),
        emission(baseline[0], [0.0, 4500.0, 1500.0], 1_050_000, 0.32),
        emission(variant[2], [0.0, 4900.0, 1000.0], 1_450_000, 0.28),
    ]
}

fn capture(
    output: &Path,
    bank: &PreparedThunderBank,
    definition: &CaptureDefinition<'_>,
) -> Result<CaptureReport, Box<dyn Error>> {
    let start = Instant::now();
    let event = PreparedThunderEvent::prepare(
        bank,
        definition.emissions,
        ListenerPose {
            position_m: [0.0; 3],
            right: [1.0, 0.0, 0.0],
        },
        definition.propagation,
        EventLimits::default(),
    )?;
    let preparation_ms = start.elapsed().as_secs_f64() * 1000.0;
    if event.emission_count() > MAX_FIXTURE_EMISSIONS {
        return Err("capture fixture exceeds its emission budget".into());
    }
    let mut emission_info = [None; MAX_FIXTURE_EMISSIONS];
    for (index, slot) in emission_info
        .iter_mut()
        .take(event.emission_count())
        .enumerate()
    {
        *slot = Some(
            event
                .emission_info(index)
                .ok_or("missing admitted emission metadata")?,
        );
    }
    let earliest = event
        .earliest_arrival_frame()
        .ok_or("capture has no audible event")?;
    let first_frame = if definition.trim_travel_silence {
        earliest.saturating_sub(AUDITION_LEAD_FRAMES)
    } else {
        0
    };
    let end_frame = event.end_frame();
    let supported_frames = end_frame
        .checked_sub(first_frame)
        .ok_or("event support underflow")?;
    let frames = match definition.fixed_frames {
        Some(frames) => frames,
        None => usize::try_from(
            supported_frames
                .checked_add(QUIET_TAIL_FRAMES)
                .ok_or("capture size overflow")?,
        )?,
    };
    if frames > MAX_CAPTURE_FRAMES || (frames as u64) < supported_frames {
        return Err("capture exceeds twenty seconds or truncates event support".into());
    }
    let mut samples = Vec::new();
    samples.try_reserve_exact(frames)?;
    if samples.capacity() > MAX_CAPTURE_FRAMES {
        return Err("capture allocation exceeds its frame budget".into());
    }
    samples.resize(frames, [0.0_f32; 2]);
    let retained_capture_bytes = samples.capacity() * size_of::<[f32; 2]>();
    let render_start = Instant::now();
    let mut next_frame = first_frame;
    for block in samples.chunks_mut(BLOCK_FRAMES) {
        event.render_add(next_frame, block)?;
        next_frame = next_frame
            .checked_add(block.len() as u64)
            .ok_or("frame overflow")?;
    }
    let render_ms = render_start.elapsed().as_secs_f64() * 1000.0;
    if samples.iter().flatten().any(|sample| !sample.is_finite()) {
        return Err("capture contains a non-finite sample".into());
    }
    let raw_peak = samples
        .iter()
        .flatten()
        .copied()
        .map(f32::abs)
        .fold(0.0, f32::max);
    if raw_peak <= 0.0 {
        return Err("capture contains no nonzero samples".into());
    }
    let listening_gain = 0.82 / raw_peak;
    let mut wav = BufWriter::new(File::create(output.join(definition.filename))?);
    audio_capture::write_stereo_pcm24(&mut wav, &samples, SAMPLE_RATE, listening_gain)?;
    wav.flush()?;
    Ok(CaptureReport {
        frames,
        first_frame,
        earliest_arrival_frame: earliest,
        end_frame,
        retained_event_bytes: event.allocated_bytes(),
        retained_capture_bytes,
        raw_peak,
        listening_gain,
        preparation_ms,
        render_ms,
        emission_info,
    })
}

fn write_header(
    out: &mut impl Write,
    bank: &PreparedThunderBank,
    bank_ms: f64,
    variant_seed: u64,
) -> Result<(), Box<dyn Error>> {
    writeln!(out, "{{")?;
    writeln!(out, "  \"model\": \"lithium-thunder-prepared-r04\",")?;
    writeln!(
        out,
        "  \"source_model_revision\": \"{SOURCE_MODEL_REVISION}\","
    )?;
    writeln!(
        out,
        "  \"preferred_source_direction\": \"R03 B, selected by user listening feedback\","
    )?;
    writeln!(out, "  \"upstream_source\": \"Thoralf-M/thunder-synth\",")?;
    writeln!(
        out,
        "  \"upstream_commit\": \"55f605981cdc27d81b5740acc9ada133715eaab5\","
    )?;
    writeln!(out, "  \"upstream_license\": \"Apache-2.0\",")?;
    writeln!(out, "  \"native_source_rate_hz\": 22050,")?;
    writeln!(
        out,
        "  \"native_source_encoding\": \"PCM16-equivalent float\","
    )?;
    writeln!(
        out,
        "  \"resampling_adds_no_original_bandwidth_or_precision\": true,"
    )?;
    writeln!(out, "  \"recorded_audio_used\": false,")?;
    writeln!(out, "  \"agent_listening_assessment_performed\": false,")?;
    writeln!(out, "  \"new_capture_perceptual_acceptance\": \"pending\",")?;
    writeln!(out, "  \"equal_loudness_matched\": false,")?;
    writeln!(out, "  \"calibrated_sound_pressure\": false,")?;
    writeln!(out, "  \"current_engine_audio_adapter\": false,")?;
    writeln!(
        out,
        "  \"timings_are_single_host_observations_not_deadline_claims\": true,"
    )?;
    writeln!(out, "  \"variant_seed\": {variant_seed},")?;
    writeln!(out, "  \"sample_rate_hz\": {SAMPLE_RATE},")?;
    writeln!(out, "  \"channels\": 2,")?;
    writeln!(out, "  \"pcm_bits\": 24,")?;
    writeln!(out, "  \"render_block_frames\": {BLOCK_FRAMES},")?;
    writeln!(out, "  \"listener_position_m\": [0.0, 0.0, 0.0],")?;
    writeln!(out, "  \"listener_right\": [1.0, 0.0, 0.0],")?;
    writeln!(
        out,
        "  \"bank_retained_bytes\": {},",
        bank.allocated_bytes()
    )?;
    writeln!(
        out,
        "  \"bank_preparation_peak_bound_bytes\": {},",
        bank.preparation_peak_bound_bytes()
    )?;
    writeln!(out, "  \"bank_source_count\": {},", bank.source_count())?;
    writeln!(out, "  \"bank_prepare_wall_ms_observed\": {bank_ms},")?;
    writeln!(out, "  \"sources\": [")?;
    let mut first = true;
    for source in bank.source_info() {
        if !first {
            writeln!(out, ",")?;
        }
        first = false;
        write!(
            out,
            "    {{\"kind\": \"{:?}\", \"seed\": {}, \"frames\": {}, \"retained_bytes\": {}, \"synthesis_cumulative_allocated_bytes\": {}, \"stochastic_iterations\": {}}}",
            source.key.kind,
            source.key.seed,
            source.frames,
            source.retained_bytes,
            source.synthesis_allocated_bytes,
            source.stochastic_events,
        )?;
    }
    writeln!(out, "\n  ],")?;
    writeln!(out, "  \"captures\": [")?;
    Ok(())
}

fn write_capture_report(
    out: &mut impl Write,
    definition: &CaptureDefinition<'_>,
    report: &CaptureReport,
) -> Result<(), Box<dyn Error>> {
    writeln!(out, "    {{")?;
    writeln!(out, "      \"file\": \"{}\",", definition.filename)?;
    writeln!(
        out,
        "      \"description\": \"{}\",",
        definition.description
    )?;
    writeln!(out, "      \"frames\": {},", report.frames)?;
    writeln!(
        out,
        "      \"duration_s\": {},",
        report.frames as f64 / f64::from(SAMPLE_RATE)
    )?;
    writeln!(
        out,
        "      \"removed_leading_frames\": {},",
        report.first_frame
    )?;
    writeln!(
        out,
        "      \"physical_earliest_arrival_frame\": {},",
        report.earliest_arrival_frame
    )?;
    writeln!(
        out,
        "      \"physical_event_end_frame\": {},",
        report.end_frame
    )?;
    writeln!(
        out,
        "      \"audition_earliest_arrival_frame\": {},",
        report.earliest_arrival_frame - report.first_frame
    )?;
    writeln!(
        out,
        "      \"audition_event_end_frame\": {},",
        report.end_frame - report.first_frame
    )?;
    writeln!(
        out,
        "      \"event_retained_bytes\": {},",
        report.retained_event_bytes
    )?;
    writeln!(
        out,
        "      \"capture_retained_bytes\": {},",
        report.retained_capture_bytes
    )?;
    writeln!(out, "      \"raw_peak\": {},", report.raw_peak)?;
    writeln!(
        out,
        "      \"constant_listening_gain\": {},",
        report.listening_gain
    )?;
    writeln!(
        out,
        "      \"worker_prepare_ms_observed\": {},",
        report.preparation_ms
    )?;
    writeln!(
        out,
        "      \"block_render_ms_observed\": {},",
        report.render_ms
    )?;
    writeln!(out, "      \"fixed_centre_pan\": true,")?;
    writeln!(
        out,
        "      \"geometric_sources_authored_not_field_solved\": true,"
    )?;
    writeln!(
        out,
        "      \"sound_speed_m_per_s\": {},",
        definition.propagation.sound_speed_m_per_s
    )?;
    writeln!(
        out,
        "      \"near_distance_m\": {},",
        definition.propagation.near_distance_m
    )?;
    let cutoff = definition
        .propagation
        .distance_lowpass_hz
        .map_or_else(|| "null".to_owned(), |value| value.to_string());
    writeln!(out, "      \"distance_lowpass_reference_hz\": {cutoff},")?;
    writeln!(out, "      \"emissions\": [")?;
    for (index, emission) in definition.emissions.iter().enumerate() {
        let info = report.emission_info[index].ok_or("missing capture emission metadata")?;
        write!(
            out,
            "        {{\"kind\": \"{:?}\", \"seed\": {}, \"position_m\": {:?}, \"emission_time_us\": {}, \"gain\": {}, \"distance_m\": {}, \"arrival_frame\": {}, \"end_frame\": {}, \"stereo_gain\": {:?}, \"filtered\": {}}}",
            emission.source.kind,
            emission.source.seed,
            emission.position_m,
            emission.emission_time_us,
            emission.gain,
            info.distance_m,
            info.arrival_frame,
            info.end_frame,
            info.stereo_gain,
            info.filtered,
        )?;
        writeln!(
            out,
            "{}",
            if index + 1 == definition.emissions.len() {
                ""
            } else {
                ","
            }
        )?;
    }
    write!(out, "      ]\n    }}")?;
    Ok(())
}
