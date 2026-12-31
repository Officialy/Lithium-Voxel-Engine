//! Explicit blocking checks on the same frame, scene switches and edits as
//! the windowed showcase. Readback and PNG encoding stay out of normal draws.

use crate::{
    Result,
    camera::Pose,
    cm_capture,
    edit::{Action, Loaded, WORK},
    frame::{self, Frame, Options},
    resolution::Preset,
    scenes::{self, ALL, Kind},
};
use glam::{IVec3, UVec2};
use lithium_core::cm_tree::{ExportWindow, Query, TreeSnapshot};
use lithium_render::{
    cm_gpu::{
        CmHit, CmStatus, CmSurfacePoint, DIAGNOSTIC_MALFORMED, Q12_TICKS_PER_CM, WideRayQ12,
        wide_material_pixel, wide_surface_point,
    },
    readback::{self, OFFSCREEN_FORMAT, OffscreenTarget},
};
use std::path::Path;

const SIZE: UVec2 = UVec2::new(321, 181);
const SMALL: UVec2 = UVec2::new(161, 91);
const HALF: i32 = Q12_TICKS_PER_CM as i32 / 2;

// Blocking readback only. Retain the staging buffers across motion pairs.
struct PacketCheck(wgpu::Buffer);

impl PacketCheck {
    fn new(device: &wgpu::Device, bytes: u64) -> Self {
        Self(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("showcase ray check"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        }))
    }

    fn map(&self, device: &wgpu::Device) -> Result<wgpu::BufferView> {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.0.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = tx.send(result);
        });
        device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        Ok(self.0.slice(..).get_mapped_range()?)
    }
}

fn compare_packets(compact: &[u8], full: &[u8]) -> Result<()> {
    let (origin, deltas) = compact.split_at_checked(32).ok_or("Short camera header")?;
    let (packets, trailing) = full.as_chunks::<48>();
    let (deltas, partial) = deltas.as_chunks::<16>();
    if packets.is_empty()
        || !trailing.is_empty()
        || !partial.is_empty()
        || packets.len() != deltas.len()
    {
        return Err("Incomplete camera image".into());
    }
    for (i, (packet, delta)) in packets.iter().zip(deltas).enumerate() {
        if &packet[..32] != origin || &packet[32..] != delta {
            return Err(format!("Camera packet mismatch at pixel {i}").into());
        }
    }
    Ok(())
}

pub(super) struct PairCheck {
    full: PacketCheck,
    compact: PacketCheck,
}

impl PairCheck {
    pub(super) fn new(device: &wgpu::Device, size: UVec2) -> Self {
        let n = u64::from(size.x) * u64::from(size.y);
        Self {
            full: PacketCheck::new(device, 48 * n),
            compact: PacketCheck::new(device, 32 + 16 * n),
        }
    }

    pub(super) fn compare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        expanded: &Frame,
        direct: &Frame,
        check_outputs: bool,
    ) -> Result<()> {
        let mut encoder = device.create_command_encoder(&Default::default());
        let a = &expanded.pass;
        let b = &direct.pass;
        a.copy_camera_packets(&mut encoder, &self.full.0)?;
        b.copy_direct_input(&mut encoder, &self.compact.0)?;
        queue.submit([encoder.finish()]);
        compare_packets(&self.compact.map(device)?, &self.full.map(device)?)?;
        self.full.0.unmap();
        self.compact.0.unmap();
        if check_outputs {
            let n = b.size().element_product() as usize;
            if cm_capture::hits(device, queue, a.hits_buffer(), n)?
                != cm_capture::hits(device, queue, b.hits_buffer(), n)?
            {
                return Err("Hit mismatch".into());
            }
            if cm_capture::records::<CmSurfacePoint>(device, queue, a.points_buffer(), n)?
                != cm_capture::records::<CmSurfacePoint>(device, queue, b.points_buffer(), n)?
            {
                return Err("Surface mismatch".into());
            }
            if readback::read_texture_rgba8(device, queue, a.color_texture())?
                != readback::read_texture_rgba8(device, queue, b.color_texture())?
                || readback::read_texture_u32(device, queue, a.status_texture())?
                    != readback::read_texture_u32(device, queue, b.status_texture())?
            {
                return Err("Material mismatch".into());
            }
        }
        Ok(())
    }
}

// Pose::pick selects (width / 2, height / 2). Halving the pixel count
// would select the left edge of the middle row at even heights.
fn centre_index(size: UVec2) -> usize {
    let [x, y] = (size / 2).to_array();
    (y * size.x + x) as usize
}

#[derive(PartialEq)]
struct Shot {
    size: UVec2,
    hits: Vec<CmHit>,
    rgba: Vec<u8>,
}

impl Shot {
    fn centre(&self) -> CmHit {
        self.hits[centre_index(self.size)]
    }
}

/// Check every output pixel, and the CPU traversal at a deterministic
/// subset including the centre, first occupied pixel and both end pixels.
pub(super) fn run(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path) -> Result<()> {
    let mut loaded = Loaded::build(ALL[0], vec![])?;
    let mut gallery = Gallery::new(device, queue, dir, &loaded)?;
    let mut near = None;
    for (index, kind) in ALL.into_iter().enumerate() {
        if index != 0 {
            loaded = Loaded::build(kind, vec![])?;
            gallery.install(&loaded)?;
        }
        let label = format!("{:02}-{kind:?}", index + 1).to_ascii_lowercase();
        let pose = Pose::look_at(loaded.scene.eye, loaded.scene.target);
        let shot = gallery.draw(&loaded, pose, SIZE, Options::default(), &label)?;
        match kind {
            Kind::Plane => {
                for radius in [5000, 1000, 200] {
                    gallery.draw(
                        &loaded,
                        scenes::orbit(radius),
                        SIZE,
                        Options::default(),
                        &format!("01-orbit-{radius}"),
                    )?;
                }
                gallery.brush(&mut loaded)?;
                near = Some(shot);
            }
            Kind::FarPlane if near.as_ref() != Some(&shot) => {
                return Err("B09 translation changed the plane hits or final image".into());
            }
            Kind::Building => gallery.controls(&loaded, pose, &shot)?,
            Kind::Destruction => gallery.structural(&mut loaded, pose, &shot)?,
            _ => {}
        }
    }
    eprintln!(
        "Showcase verified {} scenes, {} views, {} pixels and {} CPU rays",
        ALL.len(),
        gallery.views,
        gallery.pixels,
        gallery.samples
    );
    Ok(())
}

/// Trace B06 at the admitted HD sizes in one frame owner. Keep only the
/// small baseline for the exact comparison after shrinking.
pub(super) fn run_hd(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path) -> Result<()> {
    let loaded = Loaded::build(Kind::Destruction, vec![])?;
    let pose = Pose::look_at(loaded.scene.eye, loaded.scene.target);
    let mut gallery = Gallery::new(device, queue, dir, &loaded)?;
    let options = Options::default();
    let initial = gallery.draw(&loaded, pose, SIZE, options, "09-initial")?;
    for (preset, surface, label) in [
        (Preset::HD, UVec2::new(1920, 1080), "09-1080p"),
        (Preset::QHD, UVec2::new(2560, 1440), "09-1440p"),
    ] {
        if preset == Preset::QHD
            && let Err(reason) = preset.check(&device.limits())
        {
            eprintln!("Skipped 1440p on software Vulkan. {reason}");
            continue;
        }
        let size = preset.internal(surface);
        if size != surface {
            return Err(format!("{label} expected a native {surface} frame, got {size}").into());
        }
        gallery.draw(&loaded, pose, size, options, label)?;
    }
    let slots = gallery.frame.pass.capacity();
    let packets = gallery.frame.deltas.capacity();
    let restored = gallery.draw(&loaded, pose, SIZE, options, "09-restored")?;
    if restored != initial {
        return Err("B06 hits or image changed after resizing through HD".into());
    }
    if gallery.frame.pass.capacity() != slots || gallery.frame.deltas.capacity() != packets {
        return Err("Shrinking the HD frame discarded reserved slots".into());
    }
    eprintln!(
        "Showcase HD verified {} views, {} pixels and {} CPU rays",
        gallery.views, gallery.pixels, gallery.samples
    );
    Ok(())
}

struct Gallery<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    dir: &'a Path,
    frame: Frame,
    packet_key: Option<(ExportWindow, UVec2, Pose)>,
    image_dirty: bool,
    views: usize,
    pixels: usize,
    samples: usize,
}

impl<'a> Gallery<'a> {
    fn new(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        dir: &'a Path,
        loaded: &Loaded,
    ) -> Result<Self> {
        let pose = Pose::look_at(loaded.scene.eye, loaded.scene.target);
        Ok(Self {
            device,
            queue,
            dir,
            frame: Frame::new(device, OFFSCREEN_FORMAT, loaded, SIZE, pose, true)?,
            packet_key: None,
            image_dirty: true,
            views: 0,
            pixels: 0,
            samples: 0,
        })
    }

    fn install(&mut self, loaded: &Loaded) -> Result<()> {
        self.frame.install(self.device, loaded, &loaded.export()?)?;
        self.image_dirty = true;
        if self
            .frame
            .can_pick(Pose::look_at(loaded.scene.eye, loaded.scene.target))
        {
            return Err("Unpresented scene accepted a pick".into());
        }
        Ok(())
    }

    fn edit(&mut self, loaded: &mut Loaded, pose: Pose, action: Action) -> Result<()> {
        let ray = pose.pick(loaded.scene.window, self.frame.pass.size())?;
        loaded.apply(loaded.prepare(action, &ray)?)?;
        self.install(loaded)
    }

    fn draw(
        &mut self,
        loaded: &Loaded,
        pose: Pose,
        size: UVec2,
        options: Options,
        label: &str,
    ) -> Result<Shot> {
        let (device, queue) = (self.device, self.queue);
        let target = OffscreenTarget::new(device, size);
        let cpu = self
            .frame
            .draw((device, queue), &target.view, size, pose, options, None)?;
        let frame = &self.frame;
        let pass = &frame.pass;
        let count = (size.x * size.y) as usize;
        let centre = centre_index(size);
        let window = loaded.scene.window;
        let key = (window, size, pose);
        let changed = self.packet_key != Some(key);
        let bytes = if changed { count * 16 + 32 } else { 0 };
        if cpu.bytes != bytes || cpu.retraced != (changed || self.image_dirty) {
            return Err(format!("{label} unexpected ray upload or trace reuse").into());
        }
        self.packet_key = Some(key);
        self.image_dirty = false;
        let snapshot = loaded.snapshot();
        let pick = pose.pick(window, size)?;
        if !frame.can_pick(pose)
            || pass.size() != size
            || pass.capacity() < count
            || frame.deltas.len() != count
            || pass.input_capacity_bytes() != 32 + 16 * pass.capacity() as u64
            || frame.upload.window() != window
            || frame.upload.registry() != snapshot.registry()
            || frame.upload.revision() != snapshot.revision()
        {
            return Err(
                format!("{label} unexpected trace source, image size or centre ray").into(),
            );
        }

        let mut packets = Vec::with_capacity(count);
        pose.fill_reference(window, size, WORK, &mut packets)?;
        if packets[centre] != WideRayQ12::from_exact(window, &pick, WORK)? {
            return Err(format!("{label} incorrect centre packet").into());
        }
        {
            let check = PacketCheck::new(device, 32 + count as u64 * 16);
            let mut encoder = device.create_command_encoder(&Default::default());
            pass.copy_direct_input(&mut encoder, &check.0)?;
            queue.submit([encoder.finish()]);
            compare_packets(&check.map(device)?, bytemuck::cast_slice(&packets))
                .map_err(|e| format!("{label}: {e}"))?;
            check.0.unmap();
        }
        let hits = cm_capture::hits(device, queue, pass.hits_buffer(), count)?;
        let points =
            cm_capture::records::<CmSurfacePoint>(device, queue, pass.points_buffer(), count)?;
        let colors = readback::read_texture_rgba8(device, queue, pass.color_texture())?;
        let flags = readback::read_texture_u32(device, queue, pass.status_texture())?;
        let rgba = target.read_rgba(device, queue)?;
        if [hits.len(), points.len(), flags.len()]
            .into_iter()
            .any(|n| n != count)
            || colors.len() != count * 4
            || rgba.len() != count * 4
        {
            return Err(format!("{label} incomplete image readback").into());
        }
        let table = frame::table(loaded.kind, &frame.upload);
        let mut occupied = 0_usize;
        let mut samples = 0;
        for (i, &hit) in hits.iter().enumerate() {
            let packet = packets[i];
            let point = wide_surface_point(packet, hit);
            let pixel = wide_material_pixel(hit, point, &table);
            if !matches!(hit.kind(), Some(CmStatus::Hit | CmStatus::Miss))
                || !(1..=WORK).contains(&hit.probes)
                || packet.work() != WORK
                || hit.pad != 0
                || hit.t_den == 0
                || (hit.kind() == Some(CmStatus::Miss)
                    && (hit.material, hit.t_num, hit.t_den, hit.normal) != (0, 0, 1, [0; 3]))
                || point.status != hit.status
                || point != points[i]
                || pixel.status_flags & DIAGNOSTIC_MALFORMED != 0
                || pixel.status_flags != flags[i]
                || pixel.rgba != colors[4 * i..4 * i + 4]
            {
                return Err(format!(
                    "{label} invalid hit, surface or material at pixel {i}: {hit:?}"
                )
                .into());
            }
            let solid = hit.kind() == Some(CmStatus::Hit);
            if i.is_multiple_of(257) || i == centre || i == count - 1 || (solid && occupied == 0) {
                check_ray(&snapshot, window, packet, hit)
                    .map_err(|e| format!("{label} pixel {i}: {e}"))?;
                samples += 1;
            }
            occupied += usize::from(solid);
        }
        if occupied == 0 {
            return Err(format!("{label} has no visible geometry").into());
        }
        readback::write_png(&self.dir.join(format!("{label}.png")), size, &rgba)?;
        self.views += 1;
        self.samples += samples;
        self.pixels += count;
        eprintln!(
            "Showcase {label} {}x{} hits={occupied} CPU rays={samples}",
            size.x, size.y
        );
        Ok(Shot { size, hits, rgba })
    }

    fn controls(&mut self, loaded: &Loaded, pose: Pose, initial: &Shot) -> Result<()> {
        let outside = Pose {
            ticks: IVec3::ZERO,
            ..pose
        };
        let target = OffscreenTarget::new(self.device, SIZE);
        let reticle = Options {
            crosshair: true,
            ..Options::default()
        };
        if self
            .frame
            .draw(
                (self.device, self.queue),
                &target.view,
                SIZE,
                outside,
                reticle,
                None,
            )
            .is_ok()
        {
            return Err("showcase accepted an eye on the window boundary".into());
        }
        // A failed fill clears the host packet vector, forcing a fresh upload.
        self.packet_key = None;
        let recovered = self.draw(loaded, pose, SIZE, reticle, "04-reticle")?;
        let centre = 4 * centre_index(initial.size);
        if recovered.hits != initial.hits
            || recovered.rgba == initial.rgba
            || recovered.rgba[centre..centre + 4] != initial.rgba[centre..centre + 4]
        {
            return Err("camera recovery or reticle obscured the centre pick".into());
        }
        for (mode, label) in [(1, "04-albedo"), (2, "04-normals"), (3, "04-probes")] {
            let options = Options {
                mode,
                ..Options::default()
            };
            let shot = self.draw(loaded, pose, SIZE, options, label)?;
            if shot.hits != initial.hits || shot.rgba == initial.rgba {
                return Err(format!("{label} must change only the presentation").into());
            }
        }
        let mut moved = pose;
        moved.lens.yaw += 0.12;
        if self.frame.can_pick(moved) {
            return Err("Unpresented camera accepted a pick".into());
        }
        let turned = self.draw(loaded, moved, SIZE, Options::default(), "04-turn")?;
        if turned.hits == initial.hits || turned.rgba == initial.rgba {
            return Err("turning did not update the building".into());
        }
        self.draw(
            loaded,
            pose,
            UVec2::new(401, 225),
            Options::default(),
            "04-grow",
        )?;
        let capacity = self.frame.pass.capacity();
        self.draw(loaded, pose, SMALL, Options::default(), "04-shrink")?;
        if self.frame.pass.capacity() != capacity
            || self.draw(loaded, pose, SIZE, Options::default(), "04-reset")? != *initial
        {
            return Err("camera reset after resize did not restore the building".into());
        }
        Ok(())
    }

    fn brush(&mut self, loaded: &mut Loaded) -> Result<()> {
        // Place the eye ten centimetres above the middle of a top-layer cell.
        let mut pose = Pose::look_at([6160, 2570, 6160], [6160, 2560, 6160]);
        pose.ticks += IVec3::new(HALF, 0, HALF);
        let start = self.draw(loaded, pose, SMALL, Options::default(), "01-cell")?;
        let brush = |material| Action::Brush { width: 1, material };
        self.edit(loaded, pose, brush(0))?;
        let hole = self.draw(loaded, pose, SMALL, Options::default(), "01-remove")?;
        if hole.centre().cell == start.centre().cell || hole.rgba == start.rgba {
            return Err("one-centimetre brush missed the centre pixel".into());
        }
        self.edit(loaded, pose, brush(start.centre().material.try_into()?))?;
        if self.draw(loaded, pose, SMALL, Options::default(), "01-place")? != start {
            return Err("one-centimetre placement did not restore the plane".into());
        }
        Ok(())
    }

    fn structural(&mut self, loaded: &mut Loaded, pose: Pose, initial: &Shot) -> Result<()> {
        let base = scenes::destruction_window()?.anchor_cm();
        let start = loaded.scene.window.anchor_cm();
        let bore: [i32; 3] =
            std::array::from_fn(|i| (base[i] + scenes::DRILL[i] - start[i]) as i32);
        let [x, y, z] = bore;
        let mut close = Pose::look_at([x, y, z - 12], bore);
        close.ticks += IVec3::new(HALF, HALF, 0);
        let wall = self.draw(loaded, close, SIZE, Options::default(), "09-wall")?;
        self.edit(loaded, close, Action::Drill)?;
        let hole = self.draw(loaded, close, SIZE, Options::default(), "09-drill")?;
        if wall.centre().cell != bore || hole.centre().cell == bore || hole.rgba == wall.rgba {
            return Err("B06 drill did not open the front wall".into());
        }
        let drilled = self.draw(loaded, pose, SIZE, Options::default(), "09-drilled")?;
        self.edit(loaded, pose, Action::Cut)?;
        let cut = self.draw(loaded, pose, SIZE, Options::default(), "09-cut")?;
        let highlight = Options {
            split: true,
            ..Options::default()
        };
        let split = self.draw(loaded, pose, SIZE, highlight, "09-split")?;
        if !loaded.state.split
            || cut.hits == drilled.hits
            || cut.rgba == drilled.rgba
            || split.hits != cut.hits
            || split.rgba == cut.rgba
        {
            return Err("B06 cut or structural highlight failed".into());
        }
        self.edit(loaded, pose, Action::Cut)?;
        if self.draw(loaded, pose, SIZE, highlight, "09-joined")? != drilled {
            return Err("B06 partition repair did not restore the drilled state".into());
        }
        self.edit(loaded, pose, Action::Drill)?;
        if self.draw(loaded, pose, SIZE, Options::default(), "09-restored")? != *initial
            || self.draw(loaded, close, SIZE, Options::default(), "09-repaired")? != wall
        {
            return Err("B06 wall repair did not restore the original views".into());
        }
        Ok(())
    }
}

fn check_ray(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    packet: WideRayQ12,
    gpu: CmHit,
) -> Result<()> {
    let ray = packet.to_exact(window)?;
    let used = gpu.probes as usize;
    if snapshot.raycast(&ray, used - 1) != Query::BudgetExceeded {
        return Err("CPU resolved with fewer probes".into());
    }
    match snapshot.raycast(&ray, used) {
        Query::Ready(None) if gpu.kind() == Some(CmStatus::Miss) => Ok(()),
        Query::Ready(Some(hit)) => {
            let global: [i64; 3] =
                std::array::from_fn(|i| window.anchor_cm()[i] + i64::from(gpu.cell[i]));
            let normal = hit
                .faces
                .map_or([0; 3], |faces| faces.normals().map(i32::from));
            if gpu.kind() != Some(CmStatus::Hit)
                || global != hit.cell.cm()
                || gpu.material != u32::from(hit.material)
                || gpu.normal != normal
            {
                return Err(format!("CPU hit {hit:?} differs from {gpu:?}").into());
            }
            // Cross-multiply every entry face on the packet's exact tick grid.
            let q = i64::from(Q12_TICKS_PER_CM);
            for (i, n) in normal.into_iter().enumerate().filter(|(_, n)| *n != 0) {
                let start = i64::from(packet.cell()[i]) * q + i64::from(packet.fraction_q12()[i]);
                let face = (i64::from(gpu.cell[i]) + i64::from(n > 0)) * q;
                if (face - start) * i64::from(gpu.t_den)
                    != i64::from(packet.displacement_q12()[i]) * i64::from(gpu.t_num)
                {
                    return Err("CPU entry parameter differs from the GPU".into());
                }
            }
            Ok(())
        }
        other => Err(format!("CPU result {other:?} disagrees with {gpu:?}").into()),
    }
}

#[test]
fn centre_pick_uses_both_coordinates_on_odd_and_even_images() {
    assert_eq!(centre_index(SIZE), 90 * 321 + 160);
    assert_eq!(centre_index(UVec2::new(1920, 1080)), 540 * 1920 + 960);
    assert_eq!(centre_index(UVec2::new(2560, 1440)), 720 * 2560 + 1280);
}
