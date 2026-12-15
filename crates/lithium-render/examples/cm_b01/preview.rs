//! Full B01/B09 wide preview on CPU Vulkan. Every orbit view is traced
//! through two retained native-Int64 batches and surface passes, one per
//! anchor. Every pixel is compared with the CPU tree before images are saved.

use super::{Result, Scene, WORK, cm_software, rays};
use glam::UVec2;
use image::{ImageFormat, Rgb, RgbImage};
use lithium_core::cm_tree::{Query, SnapshotExport};
use lithium_render::cm_gpu::{
    CmHit, CmStatus, CmSurfacePoint, WideQ12Batch, WideRayQ12, WideSnapshotGpu, WideSurfacePass,
    wide_surface_point,
};
use std::path::Path;

// Six times the 33 × 19 verification views; 22,572 rays per view.
const SIZE: UVec2 = UVec2::new(198, 114);
const COUNT: usize = (SIZE.x * SIZE.y) as usize;

/// One anchor's retained GPU state and explicit capture buffers.
struct Lane {
    batch: WideQ12Batch,
    pass: WideSurfacePass,
    hits: wgpu::Buffer,
    points: wgpu::Buffer,
}

impl Lane {
    fn new(device: &wgpu::Device, snapshot: &WideSnapshotGpu) -> Result<Self> {
        let batch = WideQ12Batch::new(device, snapshot, COUNT, COUNT)?;
        let pass = WideSurfacePass::new(device, &batch)?;
        let capture = |label, bytes| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        };
        Ok(Self {
            batch,
            pass,
            hits: capture("B01 hit capture", COUNT as u64 * 48),
            points: capture("B01 point capture", COUNT as u64 * 32),
        })
    }

    fn record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        packets: &[WideRayQ12],
    ) -> Result<()> {
        let receipt = self
            .pass
            .write_and_record(&mut self.batch, queue, encoder, packets)?;
        if receipt.count() != COUNT {
            return Err("wide preview recorded a partial view".into());
        }
        let (hits, points) = (self.hits.size(), self.points.size());
        encoder.copy_buffer_to_buffer(self.batch.hits_buffer(), 0, &self.hits, 0, hits);
        encoder.copy_buffer_to_buffer(self.pass.points_buffer(), 0, &self.points, 0, points);
        Ok(())
    }

    // Copy into caller-owned vectors, reusing their storage across views.
    fn read(
        &self,
        device: &wgpu::Device,
        hits: &mut Vec<CmHit>,
        points: &mut Vec<CmSurfacePoint>,
    ) -> Result<()> {
        for buffer in [&self.hits, &self.points] {
            buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        }
        device.poll(wgpu::PollType::wait_indefinitely())?;
        hits.clear();
        points.clear();
        let view = self.hits.slice(..).get_mapped_range()?;
        hits.extend(
            view.as_chunks::<48>()
                .0
                .iter()
                .map(|bytes| bytemuck::pod_read_unaligned::<CmHit>(bytes)),
        );
        drop(view);
        let view = self.points.slice(..).get_mapped_range()?;
        points.extend(
            view.as_chunks::<32>()
                .0
                .iter()
                .map(|bytes| bytemuck::pod_read_unaligned::<CmSurfacePoint>(bytes)),
        );
        drop(view);
        self.hits.unmap();
        self.points.unmap();
        Ok(())
    }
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

fn shade(hit: CmHit) -> Rgb<u8> {
    let palette = [[0, 0, 0], [161, 120, 82], [125, 139, 96], [118, 182, 92]];
    match hit.kind() {
        Some(CmStatus::Hit) => {
            let light = match hit.normal {
                [_, 1, _] => 1.0,
                [0, 0, 0] => 0.9,
                [x, _, z] => 0.55 + 0.15 * f64::from(-x.min(0)) + 0.1 * f64::from(-z.min(0)),
            };
            let base = palette
                .get(hit.material as usize)
                .copied()
                .unwrap_or([255, 0, 255]);
            Rgb(base.map(|c| (f64::from(c) * light).round() as u8))
        }
        Some(CmStatus::Miss) => Rgb([150, 190, 230]),
        _ => Rgb([255, 0, 255]),
    }
}

// Signed faces: X red, Y green, Z blue; minimum faces are darker.
fn diagnostic(hit: CmHit) -> Rgb<u8> {
    if hit.kind() != Some(CmStatus::Hit) {
        return Rgb([0, 0, 0]);
    }
    let channel = |n: i32| match n {
        1 => 255,
        -1 => 120,
        _ => 0,
    };
    let [x, y, z] = hit.normal.map(channel);
    if [x, y, z] == [0; 3] {
        Rgb([255, 255, 255])
    } else {
        Rgb([x, y, z])
    }
}

/// Render and verify all prescribed views, then save two sheets per radius.
pub(super) fn run(
    near: &Scene,
    far: &Scene,
    a: &SnapshotExport,
    b: &SnapshotExport,
    words: usize,
    out: &Path,
) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let (device, queue) = cm_software::software_device(wgpu::Features::SHADER_INT64)?;
    let near_gpu = WideSnapshotGpu::new(&device, a, words)?;
    let far_gpu = near_gpu.with_snapshot(&device, b, words)?;
    let mut lanes = [
        Lane::new(&device, &near_gpu)?,
        Lane::new(&device, &far_gpu)?,
    ];
    let mut packets = Vec::with_capacity(COUNT);
    let mut far_packets = Vec::with_capacity(COUNT);
    let (mut hits, mut points) = (Vec::with_capacity(COUNT), Vec::with_capacity(COUNT));
    let (mut far_hits, mut far_points) = (Vec::with_capacity(COUNT), Vec::with_capacity(COUNT));
    let mut views = 0;
    for radius in [200, 1000, 5000] {
        let mut shaded = RgbImage::new(4 * SIZE.x, 2 * SIZE.y);
        let mut faces = RgbImage::new(4 * SIZE.x, 2 * SIZE.y);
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
            lanes[0].read(&device, &mut hits, &mut points)?;
            lanes[1].read(&device, &mut far_hits, &mut far_points)?;
            if hits != far_hits || points != far_points {
                return Err("B09 changed wide records or points".into());
            }
            for (i, (&packet, &hit)) in packets.iter().zip(&hits).enumerate() {
                if points[i] != wide_surface_point(packet, hit) {
                    return Err(format!("wide point differs at {i}: {:?}", points[i]).into());
                }
                verify_pixel(near, packet, hit, &mut totals)?;
                let x = (index as u32 % 4) * SIZE.x + i as u32 % SIZE.x;
                let y = (index as u32 / 4) * SIZE.y + i as u32 / SIZE.x;
                shaded.put_pixel(x, y, shade(hit));
                faces.put_pixel(x, y, diagnostic(hit));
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
        shaded.save_with_format(
            out.join(format!("b01-r{radius}-shaded.png")),
            ImageFormat::Png,
        )?;
        faces.save_with_format(
            out.join(format!("b01-r{radius}-faces.png")),
            ImageFormat::Png,
        )?;
    }
    eprintln!(
        "B01/B09 wide preview: {views} views, {} pixels identical at both anchors",
        views * COUNT
    );
    Ok(())
}
