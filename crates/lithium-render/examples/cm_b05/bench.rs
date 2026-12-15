//! One independently verified, serial B05 run. The Python runner owns
//! repetitions, process isolation, variant order and aggregate statistics.

#[path = "../support/cm_clock.rs"]
mod clock;

use crate::fixture::{self, SLAB_DEPTH, SLABS, Scene};
use crate::{Capture, Result, cm_capture, cm_discrete, cm_software, rays};
use clock::Clock;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_tree::{ExportLimits, ExportWindow, TreeSnapshot};
use lithium_render::cm_gpu::{
    CmHit, HEADER_WORDS, PackedSnapshot, Q12Batch, Q12Traversal, SnapshotGpu,
};
use lithium_render::memory::MemoryBudget;
use std::ffi::OsString;
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};

const PACKETS: usize = SLABS as usize * rays::COUNT;
const MEASURED: u32 = 1800;
const USAGE: &str = "usage: cm_b05 --bench <checker|random|sparse> <--software | --hardware NAME> [--leaf-cache] [--smoke]";

struct Run<'a> {
    scene: Scene,
    traversal: Q12Traversal,
    hardware: Option<&'a str>,
    warmup: u32,
    samples: u32,
}

fn parse(args: &[OsString]) -> Result<Run<'_>> {
    let smoke = args.last().is_some_and(|s| s == "--smoke");
    let args = &args[..args.len() - usize::from(smoke)];
    let (args, traversal) = match args {
        [rest @ .., flag] if flag == "--leaf-cache" => (rest, Q12Traversal::LastLeaf),
        _ => (args, Q12Traversal::Root),
    };
    let (scene, rest) = args.split_first().ok_or(USAGE)?;
    let scene = match scene.to_str() {
        Some("checker") => Scene::Checker,
        Some("random") => Scene::Random,
        Some("sparse") => Scene::Sparse,
        _ => return Err(USAGE.into()),
    };
    let hardware = match rest {
        [flag] if flag == "--software" => None,
        [flag, name] if flag == "--hardware" => Some(
            name.to_str()
                .filter(|s| !s.trim().is_empty() && !s.starts_with("--"))
                .ok_or(USAGE)?,
        ),
        _ => return Err(USAGE.into()),
    };
    let (warmup, samples) = if smoke { (2, 8) } else { (300, MEASURED) };
    Ok(Run {
        scene,
        traversal,
        hardware,
        warmup,
        samples,
    })
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

fn flush(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<()> {
    queue.submit([]);
    device.poll(wgpu::PollType::wait_indefinitely())?;
    Ok(())
}

// Compile the normal pipelines with just the fixture's known air root.
// Keep this setup cost separate from uploading the measured geometry.
fn pipelines(device: &wgpu::Device, full: &TreeSnapshot) -> Result<SnapshotGpu> {
    let air = full.export(
        ExportWindow::new(RegionKey::new([-1, 0, 0])?, [1; 3])?,
        ExportLimits {
            roots: 1,
            branches: 0,
            child_refs: 0,
            leaves: 0,
            leaf_bytes: 0,
        },
    )?;
    Ok(SnapshotGpu::new(
        device,
        &PackedSnapshot::new(&air, HEADER_WORDS + 1)?,
    )?)
}

struct Workload {
    batches: Vec<Q12Batch>,
    checksum: u64,
    snapshot_bytes: usize,
    generation: Duration,
    packing: Duration,
    pipeline: Duration,
    upload: Duration,
    first_trace: Duration,
}

fn prepare(device: &wgpu::Device, queue: &wgpu::Queue, run: &Run<'_>) -> Result<Workload> {
    let scene = run.scene;
    let start = Instant::now();
    let full = scene.generate()?;
    let mut generation = start.elapsed();
    let start = Instant::now();
    let root = pipelines(device, &full)?;
    let base = match run.traversal {
        Q12Traversal::Root => root,
        Q12Traversal::LastLeaf => root.with_q12_traversal(device, run.traversal)?,
    };
    flush(device, queue)?;
    let pipeline = start.elapsed();

    let mut snapshot_bytes = 0;
    let mut packing = Duration::ZERO;
    let mut upload = Duration::ZERO;
    let mut snapshots = Vec::with_capacity(SLABS as usize);
    let layers = if scene == Scene::Random { SLABS } else { 1 };
    for layer in 0..layers {
        let packed = if layers == 1 {
            let start = Instant::now();
            let packed = scene.pack(&full)?;
            packing += start.elapsed();
            packed
        } else {
            let part = Scene::Slab(layer);
            let start = Instant::now();
            let slab = part.generate()?;
            generation += start.elapsed();
            let start = Instant::now();
            let packed = part.pack(&slab)?;
            packing += start.elapsed();
            packed
        };
        snapshot_bytes += size_of_val(packed.words());
        let start = Instant::now();
        snapshots.push(base.with_snapshot(device, &packed)?);
        flush(device, queue)?;
        upload += start.elapsed();
    }
    drop(base);

    let packets: Vec<_> = (0..SLABS)
        .map(|i| rays::packets((i * SLAB_DEPTH) as i32))
        .collect();
    // Each layer has independent packet/hit buffers, even for the one
    // shared snapshot. No batch is overwritten before submission.
    let mut batches = Vec::with_capacity(packets.len());
    let start = Instant::now();
    let mut encoder = device.create_command_encoder(&Default::default());
    for (i, inputs) in packets.iter().enumerate() {
        let snapshot = &snapshots[if layers == 1 { 0 } else { i }];
        let mut batch = Q12Batch::new(device, snapshot, rays::COUNT, rays::COUNT)?;
        let receipt = batch.write_and_record(queue, &mut encoder, inputs)?;
        if receipt.count() != rays::COUNT || !receipt.belongs_to(snapshot) {
            return Err("B05 benchmark packet association changed".into());
        }
        batches.push(batch);
    }
    queue.submit([encoder.finish()]);
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let first_trace = start.elapsed();
    let mut capture = Capture::default();
    for (i, batch) in batches.iter().enumerate() {
        let hits = cm_capture::hits(device, queue, batch.hits_buffer(), rays::COUNT)?;
        capture.check(&full, i as u32, &packets[i], &hits)?;
    }
    let checksum = capture.checksum;
    capture.report(scene)?;
    Ok(Workload {
        batches,
        checksum,
        snapshot_bytes,
        generation,
        packing,
        pipeline,
        upload,
        first_trace,
    })
}

struct Sample {
    completed: Instant,
    encode: Duration,
    submit: Duration,
    wait: Duration,
    wall: Duration,
}

fn trace(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    batches: &[Q12Batch],
    clock: Option<&Clock>,
    frame: u32,
) -> Result<Sample> {
    let start = Instant::now();
    let mut encoder = device.create_command_encoder(&Default::default());
    if let Some(clock) = clock {
        clock.begin(&mut encoder, frame);
    }
    for batch in batches {
        batch.record_uploaded(&mut encoder)?;
    }
    if let Some(clock) = clock {
        clock.end(&mut encoder, frame);
    }
    let commands = encoder.finish();
    let encoded = Instant::now();
    queue.submit([commands]);
    let submitted = Instant::now();
    // This device is exclusive to this process. Keep exactly one submission
    // in flight, so completion latency is distinguishable from submit cost.
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let completed = Instant::now();
    Ok(Sample {
        completed,
        encode: encoded - start,
        submit: submitted - encoded,
        wait: completed - submitted,
        wall: completed - start,
    })
}

pub(super) fn run(args: &[OsString]) -> Result<()> {
    let run = parse(args)?;
    if cfg!(debug_assertions) && run.samples == MEASURED {
        return Err("B05 measurements require --release (debug permits --smoke only)".into());
    }
    let start = Instant::now();
    let adapter = match run.hardware {
        Some(name) => cm_discrete::adapter(name)?,
        None => cm_software::software_adapter()?,
    };
    let info = adapter.get_info();
    let memory = MemoryBudget::of(&adapter);
    let mut features = adapter.features() & wgpu::Features::SHADER_INT64;
    if adapter.features().contains(clock::FEATURES) {
        features |= clock::FEATURES;
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("B05 serial trace measurement"),
        required_features: features,
        ..Default::default()
    }))?;
    let device_ms = ms(start.elapsed());
    if !device.features().contains(features) {
        return Err("B05 device did not enable requested features".into());
    }
    let work = prepare(&device, &queue, &run)?;
    let clock = Clock::new(&device, &queue, run.samples)?;
    let mut samples = Vec::with_capacity(run.samples as usize);
    for _ in 0..run.warmup {
        trace(&device, &queue, &work.batches, None, 0)?;
    }
    let origin = Instant::now();
    for frame in 0..run.samples {
        samples.push(trace(
            &device,
            &queue,
            &work.batches,
            clock.as_ref(),
            frame,
        )?);
    }
    let gpu = clock.map(|c| c.finish(&device, &queue)).transpose()?;

    // Keep report formatting, stdout and readbacks out of the timings.
    let mut out = BufWriter::new(std::io::stdout().lock());
    let scene = match run.scene {
        Scene::Checker => "checker",
        Scene::Random => "random",
        Scene::Sparse => "sparse",
        Scene::Slab(_) => return Err("a slab cannot be benchmarked independently".into()),
    };
    let traversal = match run.traversal {
        Q12Traversal::Root => "root",
        Q12Traversal::LastLeaf => "leaf",
    };
    writeln!(out, "traversal={traversal}")?;
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    writeln!(
        out,
        "scene={scene}\nchecksum={:016x}\nprofile={profile}",
        work.checksum
    )?;
    writeln!(
        out,
        "generator=B05-V1\nseed={:#010x}\npackets={PACKETS}",
        fixture::SEED
    )?;
    writeln!(out, "warmup={}\nsamples={}", run.warmup, run.samples)?;
    writeln!(
        out,
        "adapter={}\ndriver={} {}\nbackend={:?}\ndevice_type={:?}",
        info.name, info.driver, info.driver_info, info.backend, info.device_type
    )?;
    writeln!(
        out,
        "int64={}\ntimestamps={}",
        features.contains(wgpu::Features::SHADER_INT64),
        gpu.is_some()
    )?;
    if gpu.is_some() {
        writeln!(out, "timestamp_period_ns={}", queue.get_timestamp_period())?;
    }
    if let Some(bytes) = memory.vram {
        writeln!(out, "device_local_heap_bytes={bytes}")?;
    }
    writeln!(
        out,
        "limits={:?}\nfeatures={:?}",
        device.limits(),
        device.features()
    )?;
    writeln!(
        out,
        "snapshot_bytes={}\nquery_bytes={}",
        work.snapshot_bytes,
        2 * PACKETS * size_of::<CmHit>()
    )?;
    writeln!(
        out,
        "device_ms={device_ms:.6}\ngeneration_ms={:.6}\nchecked_pack_ms={:.6}\npipeline_setup_ms={:.6}\nsnapshot_upload_ms={:.6}\nbatch_upload_first_trace_ms={:.6}",
        ms(work.generation),
        ms(work.packing),
        ms(work.pipeline),
        ms(work.upload),
        ms(work.first_trace)
    )?;
    writeln!(
        out,
        "frame,t_wall_s,cpu_encode_ms,cpu_submit_ms,cpu_wait_ms,frame_wall_ms,gpu_trace_ms"
    )?;
    for (i, row) in samples.iter().enumerate() {
        write!(
            out,
            "{i},{:.9},{:.6},{:.6},{:.6},{:.6},",
            (row.completed - origin).as_secs_f64(),
            ms(row.encode),
            ms(row.submit),
            ms(row.wait),
            ms(row.wall)
        )?;
        if let Some(values) = &gpu {
            write!(out, "{:.9}", values[i])?;
        }
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_scene_and_adapter_required_before_device_creation() {
        let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
        for invalid in [
            &[][..],
            &["checker"],
            &["random", "--hardware"],
            &["slab", "--software"],
            &["random", "--hardware", "--smoke"],
            &["checker", "--hardware", " "],
            &["checker", "--software", "extra"],
            &["checker", "--software", "--smoke", "--smoke"],
            &["random", "--software", "--leaf-cache", "--leaf-cache"],
            &["sparse", "--hardware", "--leaf-cache", "--smoke"],
        ] {
            assert!(parse(&args(invalid)).is_err(), "{invalid:?}");
        }
        let full = args(&["random", "--hardware", "exact name"]);
        let run = parse(&full).unwrap();
        assert_eq!(run.scene, Scene::Random);
        assert_eq!(run.traversal, Q12Traversal::Root);
        assert_eq!(run.hardware, Some("exact name"));
        assert_eq!((run.warmup, run.samples), (300, 1800));
        let quick = args(&["checker", "--software", "--smoke"]);
        let run = parse(&quick).unwrap();
        assert_eq!(run.scene, Scene::Checker);
        assert_eq!(run.hardware, None);
        assert_eq!((run.warmup, run.samples), (2, 8));
        let cached = args(&["sparse", "--software", "--leaf-cache", "--smoke"]);
        let run = parse(&cached).unwrap();
        assert_eq!(run.scene, Scene::Sparse);
        assert_eq!(run.traversal, Q12Traversal::LastLeaf);
        assert_eq!(PACKETS, 5120);
    }
}
