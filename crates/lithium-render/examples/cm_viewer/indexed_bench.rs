//! Paired offscreen viewer timings. Only this harness waits after each draw.

use crate::cm_preview::Result;
use crate::cm_software;
use crate::frame::Frame;
use crate::state::{View, Work};
use glam::UVec2;
use lithium_render::cm_gpu::Q12_TICKS_PER_CM;
use lithium_render::readback::{OFFSCREEN_FORMAT, OffscreenTarget};
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};
use wgpu::{Device, Queue};

const WARMUP: usize = 20;
const SAMPLES: usize = 300;
const MODES: [&str; 2] = ["raw", "indexed"];

// Alternate who starts each pair within each of the two poses or palettes.
fn order(i: usize) -> [usize; 2] {
    match i % 4 {
        0 | 3 => [0, 1],
        _ => [1, 0],
    }
}

fn completed(
    device: &Device,
    queue: &Queue,
    frame: &mut Frame,
    target: &OffscreenTarget,
    view: View,
    expected: Work,
) -> Result<Duration> {
    let start = Instant::now();
    let work = frame.submit(device, queue, &target.view, view)?;
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let wall = start.elapsed();
    if work != expected {
        return Err(format!("expected {expected:?} work, recorded {work:?}").into());
    }
    Ok(wall)
}

// Check the full pose × palette product and return to the starting state.
// Both paths must change the displayed bytes on every transition.
fn verify(
    device: &Device,
    queue: &Queue,
    frames: &mut [Frame; 2],
    targets: &[OffscreenTarget; 2],
    base: View,
    moved: View,
) -> Result<()> {
    let [raw_target, indexed_target] = targets;
    let mut previous = Vec::new();
    let mut pixels = 0;
    for (view, work) in [
        (base, Work::Upload),
        (moved, Work::Upload),
        (
            View {
                alternate: true,
                ..moved
            },
            Work::Recolor,
        ),
        (
            View {
                alternate: true,
                ..base
            },
            Work::Upload,
        ),
        (base, Work::Recolor),
    ] {
        completed(device, queue, &mut frames[0], raw_target, view, work)?;
        completed(device, queue, &mut frames[1], indexed_target, view, work)?;
        let raw = raw_target.read_rgba(device, queue)?;
        let indexed = indexed_target.read_rgba(device, queue)?;
        if raw != indexed || raw == previous {
            return Err(format!("mismatched or stale presentation at {view:?}").into());
        }
        pixels += raw.len() / 4;
        previous = raw;
    }
    eprintln!(
        "target={}x{} verified_pixels={pixels}",
        raw_target.size.x, raw_target.size.y
    );
    Ok(())
}

fn report(
    out: &mut impl Write,
    size: UVec2,
    case: &str,
    pairs: &[[Duration; 2]; SAMPLES],
) -> Result<()> {
    for (i, [raw, indexed]) in pairs.iter().enumerate() {
        writeln!(
            out,
            "{},{},{case},{i},{},{},{}",
            size.x,
            size.y,
            MODES[order(i + WARMUP)[0]],
            raw.as_nanos(),
            indexed.as_nanos()
        )?;
    }
    for (index, mode) in MODES.iter().enumerate() {
        let mut values = pairs.map(|pair| pair[index]);
        values.sort_unstable();
        let mean_ms = values.iter().sum::<Duration>().as_secs_f64() * 1000.0 / SAMPLES as f64;
        let p99_ms = values[(99 * SAMPLES).div_ceil(100) - 1].as_secs_f64() * 1000.0;
        eprintln!(
            "target={}x{} case={case} mode={mode} samples={SAMPLES} wall_mean_ms={mean_ms:.6} wall_p99_ms={p99_ms:.6}",
            size.x, size.y
        );
    }
    Ok(())
}

/// Time completed frame submissions on a Vulkan CPU adapter with no window.
pub(super) fn run() -> Result<()> {
    if cfg!(debug_assertions) {
        return Err("--bench-palette requires --release".into());
    }
    let (device, queue) = cm_software::software_device(wgpu::Features::SHADER_INT64)?;
    let base = View {
        material: true,
        ..View::initial(UVec2::new(320, 240))?
    };
    let mut moved = base;
    moved.pose.ticks.x += Q12_TICKS_PER_CM as i32;
    let alternate = View {
        alternate: true,
        ..base
    };
    eprintln!(
        "profile=release format={OFFSCREEN_FORMAT:?} internal=320x240 lighting={:?} warmup={WARMUP} features={:?}",
        base.lighting,
        device.features()
    );
    let mut out = BufWriter::new(std::io::stdout().lock());
    writeln!(
        out,
        "width,height,case,pair,first,raw_wall_ns,indexed_wall_ns"
    )?;
    for size in [base.size, base.size * 3] {
        // Independent targets ensure a skipped draw cannot inherit the other path's bytes.
        let targets = MODES.map(|_| OffscreenTarget::new(&device, size));
        let mut frames = [
            Frame::new(&device, OFFSCREEN_FORMAT, base)?,
            Frame::indexed(&device, OFFSCREEN_FORMAT, base)?,
        ];
        verify(&device, &queue, &mut frames, &targets, base, moved)?;
        // Even counts leave both owners at the base view after each case.
        for (case, changed, work) in [
            ("static", base, Work::Present),
            ("moving", moved, Work::Upload),
            ("palette", alternate, Work::Recolor),
        ] {
            let mut pairs = [[Duration::ZERO; 2]; SAMPLES];
            let mut warmup = [[Duration::ZERO; 2]; WARMUP];
            for (i, pair) in warmup.iter_mut().chain(&mut pairs).enumerate() {
                let view = if i.is_multiple_of(2) { changed } else { base };
                for mode in order(i) {
                    pair[mode] = completed(
                        &device,
                        &queue,
                        &mut frames[mode],
                        &targets[mode],
                        view,
                        work,
                    )?;
                }
            }
            report(&mut out, size, case, &pairs)?;
        }
    }
    out.flush()?;
    Ok(())
}

#[test]
fn both_paths_lead_equally_often_in_each_state() {
    let mut first = [[0; 2]; 2];
    for i in WARMUP..WARMUP + SAMPLES {
        let [lead, follow] = order(i);
        assert_ne!(lead, follow);
        first[i % 2][lead] += 1;
    }
    assert_eq!(first, [[SAMPLES / 4; 2]; 2]);
}
