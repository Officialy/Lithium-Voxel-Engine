//! Live scene selection, 1 cm editing and scripted B06 separation.
//! Run with --verify DIR --software for the CPU Vulkan integration check.
mod app;
mod book;
mod camera;
#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_discrete.rs"]
mod cm_discrete;
#[path = "../support/cm_software.rs"]
mod cm_software;
#[path = "../cm_viewer/display.rs"]
mod display;
mod edit;
mod frame;
mod hud;
mod present;
mod scenes;
mod verify;

use cm_software::Result;
use scenes::{ALL, Kind};
use std::path::Path;

const USAGE: &str =
    "cm_showcase [--scene 1..9|0|F] or cm_showcase --verify DIR (--software | --hardware NAME)";

fn main() -> Result<()> {
    env_logger::init();
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => app::run(Kind::Destruction),
        ["--scene", key] if key.len() == 1 => {
            let index = "1234567890F".find(&key.to_ascii_uppercase()).ok_or(USAGE)?;
            app::run(ALL[index])
        }
        ["--verify", dir, selector @ ..] => {
            let dir = Path::new(dir);
            let native = wgpu::Features::SHADER_INT64;
            let (device, queue) = match selector {
                ["--software"] => cm_software::software_device(native)?,
                ["--hardware", name] => cm_software::request_device(
                    cm_discrete::adapter(name)?,
                    native,
                    wgpu::Limits::default(),
                )?,
                _ => return Err(USAGE.into()),
            };
            if !device.features().contains(native) {
                return Err("Native Vulkan SHADER_INT64 required".into());
            }
            std::fs::create_dir_all(dir)?;
            verify::run(&device, &queue, dir)
        }
        ["--help"] => {
            eprintln!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
