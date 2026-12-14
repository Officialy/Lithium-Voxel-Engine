//! Explicit sequential capture through the same accepted owner used by the window.
//! Readback, file allocation and CPU oracle checks are confined to this offline mode.

use crate::{
    Result,
    audio::{AudioHost, StartOutcome},
    event::StormEvent,
    host::{DrawOutcome, StormHost},
    scene::{self, SceneKey, Scenes},
    state::View,
};
use glam::{IVec3, UVec2};
use lithium_render::{
    cm_gpu::{CmHit, CmSurfacePoint, surface_point},
    readback::{read_texture_rgba8, read_texture_u32, write_png},
};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::Arc,
    time::Instant,
};

const RATE: u32 = 48_000;
const FPS: u32 = 60;
const BLOCK: usize = (RATE / FPS) as usize;
const FRAMES: u32 = 14 * FPS;
const SIZE: UVec2 = UVec2::new(320, 240);

pub(super) fn run(
    directory: &Path,
    software: bool,
    event: Arc<StormEvent>,
    scenes: Arc<Scenes>,
) -> Result<()> {
    fs::create_dir_all(directory)?;
    let (device, queue) = device(software)?;
    let audio = AudioHost::manual(Arc::clone(&event.sound), RATE)?;
    let initial = scene::initial(SIZE)?;
    let mut host = StormHost::new(
        &device,
        wgpu::TextureFormat::Rgba8Unorm,
        Arc::clone(&event),
        scenes,
        audio,
        initial,
        SceneKey::default(),
    )?;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("storm capture presentation"),
        size: wgpu::Extent3d {
            width: SIZE.x,
            height: SIZE.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target.create_view(&Default::default());
    if let DrawOutcome::Rejected(error) = host.draw(
        &device,
        &queue,
        Some(&target_view),
        initial,
        SceneKey::default(),
    )? {
        return Err(error);
    }
    let mut starts = vec![start(&mut host)?];
    let mut audio_samples = vec![0.0f32; FRAMES as usize * BLOCK * 2];
    let mut video = BufWriter::new(File::create(directory.join("frames.rgba"))?);
    let mut timeline = BufWriter::new(File::create(directory.join("timeline.csv"))?);
    writeln!(
        timeline,
        "frame,audio_begin,audio_end,strike_id,start_device_frame,exposure_start_us,exposure_end_us,exposure_kind,energy_sum,work,wall,missing,camera_x_q12,camera_y_q12,camera_z_q12,target_known_paths,target_muted_paths,active,completions,rgba_fnv1a64,exposure_begin_frame,exposure_end_frame"
    )?;
    let mut checkpoints = Vec::new();
    let mut cpu_pairs = 0usize;
    let mut render_ms = 0.0;
    let mut readback_ms = 0.0;
    for frame_index in 0..FRAMES {
        if frame_index == 420 {
            starts.push(start(&mut host)?);
        }
        let begin = host.audio.clock().next_device_frame;
        let range = frame_index as usize * BLOCK * 2..(frame_index as usize + 1) * BLOCK * 2;
        host.audio.render_manual(&mut audio_samples[range])?;
        let (view, key) = scripted(initial, frame_index);
        let now = Instant::now();
        let (work, exposure) = match host.draw(&device, &queue, Some(&target_view), view, key)? {
            DrawOutcome::Accepted { work, exposure } => (work, exposure),
            DrawOutcome::Rejected(error) => {
                return Err(format!("script frame {frame_index} rejected: {error}").into());
            }
        };
        render_ms += now.elapsed().as_secs_f64() * 1000.0;
        let now = Instant::now();
        let rgba = read_texture_rgba8(&device, &queue, &target)?;
        readback_ms += now.elapsed().as_secs_f64() * 1000.0;
        video.write_all(&rgba)?;
        let status = host.audio.status();
        let report = host.audio.report();
        let schedule = status
            .schedule
            .ok_or("capture lost shared strike identity")?;
        let interval = exposure.interval_us.unwrap_or([0, 0]);
        let energy: f64 = host
            .energies()
            .iter()
            .map(|value| f64::from(value.value))
            .sum();
        let pose = host.frame.current().pose.ticks;
        writeln!(
            timeline,
            "{frame_index},{begin},{},{},{},{},{},{},{:.12},{work:?},{},{},{},{},{},{},{},{},{},{:016x},{},{}",
            status.clock.next_device_frame,
            schedule.id,
            schedule.start_device_frame,
            interval[0],
            interval[1],
            exposure.kind.as_str(),
            energy,
            key.wall,
            key.missing,
            pose.x,
            pose.y,
            pose.z,
            status.paths.known,
            status.paths.muted,
            status.active,
            report.completions,
            hash(&rgba),
            exposure.start_device_frame,
            exposure.end_device_frame
        )?;
        if [0, 36, 39, 100, 150, 180, 210, 300, 456, 459, 839].contains(&frame_index) {
            let name = format!("frame_{frame_index:04}.png");
            write_png(&directory.join(&name), SIZE, &rgba)?;
            let raw = read_texture_rgba8(&device, &queue, host.frame.color_texture())?;
            if raw != rgba {
                return Err("direct-color presentation changed composite bytes".into());
            }
            let material = read_texture_rgba8(&device, &queue, host.frame.material_texture())?;
            let changed = raw
                .as_chunks::<4>()
                .0
                .iter()
                .zip(material.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            let statuses = read_texture_u32(&device, &queue, host.frame.status_texture())?;
            let pending = statuses
                .iter()
                .filter(|&&value| {
                    (value & lithium_render::cm_gpu::DIAGNOSTIC_STATUS_MASK)
                        == lithium_render::cm_gpu::CmStatus::Pending as u32
                })
                .count();
            checkpoints.push(serde_json::json!({"frame": frame_index, "file": name, "changed_pixels": changed, "pending_pixels": pending,
                "device_end_frame": status.clock.next_device_frame, "exposure_kind": exposure.kind.as_str(), "energy": energy, "composite_equals_presented": true}));
        }
        if [0, 36, 100, 150, 180, 210].contains(&frame_index) {
            cpu_pairs += check_geometry(&device, &queue, &host)?;
        }
        if frame_index % FPS == 0 {
            eprintln!(
                "Capture {} / 14 s · {:?} · {} muted paths",
                frame_index / FPS,
                work,
                status.paths.muted
            );
        }
    }
    video.flush()?;
    timeline.flush()?;
    host.poll()?;
    let audio = host.audio.report();
    if audio.starts != 2
        || audio.completions != 2
        || audio.reserved_events != 0
        || audio.voice_bytes != audio.voice_baseline_bytes
    {
        return Err(format!("capture did not retire two events cleanly: {audio:?}").into());
    }
    if audio.unavailable_queries == 0 {
        return Err("script failed to exercise explicit unavailable-path muting".into());
    }
    let peak = audio_samples
        .iter()
        .fold(0.0f32, |p, sample| p.max(sample.abs()));
    if !peak.is_finite() || peak <= 0.0 || peak >= lithium_audio::mixer::limiter::CEILING {
        return Err("capture is silent, nonfinite or limiter-clipped".into());
    }
    let gain = 0.82 / peak;
    write_audio(
        &directory.join("Lithium_Storm_Viewer_R07.wav"),
        &audio_samples,
        gain,
    )?;
    fs::write(directory.join("channel.csv"), &event.graph_csv)?;
    let work = host.frame.counts();
    let first_nonzero = audio_samples
        .as_chunks::<2>()
        .0
        .iter()
        .position(|frame| frame.iter().any(|sample| *sample != 0.0));
    let audio_report = serde_json::json!({"starts": audio.starts, "completions": audio.completions, "path_updates": audio.path_updates,
        "path_queries": audio.path_queries, "tree_probes": audio.tree_probes, "unavailable_queries": audio.unavailable_queries,
        "motion_updates": audio.motion_updates, "backpressure_retries": audio.backpressure_retries, "manual_frames": audio.manual_frames,
        "cache_hits": audio.cache_hits, "cache_misses": audio.cache_misses, "cache_bytes": audio.cache_bytes,
        "voice_baseline_bytes": audio.voice_baseline_bytes, "voice_bytes": audio.voice_bytes, "reserved_events": host.audio.budget().reserved_events,
        "last_completion": host.audio.status().completion.map(|completion| format!("{:?}", completion.reason))});
    let event_report = serde_json::json!({"pulse_onsets_us": event.pulse_onsets_us,
        "physical_edges": event.visual.edge_count(), "branch_points": event.branch_points,
        "visual_segments": event.visual.segments().len(), "growth_ms": event.growth_ms,
        "exposure_bank_bytes": event.exposure.allocated_bytes(), "exposure_bin_us": crate::exposure::BIN_US,
        "skipped_device_frames": host.skipped_frames(), "starts": starts});
    let visual_report = serde_json::json!({"checked_cpu_gpu_ray_point_pairs": cpu_pairs,
        "render_submission_ms": render_ms, "explicit_readback_ms": readback_ms,
        "replacements": work.replacements, "traces": work.traces, "exposures": work.exposures,
        "presents": work.presents, "submissions": work.submissions, "rejections": work.rejections});
    let report = serde_json::json!({
        "model": "lithium-storm-viewer-r07", "size": [SIZE.x, SIZE.y], "fps": FPS, "video_frames": FRAMES,
        "sample_rate_hz": RATE, "audio_frames": audio_samples.len()/2, "pcm_bits": 24, "export_gain": gain, "raw_peak": peak,
        "first_raw_nonzero_frame": first_nonzero, "shared_runtime_owner": true, "real_kira_mixer": true,
        "hardware_audio_device": false, "software_adapter_required": software, "measured_DAC_latency": false,
        "agent_listening_assessment_performed": false,
        "source_revision": "thunder-synth-55f6059-bounded-v1-pcm16", "event": event_report,
        "work": visual_report, "audio": audio_report,
        "checkpoints": checkpoints,
        "script": "first strike at 0.5 s; camera moves 1–2.5 s; wall 2.5–5 s; missing geometry 3–3.5 s; reset camera/scene 5 s; replay requested 7 s",
    });
    fs::write(
        directory.join("report.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    eprintln!(
        "Captured {} frames from one owner; {} exact ray/point checks, two retired strikes, output {}",
        FRAMES,
        cpu_pairs,
        directory.display()
    );
    Ok(())
}

fn start(host: &mut StormHost) -> Result<serde_json::Value> {
    match host.trigger()? {
        StartOutcome::Started(schedule) => Ok(
            serde_json::json!({"id": schedule.id, "simulation_us": schedule.start_simulation_us,
            "device_frame": schedule.start_device_frame, "sample_rate_hz": schedule.sample_rate_hz, "rate_revision": schedule.rate_revision}),
        ),
        outcome => Err(format!("scripted strike refused: {outcome:?}").into()),
    }
}

fn scripted(initial: View, frame: u32) -> (View, SceneKey) {
    let mut view = initial;
    if (60..300).contains(&frame) {
        view.range_cm = 650.0;
        let step = frame.saturating_sub(60).min(89) as i32;
        view.pose.ticks += IVec3::new(step * 4096 * 3 / 2, 0, step * 4096 / 3);
        view.pose.lens.yaw += step as f32 * 0.0005;
    }
    (
        view,
        SceneKey {
            wall: (150..300).contains(&frame),
            missing: (180..210).contains(&frame),
        },
    )
}

fn check_geometry(device: &wgpu::Device, queue: &wgpu::Queue, host: &StormHost) -> Result<usize> {
    let frame = &host.frame;
    let rays = frame.rays();
    let hits: Vec<CmHit> = crate::cm_capture::hits(device, queue, frame.hits_buffer(), rays.len())?;
    let points: Vec<CmSurfacePoint> =
        crate::cm_capture::records(device, queue, frame.points_buffer(), rays.len())?;
    for (i, (&ray, &hit)) in rays.iter().zip(&hits).enumerate() {
        crate::cm_compare::compare(
            frame.snapshot(),
            frame.current().window,
            ray,
            &ray.to_exact(frame.current().window)?,
            hit,
        )?;
        if points[i] != surface_point(ray, hit) {
            return Err(format!("surface point mismatch at pixel {i}").into());
        }
    }
    if frame.receipt().is_none() {
        return Err("accepted capture has no trace receipt".into());
    }
    Ok(rays.len())
}

fn write_audio(path: &Path, samples: &[f32], gain: f32) -> Result<()> {
    let mut wav = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for sample in samples {
        let value = (f64::from(*sample) * f64::from(gain) * 8_388_607.0).round();
        if !value.is_finite() || !(-8_388_608.0..=8_388_607.0).contains(&value) {
            return Err("PCM24 export would clip".into());
        }
        wav.write_sample(value as i32)?;
    }
    wav.finalize()?;
    Ok(())
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn device(software: bool) -> Result<(wgpu::Device, wgpu::Queue)> {
    if software {
        return crate::cm_software::software_device(wgpu::Features::SHADER_INT64);
    }
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
    eprintln!("Capture adapter: {:?}", adapter.get_info());
    Ok(pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("storm capture"),
            required_features: adapter.features() & wgpu::Features::SHADER_INT64,
            ..Default::default()
        },
    ))?)
}
