//! Machine-readable evidence and geometry diagnostics for the generated capture.

use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use lithium_atmosphere::lightning::graph::{ChannelGraph, LeaderPolarity};
use lithium_atmosphere::lightning::thunder::mapping::MappedThunder;
use lithium_atmosphere::lightning::thunder::prepared::{
    PreparedThunderBank, PropagationConfig, SOURCE_MODEL_REVISION, SourceKind,
};

use super::{MappedCapture, Validation, render, scene};

pub(super) struct Report<'a> {
    pub scene: &'a scene::Scene,
    pub seed: u64,
    pub onset_us: u64,
    pub bank: &'a PreparedThunderBank,
    pub bank_ms: f64,
    pub propagation: PropagationConfig,
    pub captures: &'a [MappedCapture],
    pub validation: &'a Validation,
    pub export_gain: f32,
}

pub(super) fn write(path: &Path, report: Report<'_>) -> Result<(), Box<dyn Error>> {
    let mut out = BufWriter::new(File::create(path)?);
    let graph = report.scene.growth.graph();
    let config = report.captures[0].mapping.config();
    writeln!(out, "{{")?;
    writeln!(out, "  \"model\": \"lithium-thunder-graph-r05\",")?;
    writeln!(
        out,
        "  \"source_model_revision\": \"{SOURCE_MODEL_REVISION}\","
    )?;
    writeln!(out, "  \"seed\": {},", report.seed)?;
    writeln!(out, "  \"sample_rate_hz\": {},", render::SAMPLE_RATE)?;
    writeln!(out, "  \"channels\": 2,\n  \"pcm_bits\": 24,")?;
    writeln!(out, "  \"native_source_rate_hz\": 22050,")?;
    writeln!(
        out,
        "  \"native_source_encoding\": \"PCM16-equivalent float\","
    )?;
    writeln!(out, "  \"recorded_audio_used\": false,")?;
    writeln!(out, "  \"calibrated_sound_pressure\": false,")?;
    writeln!(out, "  \"shared_export_gain\": {},", report.export_gain)?;
    writeln!(out, "  \"agent_listening_assessment_performed\": false,")?;
    writeln!(out, "  \"active_engine_audio_adapter\": false,")?;
    writeln!(
        out,
        "  \"asynchronous_publication_or_device_execution\": false,"
    )?;
    writeln!(out, "  \"gpu_used\": false,")?;
    writeln!(
        out,
        "  \"timings_are_single_host_observations_not_deadline_claims\": true,"
    )?;
    writeln!(
        out,
        "  \"simulation_epoch_us\": {},",
        render::SIMULATION_EPOCH_US
    )?;
    writeln!(
        out,
        "  \"device_epoch_frame\": {},",
        render::DEVICE_EPOCH_FRAME
    )?;
    writeln!(
        out,
        "  \"event_simulation_time_us\": {},",
        render::EVENT_SIMULATION_US
    )?;
    writeln!(
        out,
        "  \"event_start_device_frame\": {},",
        render::DEVICE_EPOCH_FRAME + 48_001
    )?;
    writeln!(
        out,
        "  \"callback_partition_frames\": [{}, 1024],",
        render::BLOCK_FRAMES
    )?;
    writeln!(out, "  \"graph\": {{")?;
    writeln!(out, "    \"nodes\": {},", graph.nodes().len())?;
    writeln!(out, "    \"edges\": {},", graph.nodes().len() - 1)?;
    writeln!(
        out,
        "    \"branch_points\": {},",
        report.scene.branch_points
    )?;
    writeln!(out, "    \"anchor_cm\": {:?},", graph.anchor_cm())?;
    writeln!(out, "    \"grid_side\": {},", scene::SIDE)?;
    writeln!(out, "    \"grid_spacing_m\": {},", scene::SPACING_M)?;
    writeln!(out, "    \"stop\": \"{:?}\",", report.scene.stop)?;
    writeln!(
        out,
        "    \"field_converged\": {},",
        report.scene.field.converged
    )?;
    writeln!(
        out,
        "    \"field_residual_v\": {},",
        report.scene.field.residual_v
    )?;
    writeln!(
        out,
        "    \"field_report_nodes\": {},",
        report
            .scene
            .growth
            .last_solve_node_count()
            .ok_or("missing final field node count")?
    )?;
    writeln!(
        out,
        "    \"latest_birth_us\": {},",
        report.scene.latest_birth_us
    )?;
    writeln!(
        out,
        "    \"growth_allocated_bytes\": {},",
        report.scene.growth.allocated_bytes()
    )?;
    writeln!(
        out,
        "    \"growth_wall_ms_observed\": {},",
        report.scene.elapsed_ms
    )?;
    writeln!(out, "    \"charge_field_authored\": true,")?;
    writeln!(out, "    \"channel_positions_field_grown\": true,")?;
    writeln!(out, "    \"voxel_attachment_validated\": false\n  }},")?;
    writeln!(out, "  \"mapping\": {{")?;
    writeln!(out, "    \"cell_size_m\": {},", config.cell_size_m)?;
    writeln!(
        out,
        "    \"max_edge_length_m\": {},",
        config.max_edge_length_m
    )?;
    writeln!(out, "    \"clap_distance_m\": {},", config.clap_distance_m)?;
    writeln!(
        out,
        "    \"reference_heating_a2_s_m\": {},",
        config.reference_heating_a2_s_m
    )?;
    writeln!(out, "    \"pressure_scale\": {},", config.pressure_scale)?;
    writeln!(
        out,
        "    \"max_total_pressure_gain\": {},",
        config.max_total_pressure_gain
    )?;
    writeln!(out, "    \"seed\": {},", config.seed)?;
    writeln!(out, "    \"max_nodes\": {},", scene::MAX_NODES)?;
    writeln!(
        out,
        "    \"max_pulses\": 1,\n    \"max_regions\": 32,\n    \"max_edge_visits\": 4096,\n    \"max_bytes\": 1048576, "
    )?;
    writeln!(out, "    \"pulse_origin_node\": 0,\n    \"pulse_id\": 1,")?;
    writeln!(out, "    \"pulse_onset_time_us\": {},", report.onset_us)?;
    writeln!(
        out,
        "    \"pulse_rise_time_s\": 0.000002,\n    \"pulse_decay_time_s\": 0.00005,\n    \"pulse_exponent\": 3,"
    )?;
    writeln!(
        out,
        "    \"pulse_front_speed_m_per_s\": 100000000,\n    \"attenuation_length_m\": 1500,\n    \"integration_duration_s\": 0.02,\n    \"initial_current_share\": 1\n  }},"
    )?;
    writeln!(
        out,
        "  \"propagation\": {{\"sound_speed_m_per_s\": {}, \"near_distance_m\": {}, \"max_distance_m\": {}, \"lowpass_reference_hz\": {}, \"filter_tail_s\": {}}},",
        report.propagation.sound_speed_m_per_s,
        report.propagation.near_distance_m,
        report.propagation.max_distance_m,
        report
            .propagation
            .distance_lowpass_hz
            .ok_or("fixture filter unexpectedly disabled")?,
        report.propagation.filter_tail_s
    )?;
    writeln!(
        out,
        "  \"bank\": {{\"source_count\": {}, \"retained_bytes\": {}, \"preparation_peak_bound_bytes\": {}, \"prepare_wall_ms_observed\": {}}},",
        report.bank.source_count(),
        report.bank.allocated_bytes(),
        report.bank.preparation_peak_bound_bytes(),
        report.bank_ms
    )?;
    writeln!(out, "  \"validation\": {{")?;
    writeln!(
        out,
        "    \"zero_current_is_empty\": {},",
        report.validation.zero_current_is_empty
    )?;
    writeln!(
        out,
        "    \"half_to_full_heating_ratio\": {},",
        report.validation.full_to_half_heat_ratio
    )?;
    writeln!(
        out,
        "    \"half_current_max_raw_sample_error\": {},",
        report.validation.half_current_max_sample_error
    )?;
    writeln!(out, "    \"visual_detail_depths\": [0, 5],")?;
    writeln!(
        out,
        "    \"visual_detail_segment_counts\": {:?},",
        report.validation.visual_detail_segment_counts
    )?;
    writeln!(
        out,
        "    \"visual_detail_mapping_identical\": {}\n  }},",
        report.validation.visual_detail_mapping_identical
    )?;
    writeln!(out, "  \"captures\": [")?;
    for (index, capture) in report.captures.iter().enumerate() {
        write_capture(&mut out, capture)?;
        writeln!(
            out,
            "{}",
            if index + 1 == report.captures.len() {
                ""
            } else {
                ","
            }
        )?;
    }
    writeln!(out, "  ]\n}}")?;
    Ok(out.flush()?)
}

fn write_capture(out: &mut impl Write, capture: &MappedCapture) -> Result<(), Box<dyn Error>> {
    let audio = &capture.audio;
    let first = audio.audition_first_device_frame();
    let earliest = audio
        .event_info
        .first_arrival_frame
        .ok_or("missing audible arrival")?;
    writeln!(out, "    {{")?;
    writeln!(out, "      \"file\": \"{}\",", capture.filename)?;
    writeln!(out, "      \"description\": \"{}\",", capture.description)?;
    writeln!(out, "      \"peak_current_a\": {},", capture.peak_current_a)?;
    writeln!(out, "      \"frames\": {},", audio.audible_samples().len())?;
    writeln!(
        out,
        "      \"rendered_frames_including_travel_silence\": {},",
        audio.samples.len()
    )?;
    writeln!(
        out,
        "      \"removed_leading_frames\": {},",
        audio.removed_leading_frames
    )?;
    writeln!(out, "      \"audition_first_device_frame\": {first},")?;
    writeln!(
        out,
        "      \"event_start_device_frame\": {},",
        audio.event_info.start_frame
    )?;
    writeln!(out, "      \"first_arrival_device_frame\": {earliest},")?;
    writeln!(
        out,
        "      \"event_end_device_frame\": {},",
        audio.event_info.end_frame
    )?;
    writeln!(
        out,
        "      \"audition_earliest_arrival_frame\": {},",
        earliest - first
    )?;
    writeln!(
        out,
        "      \"audition_event_end_frame\": {},",
        audio.event_info.end_frame - first
    )?;
    writeln!(
        out,
        "      \"listener_position_m\": {:?},",
        capture.listener.position_m
    )?;
    writeln!(
        out,
        "      \"listener_right\": {:?},",
        capture.listener.right
    )?;
    writeln!(out, "      \"source_directions_fixed\": true,")?;
    writeln!(
        out,
        "      \"mapping_retained_bytes\": {},",
        capture.mapping.allocated_bytes()
    )?;
    writeln!(
        out,
        "      \"mapping_preparation_peak_bound_bytes\": {},",
        capture.mapping.preparation_peak_bound_bytes()
    )?;
    writeln!(
        out,
        "      \"mapping_edge_visits\": {},",
        capture.mapping.edge_visits()
    )?;
    writeln!(
        out,
        "      \"heating_proxy_a2_s_m\": {},",
        capture.mapping.total_heating_proxy_a2_s_m()
    )?;
    writeln!(
        out,
        "      \"source_count\": {},",
        capture.mapping.emissions().len()
    )?;
    writeln!(
        out,
        "      \"event_retained_bytes\": {},",
        audio.retained_event_bytes
    )?;
    writeln!(
        out,
        "      \"capture_retained_bytes\": {},",
        audio.retained_capture_bytes
    )?;
    writeln!(
        out,
        "      \"timeline_empty_bytes\": {},",
        audio.playback_empty_bytes
    )?;
    writeln!(
        out,
        "      \"timeline_retained_bytes_before_reclaim\": {},",
        audio.playback_retained_bytes
    )?;
    writeln!(
        out,
        "      \"timeline_bytes_after_reclaim\": {},",
        audio.playback_after_reclaim_bytes
    )?;
    writeln!(
        out,
        "      \"completed_retained_events_before_reclaim\": {},",
        audio.completed_counts.completed
    )?;
    writeln!(
        out,
        "      \"retained_events_after_reclaim\": {},",
        audio.reclaimed_counts.pending
            + audio.reclaimed_counts.active
            + audio.reclaimed_counts.completed
    )?;
    writeln!(
        out,
        "      \"callback_partitions_byte_identical\": {},",
        capture.partition_identical
    )?;
    writeln!(out, "      \"raw_peak\": {},", audio.raw_peak)?;
    writeln!(
        out,
        "      \"mapping_wall_ms_observed\": {},",
        capture.mapping_ms
    )?;
    writeln!(
        out,
        "      \"event_and_timeline_prepare_wall_ms_observed\": {},",
        audio.preparation_ms
    )?;
    writeln!(
        out,
        "      \"callback_render_wall_ms_observed\": {},",
        audio.render_ms
    )?;
    writeln!(out, "      \"regions\": [")?;
    for (index, (region, emission)) in capture
        .mapping
        .regions()
        .iter()
        .zip(&audio.emissions)
        .enumerate()
    {
        write!(
            out,
            "        {{\"pulse_id\": {}, \"cell\": {:?}, \"position_m\": {:?}, \"mean_arclength_m\": {}, \"emission_time_us\": {}, \"heating_proxy_a2_s_m\": {}, \"edge_count\": {}, \"bounds_min_m\": {:?}, \"bounds_max_m\": {:?}, \"max_edge_length_m\": {}, \"source_kind\": \"{:?}\", \"source_seed\": {}, \"gain\": {}, \"listener_distance_m\": {}, \"event_relative_arrival_frame\": {}, \"event_relative_end_frame\": {}, \"stereo_gain\": {:?}, \"filtered\": {}}}",
            region.pulse_id,
            region.cell,
            region.position_m,
            region.mean_arclength_m,
            region.emission_time_us,
            region.heating_proxy_a2_s_m,
            region.edge_count,
            region.bounds_min_m,
            region.bounds_max_m,
            region.max_edge_length_m,
            region.source.kind,
            region.source.seed,
            region.gain,
            emission.distance_m,
            emission.arrival_frame,
            emission.end_frame,
            emission.stereo_gain,
            emission.filtered
        )?;
        writeln!(
            out,
            "{}",
            if index + 1 == audio.emissions.len() {
                ""
            } else {
                ","
            }
        )?;
    }
    write!(out, "      ]\n    }}")?;
    Ok(())
}

pub(super) fn write_regions(path: &Path, capture: &MappedCapture) -> Result<(), Box<dyn Error>> {
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(
        out,
        "pulse_id,cell_x,cell_y,cell_z,x_m,y_m,z_m,mean_arclength_m,emission_time_us,heating_proxy_a2_s_m,edge_count,max_edge_length_m,kind,seed,gain,listener_distance_m,event_relative_arrival_frame,event_relative_end_frame,device_arrival_frame,device_end_frame,left_gain,right_gain,filtered"
    )?;
    for (r, propagation) in capture
        .mapping
        .regions()
        .iter()
        .zip(&capture.audio.emissions)
    {
        let device_arrival = capture
            .audio
            .event_info
            .start_frame
            .checked_add(propagation.arrival_frame)
            .ok_or("CSV arrival overflow")?;
        let device_end = capture
            .audio
            .event_info
            .start_frame
            .checked_add(propagation.end_frame)
            .ok_or("CSV end overflow")?;
        writeln!(
            out,
            "{},{},{},{},{:.17},{:.17},{:.17},{:.17},{},{:.17},{},{:.17},{:?},{},{:.9},{:.17},{},{},{},{},{:.9},{:.9},{}",
            r.pulse_id,
            r.cell[0],
            r.cell[1],
            r.cell[2],
            r.position_m[0],
            r.position_m[1],
            r.position_m[2],
            r.mean_arclength_m,
            r.emission_time_us,
            r.heating_proxy_a2_s_m,
            r.edge_count,
            r.max_edge_length_m,
            r.source.kind,
            r.source.seed,
            r.gain,
            propagation.distance_m,
            propagation.arrival_frame,
            propagation.end_frame,
            device_arrival,
            device_end,
            propagation.stereo_gain[0],
            propagation.stereo_gain[1],
            propagation.filtered,
        )?;
    }
    Ok(out.flush()?)
}

pub(super) fn write_svg(
    path: &Path,
    graph: &ChannelGraph,
    mapped: &MappedThunder,
    seed: u64,
) -> Result<(), Box<dyn Error>> {
    let mut out = BufWriter::new(File::create(path)?);
    let nodes = graph.nodes().len();
    let sources = mapped.regions().len();
    writeln!(
        out,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900" viewBox="0 0 1200 900">
<rect width="1200" height="900" fill="#07131f"/>
<g font-family="sans-serif" fill="#e5effb">
<text x="60" y="62" font-size="28">Lithium · field-grown lightning and thunder sources</text>
<text x="60" y="96" font-size="17" fill="#96aabe">Seed {seed} · {nodes} physical nodes · {sources} acoustic regions · fixed 3D projection</text>
<text x="60" y="812" font-size="17" fill="#91cfff">Positive leader</text>
<text x="250" y="812" font-size="17" fill="#e4aaff">Negative leader</text>
<text x="480" y="812" font-size="17" fill="#ffc66b">Clap source</text>
<text x="660" y="812" font-size="17" fill="#70e0b0">Roll source</text>
<text x="60" y="852" font-size="15" fill="#96aabe">Markers show heating-weighted physical regions; marker size follows gain. No rendered clouds or voxel attachment.</text>
</g>"##
    )?;
    let project = |p: [f64; 3]| {
        [
            600.0 + 0.88 * (p[0] + 0.3 * p[2]),
            745.0 - 0.78 * (p[1] - 300.0) + 0.12 * p[2],
        ]
    };
    writeln!(
        out,
        r##"<g fill="none" stroke-width="1.5" stroke-linecap="round" opacity="0.65">"##
    )?;
    for node in graph.nodes() {
        if let Some(parent) = node.parent {
            let a = project(graph.node(parent)?.position_m);
            let b = project(node.position_m);
            let color = if node.polarity == Some(LeaderPolarity::Positive) {
                "#91cfff"
            } else {
                "#e4aaff"
            };
            writeln!(
                out,
                r##"<path d="M {:.5} {:.5} L {:.5} {:.5}" stroke="{color}"/>"##,
                a[0], a[1], b[0], b[1]
            )?;
        }
    }
    writeln!(out, "</g>")?;
    for (index, region) in mapped.regions().iter().enumerate() {
        let p = project(region.position_m);
        let color = match region.source.kind {
            SourceKind::Clap => "#ffc66b",
            SourceKind::Roll => "#70e0b0",
        };
        let radius = 4.0 + 13.0 * f64::from(region.gain).sqrt();
        writeln!(
            out,
            r##"<circle cx="{:.5}" cy="{:.5}" r="{radius:.3}" fill="{color}" fill-opacity="0.82" stroke="#ffffff" stroke-width="1"/><text x="{:.5}" y="{:.5}" font-family="sans-serif" font-size="13" fill="#ffffff">{index}</text>"##,
            p[0],
            p[1],
            p[0] + radius + 4.0,
            p[1] + 4.0
        )?;
    }
    writeln!(out, "</svg>")?;
    Ok(out.flush()?)
}
