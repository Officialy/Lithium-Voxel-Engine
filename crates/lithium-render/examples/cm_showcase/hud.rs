//! Cached overlay geometry. Text and glyph uploads are rebuilt on a HUD
//! change, independently of the much more frequent camera submissions.
use super::{
    edit::State,
    resolution::Preset,
    scenes::{ALL, Kind},
};
use egui::{Align2, Color32 as Color, FontId, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use glam::UVec2;
use winit::keyboard::KeyCode;

pub const SHORTCUTS: [KeyCode; 11] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
    KeyCode::KeyF,
];

const INK: Color = Color::from_rgb(244, 248, 246);
const SOFT: Color = Color::from_rgb(178, 199, 210);
const ACCENT: Color = Color::from_rgb(118, 241, 199);
const DARK: Color = Color::from_rgb(19, 34, 43);

#[derive(Clone, Copy)]
pub struct Info<'a> {
    pub scene: Kind,
    pub state: State,
    pub menu: bool,
    pub captured: bool,
    pub options: super::frame::Options,
    pub bytes: u64,
    pub internal: UVec2,
    pub preset: Preset,
    pub width: i64,
    pub edits: usize,
    pub material: u8,
    pub ms: Option<f32>,
    pub cpu: Option<super::frame::CpuTime>,
    pub notice: &'a str,
    pub pending: Option<Kind>,
}

pub struct Hud {
    context: egui::Context,
    renderer: egui_wgpu::Renderer,
    format: wgpu::TextureFormat,
    jobs: Vec<egui::ClippedPrimitive>,
    buttons: Vec<(Rect, KeyCode)>,
    pixels: f32,
    size: UVec2,
    pub dirty: bool,
}

impl Hud {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: egui_wgpu::Renderer::new(device, format, Default::default()),
            format,
            context: egui::Context::default(),
            jobs: vec![],
            buttons: vec![],
            pixels: 1.0,
            size: UVec2::ZERO,
            dirty: true,
        }
    }

    pub fn button(&self, cursor: Pos2) -> Option<KeyCode> {
        self.buttons
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(cursor / self.pixels))
            .map(|(_, key)| *key)
    }

    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        scale: f32,
        info: Info<'_>,
    ) {
        let texture = target.texture();
        let size = UVec2::new(texture.width(), texture.height());
        if self.format != texture.format() {
            *self = Self::new(device, texture.format());
        }
        // Keep all eleven scene buttons reachable on short windows.
        let pixels = scale
            .min(size.x as f32 / 812.0)
            .min(size.y as f32 / 584.0)
            .max(0.25);
        let changed = self.dirty || size != self.size || pixels != self.pixels;
        let mut encoder = device.create_command_encoder(&Default::default());
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: size.to_array(),
            pixels_per_point: pixels,
        };
        if changed {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(size.x as f32, size.y as f32) / pixels);
            let mut raw = egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            };
            raw.viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(pixels);
            let out = self.context.run_ui(raw, |ui| {
                self.buttons.clear();
                paint(ui.painter(), rect, info, &mut self.buttons);
            });
            self.pixels = out.pixels_per_point;
            self.size = size;
            self.jobs = self.context.tessellate(out.shapes, self.pixels);
            for (id, deltas) in &out.textures_delta.set {
                for delta in deltas {
                    self.renderer.update_texture(device, queue, *id, delta);
                }
            }
            let commands =
                self.renderer
                    .update_buffers(device, queue, &mut encoder, &self.jobs, &screen);
            debug_assert!(commands.is_empty(), "showcase HUD has no paint callbacks");
            self.dirty = false;
        }
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("showcase controls"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, &self.jobs, &screen);
        }
        queue.submit([encoder.finish()]);
    }
}

fn paint(p: &egui::Painter, screen: Rect, info: Info<'_>, buttons: &mut Vec<(Rect, KeyCode)>) {
    use KeyCode::*;
    let w = screen.width();
    let h = screen.height();
    let panel = |x, y, width, height| {
        let rect = Rect::from_min_size(pos2(x, y), vec2(width, height));
        p.rect_filled(rect, 11, Color::from_rgba_unmultiplied(12, 25, 34, 234));
        p.rect_stroke(
            rect,
            11,
            Stroke::new(1.0, Color::from_white_alpha(35)),
            StrokeKind::Inside,
        );
        rect
    };
    let text = |x, y, t: &str, size, color| {
        p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            t,
            FontId::proportional(size),
            color,
        );
    };
    let badge = |x, y, t: &str| {
        p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            t,
            FontId::monospace(12.0),
            ACCENT,
        );
    };
    let head = panel(18.0, 18.0, 276.0, 68.0);
    buttons.push((head, Tab));
    badge(34.0, 37.0, "LITHIUM  /  1 CM");
    text(34.0, 63.0, info.scene.name(), 20.0, INK);
    let tab = Rect::from_min_size(pos2(222.0, 33.0), vec2(56.0, 36.0));
    p.rect_filled(tab, 6, ACCENT);
    p.text(
        tab.center(),
        Align2::CENTER_CENTER,
        "TAB",
        FontId::monospace(14.0),
        DARK,
    );
    let stats = panel(w - 317.0, 18.0, 299.0, 68.0);
    buttons.push((stats, KeyV));
    let mode = ["SHADED", "ALBEDO", "NORMALS", "PROBES"][info.options.mode as usize];
    badge(
        w - 302.0,
        38.0,
        &format!(
            "V {mode}   I {}p   {} x {}",
            info.preset.size().y,
            info.internal.x,
            info.internal.y
        ),
    );
    let timing = info
        .ms
        .map(|ms| format!("{ms:.1} ms/frame"))
        .unwrap_or_else(|| "idle".to_owned());
    text(
        w - 302.0,
        62.0,
        &format!(
            "Scene  {:.1} KiB    /    {timing}",
            info.bytes as f64 / 1024.0
        ),
        15.0,
        INK,
    );
    if let Some(cpu) = info.cpu {
        let kind = if cpu.bytes > 0 {
            "NEW RAYS"
        } else if cpu.retraced {
            "RETRACE"
        } else {
            "REUSED IMAGE"
        };
        let x = w - 302.0;
        panel(w - 317.0, 94.0, 299.0, 90.0);
        badge(x, 114.0, &format!("F2  CPU SAMPLE   /   {kind}"));
        text(
            x,
            139.0,
            &format!(
                "Rays  {:.2} ms    /    Upload  {:.2} MiB",
                cpu.rays.as_secs_f64() * 1e3,
                cpu.bytes as f64 / 1048576.0
            ),
            15.0,
            INK,
        );
        text(
            x,
            163.0,
            &format!(
                "Stage rays  {:.2} ms    /    Submit  {:.2} ms",
                cpu.stage_trace.as_secs_f64() * 1e3,
                cpu.submit.as_secs_f64() * 1e3
            ),
            14.0,
            SOFT,
        );
    }
    let left = (w - 776.0) / 2.0;
    let dock = panel(left, h - 86.0, 776.0, 68.0);
    let state = info.state;
    let structural = info.scene == Kind::Destruction && !state.custom;
    let structural_text = if state.split {
        "2 wings"
    } else {
        "1 structure"
    };
    let tool = if structural {
        format!(
            "G  {}    X  {}    C  {}    /    {structural_text}",
            if state.drilled {
                "Repair bore"
            } else {
                "Drill"
            },
            if state.split { "Rejoin" } else { "Split" },
            if info.options.split {
                "Colour on"
            } else {
                "Colour off"
            }
        )
    } else if matches!(info.scene, Kind::Plane | Kind::FarPlane) {
        format!(
            "O  Orbit presets    /    50 m   10 m   2 m    /    {} edits",
            info.edits
        )
    } else {
        format!(
            "Z  Undo     Backspace  Reset     /     {} edits",
            info.edits
        )
    };
    badge(
        left + 16.0,
        h - 66.0,
        &format!("{} CM BRUSH   /   ID {:03}", info.width, info.material),
    );
    text(left + 235.0, h - 66.0, &tool, 15.0, INK);
    text(
        left + 16.0,
        h - 39.0,
        if info.captured {
            "WASD  Fly      Q / E  Height      Wheel  Size      Left  Remove      Right  Place      Middle  Sample      Esc  Release"
        } else {
            "Click to look    WASD  Fly    R  Camera    Z  Undo    Backspace  Reset    F2  CPU    F11  Fullscreen    H  Hide    Tab  Scenes"
        },
        14.0,
        SOFT,
    );
    if let Some(kind) = info.pending {
        panel(w / 2.0 - 150.0, dock.top() - 48.0, 300.0, 36.0);
        text(
            w / 2.0 - 134.0,
            dock.top() - 30.0,
            &format!("Building  /  {}", kind.name()),
            15.0,
            ACCENT,
        );
    } else if !info.notice.is_empty() {
        let galley = p.layout_no_wrap(info.notice.to_owned(), FontId::proportional(15.0), INK);
        let rect = panel(
            (w - galley.size().x) / 2.0 - 16.0,
            dock.top() - 48.0,
            galley.size().x + 32.0,
            36.0,
        );
        p.galley(rect.left_top() + vec2(16.0, 8.0), galley, INK);
    }
    if info.menu {
        panel(18.0, 94.0, 276.0, 382.0);
        badge(34.0, 115.0, "CHOOSE A SCENE");
        for (index, kind) in ALL.iter().enumerate() {
            let y = 135.0 + index as f32 * 30.0;
            let row = Rect::from_min_size(pos2(26.0, y), vec2(260.0, 29.0));
            let selected = *kind == info.scene;
            if selected {
                p.rect_filled(row, 5, Color::from_rgb(39, 74, 75));
            }
            badge(36.0, y + 14.0, &"1234567890F"[index..=index]);
            text(
                64.0,
                y + 14.0,
                kind.name(),
                15.0,
                if selected { ACCENT } else { INK },
            );
            buttons.push((row, SHORTCUTS[index]));
        }
    }
}
