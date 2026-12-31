//! Live scene selection, 1 cm editing and scripted B06 separation.
//! Run with --verify DIR --software for the CPU Vulkan integration check.
mod app;
mod bench;
mod book;
mod camera;
#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_clock.rs"]
mod cm_clock;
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
mod resolution;
mod scenes;
mod verify;

use cm_software::Result;
use resolution::Preset;
use scenes::{ALL, Kind};
use std::path::Path;

const USAGE: &str =
    "cm_showcase [--scene 1..9|0|F] [--resolution 1080p|1440p] [--fullscreen] [--direct]
    --direct reads compact camera rays without the expansion pass.
    I cycles resolution limits, F11 toggles borderless fullscreen.
    Also accepts 180p, 270p, 360p, 540p, 720p or a matching WIDTHxHEIGHT.
cm_showcase (--verify | --verify-hd) DIR (--software | --hardware NAME)
cm_showcase --bench [--scene 3|5|8|9|all] --hardware NAME
    3 forest, 5 city, 8 random slab, 9 destruction (default). Each at 720p, 1080p and 1440p.";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Launch {
    kind: Kind,
    resolution: Option<Preset>,
    fullscreen: bool,
    direct: bool,
}

fn launch(mut args: &[&str]) -> Result<Launch> {
    let mut kind = None;
    let mut resolution = None;
    let mut fullscreen = false;
    let mut direct = false;
    while !args.is_empty() {
        args = match args {
            ["--scene", key, rest @ ..] if key.len() == 1 && kind.is_none() => {
                let index = "1234567890F".find(&key.to_ascii_uppercase()).ok_or(USAGE)?;
                kind = Some(ALL[index]);
                rest
            }
            ["--resolution", name, rest @ ..] if resolution.is_none() => {
                resolution = Some(Preset::parse(name).ok_or(USAGE)?);
                rest
            }
            ["--fullscreen", rest @ ..] if !fullscreen => {
                fullscreen = true;
                rest
            }
            ["--direct", rest @ ..] if !direct => {
                direct = true;
                rest
            }
            _ => return Err(USAGE.into()),
        }
    }
    Ok(Launch {
        kind: kind.unwrap_or(Kind::Destruction),
        resolution,
        fullscreen,
        direct,
    })
}

fn main() -> Result<()> {
    env_logger::init();
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--bench", "--hardware", name] => bench::run(name, "9"),
        ["--bench", "--scene", key, "--hardware", name] => bench::run(name, key),
        [mode @ ("--verify" | "--verify-hd"), dir, selector @ ..] => {
            let dir = Path::new(dir);
            let native = wgpu::Features::SHADER_INT64;
            let hd = *mode == "--verify-hd";
            let request = |adapter: wgpu::Adapter| {
                let limits = if hd {
                    let limits = display::wide_limits(&adapter.limits(), resolution::MAX_BINDING);
                    // A hardware run must exercise both sizes. Some Vulkan CPU
                    // drivers expose only the baseline 128 MiB binding limit.
                    if !matches!(selector, ["--software"]) {
                        Preset::QHD.check(&limits)?;
                    }
                    limits
                } else {
                    wgpu::Limits::default()
                };
                cm_software::request_device(adapter, native, limits)
            };
            let (device, queue) = match selector {
                ["--software"] if !hd => cm_software::software_device(native)?,
                ["--software"] => request(cm_software::software_adapter()?)?,
                ["--hardware", name] => request(cm_discrete::adapter(name)?)?,
                _ => return Err(USAGE.into()),
            };
            if !device.features().contains(native) {
                return Err("Native Vulkan SHADER_INT64 required".into());
            }
            std::fs::create_dir_all(dir)?;
            if hd {
                verify::run_hd(&device, &queue, dir)
            } else {
                verify::run(&device, &queue, dir)
            }
        }
        ["--help"] => {
            eprintln!("{USAGE}");
            Ok(())
        }
        args => app::run(launch(args)?),
    }
}

#[test]
fn window_flags_work_with_scene_selection_in_any_order() {
    let default = launch(&[]).unwrap();
    assert_eq!(default.kind, Kind::Destruction);
    assert!(!default.fullscreen && !default.direct && default.resolution.is_none());
    assert_eq!(
        launch(&[
            "--fullscreen",
            "--scene",
            "5",
            "--direct",
            "--resolution",
            "1440p"
        ])
        .unwrap(),
        Launch {
            kind: Kind::City,
            resolution: Some(Preset::QHD),
            fullscreen: true,
            direct: true,
        }
    );
    assert_eq!(
        launch(&["--resolution", "1920x1080", "--scene", "f"]).unwrap(),
        Launch {
            kind: Kind::Bars,
            resolution: Some(Preset::HD),
            fullscreen: false,
            direct: false,
        }
    );
    for invalid in [
        &["--resolution", "0x0"][..],
        &["--resolution", "4k"],
        &["--resolution", "1080p", "--resolution", "1440p"],
        &["--fullscreen", "--fullscreen"],
        &["--direct", "--direct"],
        &["--scene", "1", "--scene", "9"],
        &["--resolution"],
    ] {
        assert!(launch(invalid).is_err());
    }
}
