//! Reused Q12 tracing, GPU diagnostic conversion and GPU image composition.
//! Three two-view frames are submitted without CPU completion waits. Only
//! the final explicit capture reads back. Every final hit, point and color/status
//! pixel is validated before writing a PNG. Requires CPU software Vulkan.

#[path = "support/cm_capture.rs"]
mod cm_capture;
#[path = "support/cm_perspective.rs"]
mod cm_perspective;
#[path = "support/cm_preview.rs"]
mod cm_preview;

use cm_perspective::{camera, compare_pixel};
use cm_preview::{Result, fixture, software_device};
use glam::UVec2;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_tree::{ExportLimits, ExportWindow, TreeSnapshot};
use lithium_core::work::Priority;
use lithium_render::cm_camera::PerspectiveQ12;
use lithium_render::cm_gpu::{
    CmDiagnostic, CmRayQ12, CmStatus, CmSurfacePass, CmSurfacePoint, DiagnosticPalette,
    PackedSnapshot, Q12Batch, Q12TraceReceipt, SnapshotGpu, diagnostic_pixel, surface_point,
};
use lithium_render::readback::{read_texture_rgba8, read_texture_u32, write_png};
use rayon::prelude::*;
use std::path::PathBuf;

const SIZE: UVec2 = UVec2::new(320, 240);
const COUNT: usize = SIZE.x as usize * SIZE.y as usize;
const WORK: u32 = 8192;
const RANGE_CM: f64 = 550.0;
const VIEWS: [([i64; 3], [f64; 3]); 2] = [
    ([360, 675, 340], [0.123456789, 0.345678901, 0.567890123]),
    ([735, 625, 340], [0.87654321, 0.23456789, 0.7654321]),
];

struct View {
    camera: PerspectiveQ12,
    packets: Vec<CmRayQ12>,
    batch: Q12Batch,
    surface: CmSurfacePass,
    diagnostic: CmDiagnostic,
    receipt: Option<Q12TraceReceipt>,
}

impl View {
    fn new(
        device: &wgpu::Device,
        upload: &SnapshotGpu,
        palette: &DiagnosticPalette,
        index: usize,
    ) -> Result<Self> {
        let (cell, fraction) = VIEWS[index];
        let camera = camera(upload.window(), cell, fraction, SIZE, RANGE_CM)?;
        let batch = Q12Batch::new(device, upload, COUNT, COUNT)?;
        let surface = CmSurfacePass::new(device, &batch)?;
        let diagnostic = CmDiagnostic::new(
            device,
            batch.hits_buffer(),
            batch.capacity(),
            SIZE,
            palette,
            COUNT,
        )?;
        Ok(Self {
            camera,
            packets: Vec::with_capacity(COUNT),
            batch,
            surface,
            diagnostic,
            receipt: None,
        })
    }

    // Only changed camera inputs reach this path. The allocation is retained.
    fn prepare(&mut self, camera: PerspectiveQ12) -> Result<()> {
        self.packets.clear();
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                self.packets
                    .push(camera.sample(UVec2::new(x, y), WORK)?.input);
            }
        }
        self.camera = camera;
        Ok(())
    }

    fn record(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) -> Result<()> {
        self.receipt =
            Some(
                self.surface
                    .write_and_record(&mut self.batch, queue, encoder, &self.packets)?,
            );
        self.diagnostic.record(encoder, self.batch.active_count())?;
        Ok(())
    }

    fn validate_capture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        snapshot: &TreeSnapshot,
        upload: &SnapshotGpu,
        palette: &DiagnosticPalette,
    ) -> Result<Vec<u8>> {
        let receipt = self.receipt.as_ref().ok_or("no frame was recorded")?;
        if !receipt.belongs_to(upload)
            || receipt.revision() != snapshot.revision()
            || receipt.registry() != snapshot.registry()
            || receipt.count() != COUNT
        {
            return Err("capture receipt does not describe the retained snapshot".into());
        }
        let hits = cm_capture::hits(device, queue, self.batch.hits_buffer(), COUNT)?;
        let points = cm_capture::records::<CmSurfacePoint>(
            device,
            queue,
            self.surface.points_buffer(),
            COUNT,
        )?;
        let window = receipt.window();
        let checked: std::result::Result<(), String> =
            lithium_core::work::engine().install(Priority::Background, || {
                hits.par_iter().zip(&self.packets).enumerate().try_for_each(
                    |(index, (&hit, input))| {
                        let pixel = UVec2::new(index as u32 % SIZE.x, index as u32 / SIZE.x);
                        let sample = self
                            .camera
                            .sample(pixel, WORK)
                            .map_err(|error| error.to_string())?;
                        if *input != sample.input {
                            return Err(format!(
                                "pixel {pixel:?}: retained camera packets changed"
                            ));
                        }
                        compare_pixel(snapshot, window, &sample, hit)
                    },
                )
            });
        checked.map_err(|error| format!("GPU frame CPU parity failed: {error}"))?;
        let rgba = read_texture_rgba8(device, queue, self.diagnostic.color_texture())?;
        let status = read_texture_u32(device, queue, self.diagnostic.status_texture())?;
        let mut materials = [0_usize; 6];
        let mut max_probes = 0;
        for (index, &hit) in hits.iter().enumerate() {
            let pixel = UVec2::new(index as u32 % SIZE.x, index as u32 / SIZE.x);
            if points[index].status != hit.status
                || points[index] != surface_point(self.packets[index], hit)
            {
                return Err(
                    format!("GPU surface position or metadata mismatch at {pixel:?}").into(),
                );
            }
            let expected = diagnostic_pixel(hit, pixel, palette);
            if rgba[index * 4..index * 4 + 4] != expected.rgba
                || status[index] != expected.status_flags
            {
                return Err(format!("GPU diagnostic color/status mismatch at {pixel:?}").into());
            }
            max_probes = max_probes.max(hit.probes);
            match hit.kind() {
                Some(CmStatus::Miss) => materials[0] += 1,
                Some(CmStatus::Hit) if (1..6).contains(&hit.material) => {
                    materials[hit.material as usize] += 1;
                }
                _ => {
                    return Err(
                        format!("fixture has an unresolved result at {pixel:?}: {hit:?}").into(),
                    );
                }
            }
        }
        if materials.contains(&0) {
            return Err(format!("all fixture materials must remain visible: {materials:?}").into());
        }
        eprintln!(
            "GPU image: miss/frame/1cm/2cm/4cm/base pixels {materials:?}; maximum probes {max_probes}/{WORK}; {COUNT} exact CPU matches and color/status matches"
        );
        Ok(rgba)
    }
}

fn palette() -> DiagnosticPalette {
    let mut palette = [[255, 255, 255, 255]; 256];
    for (material, color) in [
        [0, 0, 0, 255],
        [46, 156, 201, 255],
        [255, 191, 59, 255],
        [245, 105, 95, 255],
        [123, 220, 141, 255],
        [113, 130, 154, 255],
    ]
    .into_iter()
    .enumerate()
    {
        palette[material] = color;
    }
    palette
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("usage: cm_frame_preview <output.png>")?);
    if args.next().is_some() {
        return Err("usage: cm_frame_preview <output.png>".into());
    }
    let snapshot = fixture()?;
    let window = ExportWindow::new(RegionKey::new([0; 3])?, [2; 3])?;
    let export = snapshot.export(
        window,
        ExportLimits {
            roots: 8,
            branches: 65_536,
            child_refs: 1 << 22,
            leaves: 65_536,
            leaf_bytes: 32 << 20,
        },
    )?;
    let packed = PackedSnapshot::new(&export, 16 << 20)?;
    let (device, queue) = software_device(wgpu::Features::SHADER_INT64)?;
    eprintln!(
        "Q12 surface SHADER_INT64 enabled: {}",
        device.features().contains(wgpu::Features::SHADER_INT64)
    );
    let upload = SnapshotGpu::new(&device, &packed)?;
    let palette = palette();
    let mut views = [
        View::new(&device, &upload, &palette, 0)?,
        View::new(&device, &upload, &palette, 1)?,
    ];
    let original_buffers = views
        .each_ref()
        .map(|view| view.batch.hits_buffer().clone());
    let original_points = views
        .each_ref()
        .map(|view| view.surface.points_buffer().clone());
    let original_textures = views
        .each_ref()
        .map(|view| view.diagnostic.color_texture().clone());
    let original_packets = views.each_ref().map(|view| view.packets.as_ptr());
    let output_size = UVec2::new(SIZE.x * 2, SIZE.y);
    let output = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cm GPU composed capture"),
        size: wgpu::Extent3d {
            width: output_size.x,
            height: output_size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    // Two distinct batches permit two views in a single submission. Each
    // subsequent upload happens only after the previous encoder was submitted.
    for shift in [0, 1, 0] {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cm reused trace, image and GPU composition"),
        });
        for (index, view) in views.iter_mut().enumerate() {
            let (cell, fraction) = VIEWS[(index + shift) % VIEWS.len()];
            view.prepare(camera(window, cell, fraction, SIZE, RANGE_CM)?)?;
            view.record(&queue, &mut encoder)?;
            encoder.copy_texture_to_texture(
                view.diagnostic.color_texture().as_image_copy(),
                wgpu::TexelCopyTextureInfo {
                    texture: &output,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: index as u32 * SIZE.x,
                        y: 0,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: SIZE.x,
                    height: SIZE.y,
                    depth_or_array_layers: 1,
                },
            );
        }
        queue.submit([encoder.finish()]);
    }
    // The next camera/snapshot/palette state is identical: retain output and
    // submit no additional trace/conversion work. Capture is requested below.
    for (index, view) in views.iter().enumerate() {
        if view.batch.hits_buffer() != &original_buffers[index]
            || view.surface.points_buffer() != &original_points[index]
            || view.diagnostic.color_texture() != &original_textures[index]
            || view.packets.as_ptr() != original_packets[index]
        {
            return Err("fixed-size repeated frames replaced owned buffers or textures".into());
        }
    }
    let composed = read_texture_rgba8(&device, &queue, &output)?;
    for (index, view) in views.iter().enumerate() {
        let rgba = view.validate_capture(&device, &queue, &snapshot, &upload, &palette)?;
        for y in 0..SIZE.y as usize {
            let source = y * SIZE.x as usize * 4;
            let target = (y * output_size.x as usize + index * SIZE.x as usize) * 4;
            let bytes = SIZE.x as usize * 4;
            if composed[target..target + bytes] != rgba[source..source + bytes] {
                return Err("GPU image composition changed diagnostic pixels".into());
            }
        }
    }
    write_png(&path, output_size, &composed)?;
    eprintln!(
        "Saved {}x{} GPU-generated diagnostic preview to {}. Three two-view submissions reused storage without ordinary-frame readback. Validated {} final hits, surface records, colors and status words.",
        output_size.x,
        output_size.y,
        path.display(),
        COUNT * 2
    );
    Ok(())
}
