//! Bounded publication, worker path queries and the actual offline Kira backend.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use lithium_atmosphere::lightning::thunder::mapping::MappedThunder;
use lithium_atmosphere::lightning::thunder::motion::{
    MotionDescription, MotionUpdate, PathTransfer,
};
use lithium_atmosphere::lightning::thunder::playback::DeviceClockEpoch;
use lithium_atmosphere::lightning::thunder::prepared::{
    EventLimits, ListenerPose, PreparedThunderBank, PropagationConfig,
};
use lithium_audio::cm_acoustics::{
    CmAcousticBudget, CmAcousticCache, CmAcousticCacheLimits, CmAcousticPoint, CmAcousticQuery,
    CmAcousticTable,
};
use lithium_audio::mixer::{AudioBackend, CaptureBackend, Volumes};
use lithium_audio::thunder::{
    self, CompletionReason, ThunderControl, ThunderVoice, ThunderVoiceLimits,
};
use lithium_core::cm_tree::TreeSnapshot;

use super::{RATE, Result};

struct PathRow {
    device_frame: u64,
    component: usize,
    listener: [f64; 3],
    pressure_gain: f32,
    lowpass_hz: Option<f64>,
    probes: usize,
    revision: u64,
    cache_hit: bool,
}

pub(super) struct Capture {
    pub name: &'static str,
    samples: Vec<f32>,
    pub render_ms: f64,
    pub path_queries: usize,
    path_probes: usize,
    path_worker_ms: f64,
    motion_updates: usize,
    earliest_arrival: u64,
    pub completion: CompletionReason,
    before_bytes: usize,
    after_bytes: usize,
    rows: Vec<PathRow>,
    cache: CmAcousticCache,
    callback_times_us: Vec<f64>,
}

pub(super) fn capture(
    name: &'static str,
    bank: Arc<PreparedThunderBank>,
    mapping: &MappedThunder,
    geometry: Option<(&TreeSnapshot, &CmAcousticTable)>,
    moving: bool,
    distant: bool,
) -> Result<Capture> {
    let epoch = DeviceClockEpoch::new(0, 0, RATE)?;
    let (mut control, voice) = ThunderVoice::new(
        bank,
        epoch,
        ThunderVoiceLimits {
            max_events: 1,
            max_commands: 8,
            max_bytes: 16 << 20,
            max_block_frames: 256,
        },
    )?;
    let after_bytes = control.budget().total_bytes();
    let config = PropagationConfig {
        near_distance_m: if distant { 200.0 } else { 1.5 },
        distance_lowpass_hz: None,
        ..PropagationConfig::default()
    };
    control.prepare_moving(
        1,
        0,
        mapping.emissions(),
        listener(0, moving, distant),
        config,
        EventLimits {
            max_emissions: 64,
            max_bytes: 8 << 20,
        },
    )?;
    let event = control.staged_event(1).ok_or("prepared event missing")?;
    let earliest_arrival = event
        .earliest_arrival_frame()
        .ok_or("event has no audible source")?;
    let description = MotionDescription::from_event(event)?;
    let before_bytes = control.budget().total_bytes();
    let mut capture = Capture {
        name,
        samples: vec![0.0; RATE as usize * if distant { 8 } else { 6 } * 2],
        render_ms: 0.0,
        path_queries: 0,
        path_probes: 0,
        path_worker_ms: 0.0,
        motion_updates: 0,
        earliest_arrival,
        completion: CompletionReason::RenderRejected,
        before_bytes,
        after_bytes,
        rows: Vec::new(),
        cache: CmAcousticCache::new(CmAcousticCacheLimits::default())?,
        callback_times_us: Vec::with_capacity(
            (RATE as usize * if distant { 8 } else { 6 }).div_ceil(256),
        ),
    };
    let query = geometry
        .map(|(snapshot, table)| CmAcousticQuery::new(0x0053_544f_524d, snapshot, table))
        .transpose()?;
    update(
        &mut control,
        &description,
        mapping,
        &query,
        0,
        listener(0, moving, distant),
        config,
        &mut capture,
    )?;
    control.publish(1)?;
    let mut mixer = CaptureBackend::capture(RATE, 1.0)?;
    mixer.set_volumes(&Volumes {
        master_db: 0.0,
        ambience_db: 0.0,
        events_db: 0.0,
    });
    thunder::install(&mut mixer, voice)?;
    let mut next_update = u64::from(RATE / 20);
    let mut completion = None;
    let mut first_frame = 0;
    // Move the output owner away from the report while worker updates append
    // diagnostic rows. This is capture setup, outside the audio callback.
    let mut samples = std::mem::take(&mut capture.samples);
    for out in samples.chunks_mut(512) {
        if moving && completion.is_none() && first_frame >= next_update {
            update(
                &mut control,
                &description,
                mapping,
                &query,
                first_frame,
                listener(first_frame, moving, distant),
                config,
                &mut capture,
            )?;
            next_update += u64::from(RATE / 20);
        }
        let start = Instant::now();
        mixer.output().render_into(out);
        let elapsed_us = start.elapsed().as_secs_f64() * 1.0e6;
        capture.render_ms += elapsed_us / 1000.0;
        capture.callback_times_us.push(elapsed_us);
        first_frame += (out.len() / 2) as u64;
        if control.status().next_device_frame != first_frame {
            return Err("Kira capture and thunder device cursors disagree".into());
        }
        while let Some(returned) = control.poll_completion() {
            if completion.replace(returned.reason).is_some() {
                return Err("event returned twice".into());
            }
        }
    }
    capture.samples = samples;
    capture.completion = completion.ok_or("complete event support exceeded capture interval")?;
    if capture.completion != CompletionReason::Finished
        || control.budget().reserved_events != 0
        || control.budget().total_bytes() != after_bytes
    {
        return Err("event did not finish and reclaim its complete owner budget".into());
    }
    if capture.samples.iter().any(|sample| !sample.is_finite()) {
        return Err("nonfinite PCM reached capture".into());
    }
    Ok(capture)
}

// One explicit bounded worker update: source count<=64 and finite query budget.
#[allow(clippy::too_many_arguments)]
fn update(
    control: &mut ThunderControl,
    description: &MotionDescription,
    mapping: &MappedThunder,
    query: &Option<CmAcousticQuery<'_>>,
    frame: u64,
    listener: ListenerPose,
    config: PropagationConfig,
    capture: &mut Capture,
) -> Result<()> {
    let started = Instant::now();
    let mut transfers = [PathTransfer::default(); 64];
    if let Some(query) = query {
        let mut budget = CmAcousticBudget::new(mapping.emissions().len(), 64 * 4096, 4096)?;
        let origin = CmAcousticPoint::from_local_metres(mapping.anchor_cm(), listener.position_m)?;
        for (index, emission) in mapping.emissions().iter().enumerate() {
            let source =
                CmAcousticPoint::from_local_metres(mapping.anchor_cm(), emission.position_m)?;
            // Unknown or exhausted paths fail this acceptance fixture; they are
            // never silently substituted with unoccluded sound.
            let cached = capture.cache.trace(query, origin, source, &mut budget)?;
            let path = cached.path;
            transfers[index] = path.transfer;
            capture.rows.push(PathRow {
                device_frame: frame,
                component: index,
                listener: listener.position_m,
                pressure_gain: path.transfer.pressure_gain,
                lowpass_hz: path.transfer.lowpass_hz,
                probes: path.tree_probes,
                revision: path.identity.snapshot_revision,
                cache_hit: cached.cache_hit,
            });
        }
        capture.path_queries += budget.paths_used();
        capture.path_probes += budget.probes_charged();
    }
    let filtered = PropagationConfig {
        distance_lowpass_hz: Some(12_000.0),
        ..config
    };
    let target = MotionUpdate::prepare_description(
        description,
        mapping.emissions(),
        listener,
        filtered,
        &transfers[..mapping.emissions().len()],
        RATE / 20,
    )?;
    control.update_motion(1, target)?;
    capture.motion_updates += 1;
    capture.path_worker_ms += started.elapsed().as_secs_f64() * 1000.0;
    Ok(())
}

fn listener(frame: u64, moving: bool, distant: bool) -> ListenerPose {
    if distant {
        return ListenerPose {
            position_m: [100.0, 2.0, 500.0],
            right: [1.0, 0.0, 0.0],
        };
    }
    let phase = (frame as f64 / f64::from(RATE) / 4.5).clamp(0.0, 1.0);
    let x = if moving {
        -3.8 + 7.6 * (phase * phase * (3.0 - 2.0 * phase))
    } else {
        -3.8
    };
    // Keep facing the centre as the listener walks. No free-running pan LFO.
    let forward = [-x, 0.0, 3.8];
    let length = f64::hypot(forward[0], forward[2]);
    ListenerPose {
        position_m: [x, 2.8, -3.8],
        right: [-forward[2] / length, 0.0, forward[0] / length],
    }
}

impl Capture {
    pub fn peak(&self) -> f32 {
        self.samples
            .iter()
            .map(|sample| sample.abs())
            .fold(0.0, f32::max)
    }

    pub fn write_wav(&self, folder: &Path, gain: f32) -> Result<()> {
        let mut writer = hound::WavWriter::create(
            folder.join(self.name),
            hound::WavSpec {
                channels: 2,
                sample_rate: RATE,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for &sample in &self.samples {
            let value = f64::from(sample) * f64::from(gain);
            if !(-1.0..1.0).contains(&value) {
                return Err("shared export gain would clip".into());
            }
            writer.write_sample((value * 8_388_607.0).round() as i32)?;
        }
        writer.finalize()?;
        Ok(())
    }

    pub fn write_paths(&self, folder: &Path) -> Result<()> {
        let mut writer = BufWriter::new(File::create(
            folder.join(self.name.replace(".wav", "_paths.csv")),
        )?);
        writeln!(
            writer,
            "device_frame,component,listener_x_m,listener_y_m,listener_z_m,material_pressure_gain,material_lowpass_hz,original_trace_probes,snapshot_revision,cache_hit"
        )?;
        for row in &self.rows {
            writeln!(
                writer,
                "{},{},{:.9},{:.9},{:.9},{:.9},{},{},{},{}",
                row.device_frame,
                row.component,
                row.listener[0],
                row.listener[1],
                row.listener[2],
                row.pressure_gain,
                row.lowpass_hz
                    .map_or(String::new(), |hz| format!("{hz:.9}")),
                row.probes,
                row.revision,
                row.cache_hit
            )?;
        }
        writer.flush()?;
        Ok(())
    }

    pub fn report(&self, gain: f32) -> serde_json::Value {
        let mut times = self.callback_times_us.clone();
        times.sort_unstable_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        let p99 = times[(times.len() * 99).div_ceil(100) - 1];
        serde_json::json!({"file": self.name,"frames":self.samples.len()/2,"raw_peak":self.peak(),
            "shared_export_gain":gain,"initial_first_arrival_frame":self.earliest_arrival,
            "first_nonzero_raw_frame":self.samples.as_chunks::<2>().0.iter().position(|frame| frame[0] != 0.0 || frame[1] != 0.0),
            "kira_render_ms":self.render_ms,"path_worker_ms":self.path_worker_ms,
            "path_queries":self.path_queries,"tree_probes":self.path_probes,"motion_updates":self.motion_updates,
            "completion":format!("{:?}",self.completion),"bytes_with_event":self.before_bytes,
            "bytes_after_retirement":self.after_bytes,"reserved_events_after_retirement":0,
            "path_cache_bytes":self.cache.allocated_bytes(),"path_cache_hits":self.cache.hits(),
            "path_cache_misses":self.cache.misses(),"kira_block_frames":256,
            "kira_block_samples":times.len(),"kira_block_mean_us":mean,"kira_block_p99_us":p99,
            "timings_are_shared_host_observations":true})
    }
}
