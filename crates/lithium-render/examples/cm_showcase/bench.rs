//! Paired motion replay. Only this mode forces fresh packets, waits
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
    verify::PairCheck,
};
use lithium_core::cm_tree::Query;
use lithium_render::{
    cm_gpu::Q12_TICKS_PER_CM,
    readback::{OFFSCREEN_FORMAT, OffscreenTarget},
};
use std::time::{Duration, Instant};

const WARMUP: u32 = 8;
const PAIRS: u32 = 100;
const SCENES: &[Kind] = &[Kind::Forest, Kind::City, Kind::Random, Kind::Destruction];
const VARIANTS: [&str; 2] = ["expanded", "direct"];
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

fn scenes(key: &str) -> Result<&'static [Kind]> {
    if key == "all" {
        return Ok(SCENES);
    }
    let index = "3589"
        .find(key)
        .filter(|_| key.len() == 1)
        .ok_or(crate::USAGE)?;
    Ok(&SCENES[index..=index])
}

pub(super) fn run(name: &str, key: &str) -> Result<()> {
    let kinds = scenes(key)?;
    let adapter = cm_discrete::adapter(name)?;
    let required = wgpu::Features::SHADER_INT64 | cm_clock::FEATURES;
    if !adapter.features().contains(required) {
        return Err("Motion replay requires native Int64 and encoder timestamps".into());
    }
    let limits = display::wide_limits(&adapter.limits(), resolution::MAX_BINDING);
    Preset::QHD.check(&limits)?;
    let (device, queue) = cm_software::request_device(adapter, required, limits)?;
    eprintln!(
        "Motion replay, {} Rayon threads, {WARMUP} warmup and {PAIRS} measured pairs per size, ms",
        rayon::current_num_threads()
    );
    println!("scene,height,slot,variant,bytes,{}", STAGES.join(","));
    for &kind in kinds {
        run_scene(&device, &queue, kind)?;
    }
    Ok(())
}

fn run_scene(device: &wgpu::Device, queue: &wgpu::Queue, kind: Kind) -> Result<()> {
    eprintln!("Preparing {}", kind.name());
    let loaded = Loaded::build(kind, vec![])?;
    let home = Pose::look_at(loaded.scene.eye, loaded.scene.target);
    let size = Preset::P720.size();
    // Check the shared path before timing. The ray origin is independent of grid size.
    let snapshot = loaded.snapshot();
    for pair in 0..PAIRS {
        let ray = motion(home, pair).pick(loaded.scene.window, size)?;
        if snapshot.voxel(ray.origin().cell()) != Query::Ready(0) {
            return Err(format!("{kind:?} motion leaves known air at pair {pair}").into());
        }
    }
    let frame = |direct| Frame::new(device, OFFSCREEN_FORMAT, &loaded, size, home, direct);
    let mut expanded = frame(false)?;
    let mut direct = frame(true)?;
    for preset in [Preset::P720, Preset::HD, Preset::QHD] {
        replay(
            device,
            queue,
            &mut expanded,
            &mut direct,
            kind,
            home,
            preset,
        )?;
    }
    Ok(())
}

fn replay(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    expanded: &mut Frame,
    direct: &mut Frame,
    kind: Kind,
    home: Pose,
    preset: Preset,
) -> Result<()> {
    let size = preset.size();
    let expanded_target = OffscreenTarget::new(device, size);
    let direct_target = OffscreenTarget::new(device, size);
    let checks = PairCheck::new(device, size);
    let clock = || -> Result<Clock> {
        Clock::new(device, queue, PAIRS * 2)?.ok_or("Missing GPU clock".into())
    };
    let clocks = Clocks {
        expand: Clock::new(device, queue, PAIRS)?.ok_or("Missing GPU expansion clock")?,
        trace: clock()?,
        resolve: clock()?,
        present: clock()?,
    };
    let mut samples = Vec::with_capacity(PAIRS as usize * 2);
    for round in 0..WARMUP + PAIRS {
        let measured = round.checked_sub(WARMUP);
        let pair = measured.unwrap_or(round);
        let pose = motion(home, pair);
        for side in 0..2 {
            let slot = pair * 2 + side;
            let trial = Trial {
                reference: reference(slot),
                clocks: measured.map(|_| (&clocks, slot)),
            };
            let (frame, target) = if trial.reference {
                (&mut *expanded, &expanded_target)
            } else {
                (&mut *direct, &direct_target)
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
        }
        let check_outputs = measured.is_some() && [0, PAIRS / 2, PAIRS - 1].contains(&pair);
        checks
            .compare(device, queue, expanded, direct, check_outputs)
            .map_err(|e| format!("{kind:?} {size}, round {round}: {e}"))?;
        if check_outputs
            && expanded_target.read_rgba(device, queue)?
                != direct_target.read_rgba(device, queue)?
        {
            return Err(format!("{kind:?} final image mismatch at {size}, pair {pair}").into());
        }
    }
    report(
        kind,
        size.y,
        samples,
        clocks.expand.finish(device, queue)?,
        clocks.trace.finish(device, queue)?,
        clocks.resolve.finish(device, queue)?,
        clocks.present.finish(device, queue)?,
    )
}

fn report(
    kind: Kind,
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
                expand[i / 2]
            } else {
                0.0
            },
            trace[i],
            resolve[i],
            present[i],
            ms(wall),
        ];
        let variant = VARIANTS[usize::from(!reference(i as u32))];
        print!("{kind:?},{height},{i},{variant},{}", cpu.bytes);
        for value in row {
            print!(",{value:.6}");
        }
        println!();
        rows.push(row);
    }
    eprintln!(
        "{kind:?} {height}p all packets and three output views matched. Mean / median / p99 (ms)"
    );
    for (i, stage) in STAGES.iter().enumerate() {
        for (index, name) in VARIANTS.iter().enumerate() {
            let s = stats::summary(
                rows.iter()
                    .enumerate()
                    .filter(|(slot, _)| reference(*slot as u32) == (index == 0))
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
fn benchmark_selectors_match_the_showcase_keys() {
    assert_eq!(scenes("all").unwrap(), SCENES);
    for (key, idx) in [("3", 2), ("5", 4), ("8", 7), ("9", 8)] {
        assert_eq!(scenes(key).unwrap(), &[crate::scenes::ALL[idx]]);
    }
    for key in ["", "2", "7", "35", "89", "F", "ALL"] {
        assert!(scenes(key).is_err());
    }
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
