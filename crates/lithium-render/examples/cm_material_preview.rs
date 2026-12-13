//! Two unlit material tables for one camera and one immutable fixture upload.
//! Captures both sides explicitly so the second submission can reuse the first
//! submission's hit and point buffers. Requires CPU software Vulkan.

#[path = "support/cm_capture.rs"]
mod cm_capture;
#[path = "support/cm_pack.rs"]
mod cm_pack;
#[path = "support/cm_perspective.rs"]
mod cm_perspective;
#[path = "support/cm_preview.rs"]
mod cm_preview;

use cm_preview::Result;
use glam::UVec2;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_tree::ExportWindow;
use lithium_render::cm_gpu::{
    CmHit, CmMaterialPass, CmMaterialTable, CmStatus, CmSurfacePoint, SnapshotGpu,
    diagnostic_pixel, surface_point,
};
use lithium_render::readback::{read_texture_rgba8, read_texture_u32, write_png};
use std::path::Path;

const SIZE: UVec2 = UVec2::new(320, 240);
const COUNT: usize = SIZE.x as usize * SIZE.y as usize;
const WORK: u32 = 8192;

// IDs 1..=5 are the frame, three bars in increasing width and the base.
fn colors() -> [[[u8; 4]; 256]; 2] {
    [
        [
            [18, 126, 145, 255],
            [255, 184, 51, 255],
            [234, 78, 92, 255],
            [79, 213, 158, 255],
            [43, 61, 87, 255],
        ],
        [
            [207, 90, 62, 255],
            [121, 81, 211, 255],
            [53, 181, 226, 255],
            [255, 204, 78, 255],
            [79, 54, 96, 255],
        ],
    ]
    .map(|fixture| {
        let mut table = [[0; 4]; 256];
        table[1..=5].copy_from_slice(&fixture);
        table
    })
}

struct Capture {
    hits: Vec<CmHit>,
    points: Vec<CmSurfacePoint>,
    rgba: Vec<u8>,
    status: Vec<u32>,
}

fn capture(device: &wgpu::Device, queue: &wgpu::Queue, pass: &CmMaterialPass) -> Result<Capture> {
    Ok(Capture {
        hits: cm_capture::hits(device, queue, pass.hits_buffer(), COUNT)?,
        points: cm_capture::records(device, queue, pass.points_buffer(), COUNT)?,
        rgba: read_texture_rgba8(device, queue, pass.color_texture())?,
        status: read_texture_u32(device, queue, pass.status_texture())?,
    })
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        return Err("usage: cm_material_preview <output.png>".into());
    };
    let path = Path::new(&path);
    let snapshot = cm_preview::fixture()?;
    let window = ExportWindow::new(RegionKey::new([0; 3])?, [2; 3])?;
    let packed = cm_pack::pack(&snapshot, window)?;
    let camera = cm_perspective::camera(window, [360, 675, 340], [0.125, 0.375, 0.5], SIZE, 550.0)?;
    let mut rays = Vec::with_capacity(COUNT);
    for y in 0..SIZE.y {
        for x in 0..SIZE.x {
            rays.push(camera.sample(UVec2::new(x, y), WORK)?.input);
        }
    }
    let (device, queue) = cm_preview::software_device(wgpu::Features::SHADER_INT64)?;
    eprintln!(
        "Q12 surface SHADER_INT64 enabled: {}",
        device.features().contains(wgpu::Features::SHADER_INT64)
    );
    let upload = SnapshotGpu::new(&device, &packed)?;
    let colors = colors();
    let [first, second] = colors.map(|rgba| CmMaterialTable::new(snapshot.registry(), rgba));
    let mut pass = CmMaterialPass::new(&device, &upload, &first, SIZE, COUNT)?;
    let hits = pass.hits_buffer().clone();
    let points = pass.points_buffer().clone();
    let mut encoder = device.create_command_encoder(&Default::default());
    let traced = pass.write_and_record(&queue, &mut encoder, &rays)?;
    queue.submit([encoder.finish()]);
    let left = capture(&device, &queue, &pass)?;

    pass.update_table(&device, &second)?;
    let mut encoder = device.create_command_encoder(&Default::default());
    let recolored = pass.record_materials(&mut encoder)?;
    queue.submit([encoder.finish()]);
    let right = capture(&device, &queue, &pass)?;
    for receipt in [traced, recolored] {
        if !receipt.belongs_to(&upload)
            || receipt.registry() != snapshot.registry()
            || receipt.count() != COUNT
        {
            return Err("material capture has the wrong source or active range".into());
        }
    }
    if pass.hits_buffer() != &hits
        || pass.points_buffer() != &points
        || left.hits != right.hits
        || left.points != right.points
    {
        return Err("material replacement changed the retained hits or points".into());
    }

    // Compare against exact CPU traversal, the established independent face
    // flags and the original unlit bytes before accepting either half.
    let mut seen = [false; 6];
    for (i, &hit) in left.hits.iter().enumerate() {
        let pixel = UVec2::new(i as u32 % SIZE.x, i as u32 / SIZE.x);
        let sample = camera.sample(pixel, WORK)?;
        cm_perspective::compare_pixel(&snapshot, window, &sample, hit)?;
        if rays[i] != sample.input || left.points[i] != surface_point(sample.input, hit) {
            return Err(format!("surface mismatch at {pixel:?}").into());
        }
        let id = match hit.kind() {
            Some(CmStatus::Miss) => 0,
            Some(CmStatus::Hit) if (1..=5).contains(&hit.material) => hit.material as usize,
            _ => return Err(format!("unexpected fixture result at {pixel:?}: {hit:?}").into()),
        };
        seen[id] = true;
        let flags = diagnostic_pixel(hit, pixel, &colors[0]).status_flags;
        for (side, image) in [&left, &right].into_iter().enumerate() {
            let expected = if id == 0 { [0; 4] } else { colors[side][id] };
            if image.rgba[4 * i..4 * i + 4] != expected || image.status[i] != flags {
                return Err(format!("table {side} mismatch at {pixel:?}").into());
            }
        }
    }
    if seen.contains(&false) {
        return Err("capture must include misses and all five materials".into());
    }
    let row = 4 * SIZE.x as usize;
    let mut output = Vec::with_capacity(8 * COUNT);
    for (a, b) in left
        .rgba
        .chunks_exact(row)
        .zip(right.rgba.chunks_exact(row))
    {
        output.extend_from_slice(a);
        output.extend_from_slice(b);
    }
    write_png(path, UVec2::new(2 * SIZE.x, SIZE.y), &output)?;
    eprintln!(
        "Saved {}. Verified {COUNT} exact hits and points reused across two material tables and {} color/status pairs.",
        path.display(),
        2 * COUNT
    );
    Ok(())
}
