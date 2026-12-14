//! Shared physical dipole event, exact centimetre visibility and pulse exposure.
//! Explicit capture uses software Vulkan; it makes no hardware-performance claim.

#[path = "../support/cm_software.rs"]
mod cm_software;
use cm_software as cm_preview;
#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[path = "../support/cm_compare.rs"]
mod cm_compare;
mod scene;

use bytemuck::Zeroable;
use cm_software::Result;
use glam::UVec2;
use lithium_atmosphere::lightning::{
    laboratory::{DipoleConfig, DipoleDischarge},
    pulse::HeidlerPulse,
    refinement::RefinementConfig,
};
use lithium_render::cm_gpu::{CmHit, CmMaterialTable, CmSurfacePoint, SnapshotGpu};
use lithium_render::cm_lightning::{
    CmLightningPass, LightningEnergy, LightningLimits, LightningStyle, PreparedLightning,
    lightning_pixel,
};
use lithium_render::readback::{read_texture_rgba8, read_texture_u32, write_png};
use std::{fmt::Write, path::Path, time::Instant};

const SIZE: UVec2 = UVec2::new(320, 240);
const WORK: u32 = 8192;

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(directory), None) = (args.next(), args.next()) else {
        return Err("usage: cm_lightning_preview <output-directory>".into());
    };
    let directory = Path::new(&directory);
    std::fs::create_dir_all(directory)?;
    let start = Instant::now();
    let discharge = DipoleDischarge::generate(DipoleConfig::centimetre(7))?;
    let graph_ms = start.elapsed().as_secs_f64() * 1000.0;
    let primary = discharge.pulse(30_000.0)?;
    let mut graph_csv = String::from("node,parent,x_m,y_m,z_m,birth_us\n");
    for node in discharge.graph().nodes() {
        let parent = node.parent.map_or_else(String::new, |id| id.0.to_string());
        writeln!(
            graph_csv,
            "{},{parent},{:.17},{:.17},{:.17},{}",
            node.id.0,
            node.position_m[0],
            node.position_m[1],
            node.position_m[2],
            node.birth_time_us
        )?;
    }
    std::fs::write(directory.join("lightning-r06-graph.csv"), graph_csv)?;
    let mut restrike = primary;
    restrike.pulse_id = 2;
    restrike.onset_time_us += 40_000;
    restrike.envelope = HeidlerPulse::new(lithium_atmosphere::lightning::pulse::HeidlerConfig {
        peak_current_a: 18_000.0,
        ..primary.envelope.config()
    })?;
    let snapshot = scene::snapshot()?;
    let window = scene::window()?;
    let start = Instant::now();
    let prepared = PreparedLightning::new(
        discharge.graph(),
        &[primary, restrike],
        window,
        RefinementConfig {
            depth: 2,
            seed: 7,
            ..Default::default()
        },
        LightningStyle {
            radius_cm: 0.65,
            exposure_a2_s: 500.0,
            surface_gain_cm2: 128.0,
            ..Default::default()
        },
        LightningLimits::default(),
    )?;
    let preparation_ms = start.elapsed().as_secs_f64() * 1000.0;
    let camera = scene::camera(window, SIZE)?;
    let rays: Vec<_> = (0..SIZE.y)
        .flat_map(|y| (0..SIZE.x).map(move |x| UVec2::new(x, y)))
        .map(|pixel| camera.sample(pixel, WORK).map(|sample| sample.input))
        .collect::<std::result::Result<_, _>>()?;
    let packed = scene::pack(&snapshot, window)?;
    let (device, queue) = cm_software::software_device(wgpu::Features::SHADER_INT64)?;
    let upload = SnapshotGpu::new(&device, &packed)?;
    let mut colors = [[0; 4]; 256];
    colors[1] = [38, 46, 60, 255];
    colors[2] = [70, 92, 108, 255];
    colors[3] = [146, 102, 56, 255];
    let table = CmMaterialTable::new(snapshot.registry(), colors);
    let mut pass = CmLightningPass::new(
        &device,
        &upload,
        &table,
        SIZE,
        rays.len(),
        64 << 20,
        &prepared,
    )?;
    let mut exposure = vec![LightningEnergy::zeroed(); prepared.edge_count()];
    let mut encoder = device.create_command_encoder(&Default::default());
    let receipt = pass.write_and_record(&queue, &mut encoder, &rays, &exposure)?;
    queue.submit([encoder.finish()]);
    if !receipt.belongs_to(&upload) {
        return Err("wrong snapshot association".into());
    }
    let base = read_texture_rgba8(&device, &queue, pass.color_texture())?;
    let status = read_texture_u32(&device, &queue, pass.status_texture())?;
    let hits: Vec<CmHit> = cm_capture::hits(&device, &queue, pass.hits_buffer(), rays.len())?;
    let points: Vec<CmSurfacePoint> =
        cm_capture::records(&device, &queue, pass.points_buffer(), rays.len())?;
    let cpu_hits = upload.trace_q12(&device, &queue, &rays)?;
    if cpu_hits != hits {
        return Err("retained hits differ from repeated exact query".into());
    }
    // CPU traversal is checked independently for every pixel, before emission.
    for (i, &ray) in rays.iter().enumerate() {
        cm_compare::compare(&snapshot, window, ray, &ray.to_exact(window)?, hits[i])?;
        if points[i] != lithium_render::cm_gpu::surface_point(ray, hits[i]) {
            return Err(format!("paired surface mismatch at pixel {i}").into());
        }
    }
    write_png(&directory.join("Lightning_Base_R06.png"), SIZE, &base)?;
    let mut report = format!(
        "{{\n  \"source\": \"shared centimetre dipole seed 7\",\n  \"physical_edges\": {},\n  \"branch_points\": {},\n  \"visual_segments\": {},\n  \"graph_ms\": {graph_ms:.6},\n  \"preparation_ms\": {preparation_ms:.6},\n  \"retained_host_bytes\": {},\n  \"extra_gpu_bytes\": {},\n  \"pixel_count\": {},\n  \"primary_onset_us\": {},\n  \"restrike_onset_us\": {},\n  \"captures\": [\n",
        prepared.edge_count(),
        discharge.branch_points(),
        prepared.segments().len(),
        prepared.allocated_bytes(),
        pass.extra_gpu_bytes(),
        rays.len(),
        primary.onset_time_us,
        restrike.onset_time_us
    );
    let frames = [
        ("Lightning_Primary_R06.png", primary.onset_time_us),
        ("Lightning_Restrike_R06.png", restrike.onset_time_us),
        ("Lightning_After_R06.png", restrike.onset_time_us + 500_000),
    ];
    let mut panels = vec![base.clone()];
    let mut exposure_csv = String::from("file,start_us,end_us,edge,exposure\n");
    for (index, (name, onset)) in frames.into_iter().enumerate() {
        let frame = onset * 60 / 1_000_000;
        let start_us = frame * 1_000_000 / 60;
        let end_us = (frame + 1) * 1_000_000 / 60;
        let start = Instant::now();
        prepared.write_exposure(start_us, end_us, &mut exposure)?;
        for (edge, value) in exposure.iter().enumerate() {
            writeln!(
                exposure_csv,
                "{name},{start_us},{end_us},{edge},{:.9}",
                value.value
            )?;
        }
        let exposure_ms = start.elapsed().as_secs_f64() * 1000.0;
        let mut encoder = device.create_command_encoder(&Default::default());
        let start = Instant::now();
        pass.record_exposure(&queue, &mut encoder, &exposure)?;
        queue.submit([encoder.finish()]);
        let rgba = read_texture_rgba8(&device, &queue, pass.color_texture())?;
        let capture_ms = start.elapsed().as_secs_f64() * 1000.0;
        if read_texture_u32(&device, &queue, pass.status_texture())? != status {
            return Err("lightning changed geometry classifications".into());
        }
        let mut max_difference = 0;
        let mut changed = 0;
        for (i, &ray) in rays.iter().enumerate() {
            let original: [u8; 4] = base[4 * i..4 * i + 4].try_into()?;
            let expected = lightning_pixel(
                original,
                ray,
                hits[i],
                points[i],
                prepared.segments(),
                &exposure,
                prepared.style(),
            );
            for channel in 0..4 {
                max_difference =
                    max_difference.max(rgba[4 * i + channel].abs_diff(expected[channel]));
            }
            if rgba[4 * i..4 * i + 3] != original[..3] {
                changed += 1;
            }
        }
        if max_difference > 1 {
            return Err(format!("{name}: CPU composite error {max_difference} byte levels").into());
        }
        if index < 2 && changed == 0 {
            return Err("pulse image did not change any pixel".into());
        }
        if index == 2 && rgba != base {
            return Err("inactive event failed byte-exact baseline recovery".into());
        }
        write_png(&directory.join(name), SIZE, &rgba)?;
        panels.push(rgba);
        writeln!(
            report,
            "    {{\"file\":\"{name}\",\"start_us\":{start_us},\"end_us\":{end_us},\"exposure_ms\":{exposure_ms:.6},\"software_capture_ms\":{capture_ms:.6},\"changed_pixels\":{changed},\"max_cpu_byte_error\":{max_difference}}}{}",
            if index == 2 { "" } else { "," }
        )?;
        eprintln!(
            "{name}: {changed} changed pixels, max CPU byte error {max_difference}, exposure {exposure_ms:.3} ms, software submit+readback {capture_ms:.3} ms"
        );
    }
    report.push_str("  ]\n}\n");
    std::fs::write(directory.join("lightning-r06-report.json"), report)?;
    std::fs::write(directory.join("lightning-r06-exposure.csv"), exposure_csv)?;
    let mut montage = Vec::with_capacity(base.len() * 4);
    for row in 0..2 {
        for y in 0..SIZE.y as usize {
            for column in 0..2 {
                let panel = &panels[row * 2 + column];
                let offset = y * SIZE.x as usize * 4;
                montage.extend_from_slice(&panel[offset..offset + SIZE.x as usize * 4]);
            }
        }
    }
    write_png(
        &directory.join("Lithium_Lightning_GPU_R06.png"),
        SIZE * 2,
        &montage,
    )?;
    eprintln!(
        "Verified {} CPU/GPU visibility/point pairs and three composite captures; output {}",
        rays.len(),
        directory.display()
    );
    Ok(())
}
