//! Paired B06 motion replay. Only this mode forces fresh packets, waits
//! for completion and resolves timestamps. Keep readbacks outside samples.
#[path = "../support/cm_summary.rs"]
mod stats;

use crate::{
    Result,
    camera::Pose,
    cm_clock::{self, Clock},
    cm_discrete, cm_software, display,
    edit::Loaded,
    frame::{CpuTime, Frame, Options},
    resolution::{self, Preset},
    scenes::Kind,
    verify::PacketCheck,
};
use lithium_render::{
    cm_gpu::Q12_TICKS_PER_CM,
    readback::{OFFSCREEN_FORMAT, OffscreenTarget},
};
use std::time::{Duration, Instant};

const WARMUP: u32 = 8;
const PAIRS: u32 = 100;
const STAGES: [&str; 8] = [
    "rays",
    "stage_trace",
    "submit",
    "gpu_expand",
    "gpu_trace",
    "gpu_resolve",
    "gpu_present",
    "wall",
];

pub(super) struct Clocks {
    pub expand: Clock,
    pub trace: Clock,
    pub resolve: Clock,
    pub present: Clock,
}

#[derive(Clone, Copy)]
pub(super) struct Trial<'a> {
    pub reference: bool,
    pub clocks: Option<(&'a Clocks, u32)>,
}

// Slots and output follow submission order. Swap the leading variant
// every pair so neither always follows the other on the same view.
fn reference(slot: u32) -> bool {
    matches!(slot % 4, 0 | 3)
}

fn motion(mut home: Pose, pair: u32) -> Pose {
    // A 1.25 cm step includes fractional origins. No accumulated drift.
    let step = pair as i32 - (PAIRS / 2) as i32;
    home.ticks.x += step * (5 * Q12_TICKS_PER_CM as i32 / 4);
    home.lens.yaw += step as f32 * 0.001;
    home
}

pub(super) fn run(name: &str) -> Result<()> {
    let adapter = cm_discrete::adapter(name)?;
    let required = wgpu::Features::SHADER_INT64 | cm_clock::FEATURES;
    if !adapter.features().contains(required) {
        return Err("Motion replay requires native Int64 and encoder timestamps".into());
    }
    let limits = display::wide_limits(&adapter.limits(), resolution::MAX_BINDING);
    Preset::QHD.check(&limits)?;
    let (device, queue) = cm_software::request_device(adapter, required, limits)?;
    let loaded = Loaded::build(Kind::Destruction, vec![])?;
    let pose = Pose::look_at(loaded.scene.eye, loaded.scene.target);
    let mut frame = Frame::new(
        &device,
        OFFSCREEN_FORMAT,
        &loaded,
        Preset::P720.size(),
        pose,
    )?;
    eprintln!(
        "B06 motion, {} Rayon threads, {WARMUP} warmup and {PAIRS} measured pairs per size, ms",
        rayon::current_num_threads()
    );
    println!("height,slot,variant,bytes,{}", STAGES.join(","));
    for preset in [Preset::P720, Preset::HD, Preset::QHD] {
        replay(&device, &queue, &mut frame, pose, preset)?;
    }
    Ok(())
}

fn replay(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    frame: &mut Frame,
    home: Pose,
    preset: Preset,
) -> Result<()> {
    let size = preset.size();
    let target = OffscreenTarget::new(device, size);
    let clock = || -> Result<Clock> {
        Clock::new(device, queue, PAIRS * 2)?.ok_or("Missing GPU clock".into())
    };
    let clocks = Clocks {
        expand: Clock::new(device, queue, PAIRS)?.ok_or("Missing GPU expansion clock")?,
        trace: clock()?,
        resolve: clock()?,
        present: clock()?,
    };
    let packets = PacketCheck::new(device, size);
    let mut samples = Vec::with_capacity(PAIRS as usize * 2);
    let mut image = Vec::new();
    for round in 0..WARMUP + PAIRS {
        let measured = round.checked_sub(WARMUP);
        let pose = motion(home, measured.unwrap_or(round));
        for side in 0..2 {
            let slot = measured.unwrap_or(round) * 2 + side;
            let trial = Trial {
                reference: reference(slot),
                clocks: measured.map(|_| (&clocks, slot)),
            };
            let start = Instant::now();
            let cpu = frame.draw(
                (device, queue),
                &target.view,
                size,
                pose,
                Options::default(),
                Some(trial),
            )?;
            device.poll(wgpu::PollType::wait_indefinitely())?;
            let wall = start.elapsed();
            if measured.is_some() {
                samples.push((cpu, wall));
            }
            if !trial.reference {
                packets.capture(device, queue, frame)?;
            }
            if side == 1 {
                packets
                    .compare(device, &frame.baseline)
                    .map_err(|e| format!("{size}, round {round}: {e}"))?;
            }
            if round + 1 == WARMUP + PAIRS {
                let rgba = target.read_rgba(device, queue)?;
                if side == 0 {
                    image = rgba;
                } else if image != rgba {
                    return Err(format!("Final image mismatch at {size}").into());
                }
            }
        }
    }
    report(
        size.y,
        samples,
        clocks.expand.finish(device, queue)?,
        clocks.trace.finish(device, queue)?,
        clocks.resolve.finish(device, queue)?,
        clocks.present.finish(device, queue)?,
    )
}

fn report(
    height: u32,
    samples: Vec<(CpuTime, Duration)>,
    expand: Vec<f64>,
    trace: Vec<f64>,
    resolve: Vec<f64>,
    present: Vec<f64>,
) -> Result<()> {
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let mut rows = Vec::with_capacity(samples.len());
    for (i, (cpu, wall)) in samples.into_iter().enumerate() {
        let row = [
            ms(cpu.rays),
            ms(cpu.stage_trace),
            ms(cpu.submit),
            if reference(i as u32) {
                0.0
            } else {
                expand[i / 2]
            },
            trace[i],
            resolve[i],
            present[i],
            ms(wall),
        ];
        let variant = if reference(i as u32) {
            "full"
        } else {
            "compact"
        };
        print!("{height},{i},{variant},{}", cpu.bytes);
        for value in row {
            print!(",{value:.6}");
        }
        println!();
        rows.push(row);
    }
    eprintln!("{height}p packets and final image matched. Mean / median / p99 (ms)");
    for (i, stage) in STAGES.iter().enumerate() {
        for (baseline, name) in [(true, "full"), (false, "compact")] {
            let s = stats::summary(
                rows.iter()
                    .enumerate()
                    .filter(|(slot, _)| reference(*slot as u32) == baseline)
                    .map(|(_, row)| row[i])
                    .collect(),
            )?;
            eprintln!(
                "{stage:12} {name:10} {:.3} / {:.3} / {:.3}",
                s.mean, s.median, s.p99
            );
        }
    }
    Ok(())
}

#[test]
fn replay_balances_both_orders_and_returns_to_the_same_home() {
    let home = Pose::look_at([10; 3], [0; 3]);
    assert_eq!(motion(home, PAIRS / 2), home);
    for i in 0..PAIRS {
        assert_ne!(motion(home, i), motion(home, i + 1));
        assert_ne!(reference(2 * i), reference(2 * i + 1));
        assert_eq!(reference(2 * i), i % 2 == 0);
    }
}
