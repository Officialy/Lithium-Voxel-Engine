//! Full B01/B09 wide preview. Every orbit view is traced through two
//! retained native-Int64 material passes and diagnostic images, one per
//! anchor. Every record, point and pixel is compared across anchors and with
//! the CPU references before the GPU images are saved.

use super::gpu::Target;
use super::{Prepared, Result, Scene, WORK, rays};
use glam::UVec2;
use image::{ImageFormat, RgbaImage};
use lithium_core::cm_tree::Query;
use lithium_render::cm_gpu::{
    CmDiagnostic, CmHit, CmMaterialTable, CmStatus, CmSurfacePoint, DiagnosticPalette,
    WideMaterialPass, WideRayQ12, WideSnapshotGpu, diagnostic_pixel, wide_material_pixel,
    wide_surface_point,
};
use std::path::Path;

// Six times the 33 × 19 verification views; 22,572 rays per view.
const SIZE: UVec2 = UVec2::new(198, 114);
const COUNT: usize = (SIZE.x * SIZE.y) as usize;
// Texture copies need 256-byte rows: 198 four-byte texels pad to 1,024.
const ROW_BYTES: u32 =
    (SIZE.x * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;

// Opaque colours for the plane's three layers; ID 3 is the grass top.
fn colors() -> DiagnosticPalette {
    let mut colors = [[255, 0, 255, 255]; 256];
    colors[0] = [0; 4];
    colors[1] = [161, 120, 82, 255];
    colors[2] = [125, 139, 96, 255];
    colors[3] = [118, 182, 92, 255];
    colors
}

/// One view's records and both images, read back from one lane.
#[derive(Default, PartialEq)]
struct View {
    hits: Vec<CmHit>,
    points: Vec<CmSurfacePoint>,
    material: Vec<[u8; 4]>,
    material_flags: Vec<u32>,
    diagnostic: Vec<[u8; 4]>,
    diagnostic_flags: Vec<u32>,
}

/// One anchor's retained GPU state and explicit capture buffers.
struct Lane {
    pass: WideMaterialPass,
    diagnostic: CmDiagnostic,
    captures: [wgpu::Buffer; 6],
}

impl Lane {
    fn new(
        device: &wgpu::Device,
        snapshot: &WideSnapshotGpu,
        table: &CmMaterialTable,
    ) -> Result<Self> {
        let pass = WideMaterialPass::new(device, snapshot, table, SIZE, COUNT)?;
        let diagnostic =
            CmDiagnostic::new(device, pass.hits_buffer(), COUNT, SIZE, &colors(), COUNT)?;
        let image = u64::from(ROW_BYTES) * u64::from(SIZE.y);
        let sizes = [
            48 * COUNT as u64,
            32 * COUNT as u64,
            image,
            image,
            image,
            image,
        ];
        let captures = sizes.map(|size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("B01 preview capture"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        Ok(Self {
            pass,
            diagnostic,
            captures,
        })
    }

    fn record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        packets: &[WideRayQ12],
    ) -> Result<()> {
        let receipt = self.pass.write_and_record(queue, encoder, packets)?;
        if receipt.count() != COUNT {
            return Err("wide preview recorded a partial view".into());
        }
        self.diagnostic.record(encoder, COUNT)?;
        let [hits, points, images @ ..] = &self.captures;
        encoder.copy_buffer_to_buffer(self.pass.hits_buffer(), 0, hits, 0, hits.size());
        encoder.copy_buffer_to_buffer(self.pass.points_buffer(), 0, points, 0, points.size());
        let textures = [
            self.pass.color_texture(),
            self.pass.status_texture(),
            self.diagnostic.color_texture(),
            self.diagnostic.status_texture(),
        ];
        for (texture, buffer) in textures.into_iter().zip(images) {
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(ROW_BYTES),
                        rows_per_image: Some(SIZE.y),
                    },
                },
                texture.size(),
            );
        }
        Ok(())
    }

    // Copy into a caller-owned view, reusing its storage across views.
    fn read(&self, device: &wgpu::Device, view: &mut View) -> Result<()> {
        for buffer in &self.captures {
            buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        }
        device.poll(wgpu::PollType::wait_indefinitely())?;
        let [
            hits,
            points,
            material,
            material_flags,
            diagnostic,
            diagnostic_flags,
        ] = &self.captures;
        read_records(hits, &mut view.hits)?;
        read_records(points, &mut view.points)?;
        read_rows(material, &mut view.material)?;
        read_rows(material_flags, &mut view.material_flags)?;
        read_rows(diagnostic, &mut view.diagnostic)?;
        read_rows(diagnostic_flags, &mut view.diagnostic_flags)?;
        for buffer in &self.captures {
            buffer.unmap();
        }
        Ok(())
    }
}

fn read_records<T: bytemuck::Pod>(buffer: &wgpu::Buffer, out: &mut Vec<T>) -> Result<()> {
    let view = buffer.slice(..).get_mapped_range()?;
    out.clear();
    out.extend(
        view.chunks_exact(size_of::<T>())
            .map(bytemuck::pod_read_unaligned::<T>),
    );
    Ok(())
}

// Four-byte texels from padded rows, in row-major pixel order.
fn read_rows<T: bytemuck::Pod>(buffer: &wgpu::Buffer, out: &mut Vec<T>) -> Result<()> {
    let view = buffer.slice(..).get_mapped_range()?;
    out.clear();
    for row in view.as_chunks::<{ ROW_BYTES as usize }>().0 {
        out.extend(
            row[..4 * SIZE.x as usize]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|texel| bytemuck::pod_read_unaligned::<T>(texel)),
        );
    }
    Ok(())
}

#[derive(Default)]
struct Totals {
    hits: usize,
    misses: usize,
    oracle: usize,
    probes: u64,
    max_probes: u32,
}

/// Compare one GPU record with the CPU tree and, where it applies, the
/// plane oracle. The CPU must resolve with exactly the GPU's probe count.
fn verify_pixel(scene: &Scene, packet: WideRayQ12, hit: CmHit, totals: &mut Totals) -> Result<()> {
    let exact = packet.to_exact(scene.window)?;
    let probes = hit.probes as usize;
    let cpu = scene.tree.raycast(&exact, probes);
    if probes == 0 || scene.tree.raycast(&exact, probes - 1) != Query::BudgetExceeded {
        return Err(format!("wide preview probe count differs: {hit:?}").into());
    }
    let anchor = scene.window.anchor_cm();
    let same = match (hit.kind(), cpu) {
        (Some(CmStatus::Miss), Query::Ready(None)) => {
            totals.misses += 1;
            true
        }
        (Some(CmStatus::Hit), Query::Ready(Some(cpu))) => {
            totals.hits += 1;
            let normal = cpu.faces.map_or([0; 3], |f| f.normals().map(i32::from));
            cpu.material == 3
                && u32::from(cpu.material) == hit.material
                && normal == hit.normal
                && cpu.cell.cm() == std::array::from_fn(|i| anchor[i] + i64::from(hit.cell[i]))
        }
        _ => false,
    };
    if !same {
        return Err(format!("wide preview differs from the CPU tree: {hit:?} {cpu:?}").into());
    }
    // The oracle covers downward segments whose horizontal endpoints stay
    // strictly inside the footprint; other pixels rely on the CPU tree.
    let segment = rays::Segment {
        start: std::array::from_fn(|i| {
            i64::from(packet.cell()[i]) * 4096 + i64::from(packet.fraction_q12()[i])
        }),
        delta: packet.displacement_q12(),
    };
    if let Ok(entry) = segment.entry() {
        let ok = match entry {
            None => hit.kind() == Some(CmStatus::Miss),
            Some(entry) => {
                hit.cell.map(i64::from) == entry.cell
                    && u64::from(hit.t_num) * u64::from(entry.den)
                        == u64::from(hit.t_den) * u64::from(entry.num)
            }
        };
        if !ok {
            return Err(format!("wide preview differs from the plane oracle: {hit:?}").into());
        }
        totals.oracle += 1;
    }
    totals.probes += u64::from(hit.probes);
    totals.max_probes = totals.max_probes.max(hit.probes);
    Ok(())
}

/// Render and verify all prescribed views on `target`, then save the GPU
/// material and diagnostic sheets per radius.
pub(super) fn run(target: &Target, prepared: &Prepared, out: &Path) -> Result<()> {
    let Prepared {
        near,
        far,
        a,
        b,
        words,
    } = prepared;
    std::fs::create_dir_all(out)?;
    let (device, queue) = target.device()?;
    let near_gpu = WideSnapshotGpu::new(&device, a, *words)?;
    let far_gpu = near_gpu.with_snapshot(&device, b, *words)?;
    let table = CmMaterialTable::new(a.registry(), colors());
    let palette = colors();
    let mut lanes = [
        Lane::new(&device, &near_gpu, &table)?,
        Lane::new(&device, &far_gpu, &table)?,
    ];
    let mut packets = Vec::with_capacity(COUNT);
    let mut far_packets = Vec::with_capacity(COUNT);
    let (mut view, mut far_view) = (View::default(), View::default());
    let mut views = 0;
    for radius in [200, 1000, 5000] {
        let mut material = RgbaImage::new(4 * SIZE.x, 2 * SIZE.y);
        let mut faces = RgbaImage::new(4 * SIZE.x, 2 * SIZE.y);
        let mut totals = Totals::default();
        for (index, azimuth) in rays::AZIMUTHS.into_iter().enumerate() {
            let cameras = [near, far].map(|s| rays::perspective(s.window, radius, azimuth, SIZE));
            let [near_camera, far_camera] = cameras;
            let (near_camera, far_camera) = (near_camera?, far_camera?);
            packets.clear();
            far_packets.clear();
            for y in 0..SIZE.y {
                for x in 0..SIZE.x {
                    let pixel = UVec2::new(x, y);
                    packets.push(near_camera.sample(pixel, WORK)?.input);
                    far_packets.push(far_camera.sample(pixel, WORK)?.input);
                }
            }
            if packets != far_packets {
                return Err("B09 camera changed local packets".into());
            }
            let mut encoder = device.create_command_encoder(&Default::default());
            for lane in &mut lanes {
                lane.record(&queue, &mut encoder, &packets)?;
            }
            queue.submit([encoder.finish()]);
            lanes[0].read(&device, &mut view)?;
            lanes[1].read(&device, &mut far_view)?;
            if view != far_view || view.hits.len() != COUNT || view.material.len() != COUNT {
                return Err("B09 changed wide records, points or images".into());
            }
            for (i, (&packet, &hit)) in packets.iter().zip(&view.hits).enumerate() {
                let pixel = UVec2::new(i as u32 % SIZE.x, i as u32 / SIZE.x);
                let point = view.points[i];
                if point != wide_surface_point(packet, hit) {
                    return Err(format!("wide point differs at {i}: {point:?}").into());
                }
                let expected = wide_material_pixel(hit, point, &table);
                if (view.material[i], view.material_flags[i])
                    != (expected.rgba, expected.status_flags)
                {
                    return Err(format!("wide material differs at {i}: {hit:?}").into());
                }
                let expected = diagnostic_pixel(hit, pixel, &palette);
                if (view.diagnostic[i], view.diagnostic_flags[i])
                    != (expected.rgba, expected.status_flags)
                {
                    return Err(format!("wide diagnostic differs at {i}: {hit:?}").into());
                }
                verify_pixel(near, packet, hit, &mut totals)?;
                let x = (index as u32 % 4) * SIZE.x + pixel.x;
                let y = (index as u32 / 4) * SIZE.y + pixel.y;
                material.put_pixel(x, y, image::Rgba(view.material[i]));
                faces.put_pixel(x, y, image::Rgba(view.diagnostic[i]));
            }
            views += 1;
        }
        eprintln!(
            "preview radius_cm={radius} rays={} hits={} misses={} oracle={} probes={} max_probes={}",
            8 * COUNT,
            totals.hits,
            totals.misses,
            totals.oracle,
            totals.probes,
            totals.max_probes
        );
        material.save_with_format(
            out.join(format!("b01-r{radius}-material.png")),
            ImageFormat::Png,
        )?;
        faces.save_with_format(
            out.join(format!("b01-r{radius}-diagnostic.png")),
            ImageFormat::Png,
        )?;
    }
    eprintln!(
        "B01/B09 wide preview: {views} views, {} pixels identical at both anchors",
        views * COUNT
    );
    Ok(())
}
