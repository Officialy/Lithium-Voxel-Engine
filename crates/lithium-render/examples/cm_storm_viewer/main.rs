//! One camera, centimetre snapshot and rendered audio clock for light and thunder.

// The shared camera includes a range constant used by its original fixture/tests.
#[allow(dead_code)]
#[path = "../cm_viewer/camera.rs"]
mod camera;
mod capture;
#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_compare.rs"]
mod cm_compare;
#[cfg(test)]
#[path = "../support/cm_software.rs"]
mod cm_software;
#[path = "../cm_viewer/display.rs"]
mod display;
use cm_preview::Result;
mod cm_preview {
    pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
}
mod audio;
mod clock;
mod event;
mod exposure;
mod frame;
mod host;
mod live;
mod scene;
mod state;

use lithium_core::work::{self, Priority};
use std::{path::PathBuf, sync::Arc, time::Instant};

const USAGE: &str = "cm_storm_viewer [--silent] [--seed N] [--r07 | --intracloud]\ncm_storm_viewer --capture DIRECTORY [--software | --adapter NAME] [--seed N] [--r07 | --intracloud]\nLive output opens the real audio device. --silent uses an explicit stepped Kira timeline.\nDefault: voxel-grounded Cubic26 strike with cloud transport. --r07 retains the R07 event/render oracle.\nCapture records both media from the same owner; --software requires a Vulkan CPU adapter.";

fn main() -> Result<()> {
    env_logger::init();
    let mut seed = 7u64;
    let mut legacy = false;
    let mut intracloud = false;
    let mut silent = false;
    let mut software = false;
    let mut output = None;
    let mut adapter_name = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--silent" => silent = true,
            "--r07" => legacy = true,
            "--intracloud" => intracloud = true,
            "--software" => software = true,
            "--adapter" => {
                adapter_name = Some(
                    args.next()
                        .ok_or("--adapter requires an exact discrete Vulkan adapter name")?,
                );
            }
            "--seed" => seed = args.next().ok_or("--seed requires an integer")?.parse()?,
            "--capture" => {
                if output.is_some() {
                    return Err("--capture may be specified once".into());
                }
                output = Some(PathBuf::from(
                    args.next().ok_or("--capture requires a directory")?,
                ));
            }
            _ => return Err(format!("unknown argument {arg}\n{USAGE}").into()),
        }
    }
    if (legacy && intracloud)
        || ((software || adapter_name.is_some()) && output.is_none())
        || (software && adapter_name.is_some())
        || (silent && output.is_some())
    {
        return Err(USAGE.into());
    }
    eprintln!(
        "Preparing field-grown seed {seed}, shared visual/acoustic event and bounded exposure table…"
    );
    let start = Instant::now();
    let (event, scenes) = work::engine().install(Priority::Background, || {
        let scenes = scene::Scenes::prepare().map_err(|error| error.to_string())?;
        let mut event = if legacy {
            event::StormEvent::prepare(seed)
        } else if intracloud {
            event::StormEvent::prepare_intracloud(seed, &scenes)
        } else {
            event::StormEvent::prepare_grounded(seed, &scenes)
        }
        .map_err(|error| error.to_string())?;
        if !legacy {
            event.enable_clouds().map_err(|error| error.to_string())?;
        }
        Ok::<_, String>((Arc::new(event), Arc::new(scenes)))
    })?;
    eprintln!(
        "Prepared {} physical edges, {} refined segments and {} acoustic components in {:.3}s; exposure table {} bytes",
        event.visual.edge_count(),
        event.visual.segments().len(),
        event.sound.emissions().len(),
        start.elapsed().as_secs_f64(),
        event.exposure.allocated_bytes()
    );
    match output {
        Some(directory) => {
            capture::run(&directory, software, adapter_name.as_deref(), event, scenes)
        }
        None => live::run(event, scenes, silent),
    }
}
