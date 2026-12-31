//! Interactive scene controls and redraw scheduling. No readbacks or wait for
//! completion on the window path.
use crate::{
    Launch, Result,
    book::Book,
    camera::{Input, Pose},
    display::{self, Display},
    edit::{Action, BRUSHES},
    frame::{self, Frame, Options},
    hud::{Hud, Info, SHORTCUTS},
    resolution::{MAX_BINDING, Preset},
    scenes::{self, ALL, Kind},
};
use glam::UVec2;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{
        DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent,
    },
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

struct Viewer {
    window: Arc<Window>,
    display: Display,
    frame: Frame,
    hud: Hud,
    book: Book,
    pose: Pose,
    input: Input,
    options: Options,
    cursor: egui::Pos2,
    grab: bool,
    hidden: bool,
    menu: bool,
    overlay: bool,
    profile: bool,
    last_cpu: frame::CpuTime,
    preset: Preset,
    orbit: usize,
    brush: usize,
    material: u8,
    notice: String,
    expires: Instant,
    last: Instant,
    elapsed: Duration,
    samples: u32,
    ms: Option<f32>,
}

impl Viewer {
    fn new(events: &ActiveEventLoop, launch: Launch) -> Result<Self> {
        let kind = launch.kind;
        let preset = launch.resolution.unwrap_or(Preset::DEFAULT);
        let initial = match launch.resolution {
            Some(requested) if !launch.fullscreen => requested.size(),
            _ => UVec2::new(1280, 800),
        };
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Lithium  /  1 cm    •    Loading scene")
                    .with_inner_size(PhysicalSize::new(initial.x, initial.y))
                    .with_fullscreen(launch.fullscreen.then_some(Fullscreen::Borderless(None))),
            )?,
        );
        let display = Display::new(&window, Some(MAX_BINDING))?;
        preset.check(&display.device.limits())?;
        if let Err(reason) = Preset::QHD.check(&display.device.limits()) {
            eprintln!("{reason}");
        }
        let book = Book::new(kind)?;
        let pose = book.home();
        let size = window.inner_size();
        let internal = preset.internal(UVec2::new(size.width, size.height));
        let frame = Frame::new(
            &display.device,
            display.format(),
            &book.active,
            internal,
            pose,
            launch.direct,
        )?;
        let hud = Hud::new(&display.device, display.format());
        let now = Instant::now();
        let viewer = Self {
            window,
            display,
            book,
            pose,
            frame,
            hud,
            input: Input::default(),
            options: Options {
                mode: 0,
                split: true,
                crosshair: true,
            },
            cursor: egui::Pos2::ZERO,
            grab: false,
            hidden: false,
            menu: false,
            overlay: true,
            profile: false,
            last_cpu: frame::CpuTime::default(),
            preset,
            orbit: 0,
            brush: 2,
            material: frame::material(kind),
            notice: String::new(),
            expires: now,
            last: now,
            elapsed: Duration::ZERO,
            samples: 0,
            ms: None,
        };
        viewer.title();
        Ok(viewer)
    }

    fn title(&self) {
        let kind = self.book.active.kind;
        let size = self.frame.upload.size_bytes();
        let rev = self.frame.upload.revision();
        self.window.set_title(&format!("Lithium  /  1 cm    •    {}    |    Tab  Scenes    |    Click  Look    |    Esc  Release",kind.name()));
        eprintln!("{}  revision={rev}  packed_bytes={size}", kind.name());
    }

    fn notify(&mut self, msg: impl std::fmt::Display) {
        self.notice = msg.to_string();
        eprintln!("Showcase  {msg}");
        self.expires = Instant::now() + Duration::from_secs(3);
        self.dirty();
    }

    fn dirty(&mut self) {
        self.hud.dirty = true;
        self.window.request_redraw();
    }

    fn capture(&mut self, on: bool) {
        self.input.clear();
        // Always retry release, including after an OS ungrab error.
        if on && self.grab {
            return;
        }
        let result = if on {
            self.window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined))
        } else {
            self.window.set_cursor_grab(CursorGrabMode::None)
        };
        if let Err(err) = result {
            self.notify(err);
            if on {
                return;
            }
        }
        self.window.set_cursor_visible(!on);
        self.grab = on;
        if on {
            self.menu = false;
        }
        self.dirty();
    }

    fn change_brush(&mut self, step: isize) {
        self.brush = self
            .brush
            .saturating_add_signed(step)
            .min(BRUSHES.len() - 1);
        self.dirty();
    }

    fn edit(&mut self, action: Action) -> Result<()> {
        self.book
            .edit(&self.display.device, &mut self.frame, self.pose, action)?;
        let state = self.book.active.state;
        self.notice.clear();
        match action {
            Action::Cut => self.notify(if state.split {
                "Partition removed   /   2 verified components"
            } else {
                "Partition restored   /   1 verified component"
            }),
            Action::Drill => self.notify(if state.drilled {
                "1 cm bore through 16 cm of brick   /   J to inspect"
            } else {
                "Bore repaired"
            }),
            Action::Brush { .. } => self.dirty(),
        }
        Ok(())
    }

    fn mouse(&mut self, button: MouseButton) -> Result<()> {
        if !self.grab {
            if button == MouseButton::Left {
                if self.overlay
                    && let Some(key) = self.hud.button(self.cursor)
                {
                    return self.key(key, true, false);
                }
                self.capture(true);
            }
            return Ok(());
        }
        // A camera preset or a newly installed upload may still be waiting
        // for its first drawable surface. Never pick from that unseen view.
        if !self.frame.can_pick(self.pose) || self.book.pending().is_some() {
            return Err("Wait for the new view to appear before editing".into());
        }
        let width = BRUSHES[self.brush];
        match button {
            MouseButton::Left => self.edit(Action::Brush { width, material: 0 })?,
            MouseButton::Right => self.edit(Action::Brush {
                width,
                material: self.material,
            })?,
            MouseButton::Middle => {
                let ray = self
                    .pose
                    .pick(self.book.active.scene.window, self.frame.pass.size())?;
                self.material = self.book.active.pick(&ray)?.material;
                self.dirty();
            }
            _ => {}
        }
        Ok(())
    }

    fn key(&mut self, key: KeyCode, pressed: bool, repeat: bool) -> Result<()> {
        use KeyCode::*;
        if repeat {
            return Ok(());
        }
        if !self.input.active() {
            self.last = Instant::now();
        }
        if self.input.key(key, pressed) {
            self.window.request_redraw();
            return Ok(());
        }
        if !pressed {
            return Ok(());
        }
        self.dirty();
        if let Some(i) = SHORTCUTS.iter().position(|&k| k == key) {
            self.menu = false;
            self.input.clear();
            self.notice.clear();
            return self.book.switch(ALL[i]);
        }
        match key {
            Escape => {
                self.capture(false);
                self.menu = false;
            }
            Tab => {
                self.capture(false);
                self.overlay = true;
                self.menu = !self.menu;
            }
            KeyH => {
                self.overlay = !self.overlay;
                self.menu = false;
            }
            F2 => {
                self.profile = !self.profile || !self.overlay;
                self.overlay = true;
            }
            KeyR => {
                self.input.clear();
                self.pose = self.book.home();
                self.notice.clear();
            }
            KeyV => self.options.mode = (self.options.mode + 1) % 4,
            KeyL => self.options.mode = u32::from(self.options.mode == 0),
            KeyC => self.options.split = !self.options.split,
            KeyG => self.edit(Action::Drill)?,
            KeyX => self.edit(Action::Cut)?,
            KeyO if matches!(self.book.active.kind, Kind::Plane | Kind::FarPlane) => {
                let radii = [5000, 1000, 200];
                let radius = radii[self.orbit];
                self.pose = scenes::orbit(radius);
                self.orbit = (self.orbit + 1) % radii.len();
                self.input.clear();
                self.notify(format!("Orbit preset   /   {} m", radius / 100));
            }
            KeyJ if self.book.active.kind == Kind::Destruction => {
                let window = self.book.active.scene.window;
                let base = scenes::destruction_window()?.anchor_cm();
                let point: [i32; 3] = std::array::from_fn(|i| {
                    (base[i] + scenes::DRILL[i] - window.anchor_cm()[i]) as i32
                });
                let [x, y, z] = point;
                self.pose = Pose::look_at([x, y, z - 12], point);
                self.pose.ticks += glam::IVec3::new(2048, 2048, 0);
                self.input.clear();
            }
            KeyZ => self.book.rewind(false)?,
            Backspace => self.book.rewind(true)?,
            BracketLeft => self.change_brush(-1),
            BracketRight => self.change_brush(1),
            KeyI => {
                self.preset = self.preset.next(&self.display.device.limits());
            }
            F11 => {
                self.capture(false);
                let enter = self.window.fullscreen().is_none();
                self.window
                    .set_fullscreen(enter.then_some(Fullscreen::Borderless(None)));
            }
            F5 => self.display.discard_surface(),
            _ => {}
        }
        Ok(())
    }

    fn timing(&mut self, dt: Duration) {
        if dt > Duration::from_millis(250) {
            self.elapsed = Duration::ZERO;
            self.samples = 0;
            self.ms = None;
            self.hud.dirty = true;
        } else {
            self.samples += 1;
            self.elapsed += dt;
            if self.elapsed >= Duration::from_millis(500) {
                self.ms = Some(self.elapsed.as_secs_f32() * 1000.0 / self.samples as f32);
                self.elapsed = Duration::ZERO;
                self.samples = 0;
                self.hud.dirty = true;
            }
        }
    }

    fn redraw(&mut self, events: &ActiveEventLoop) -> Result<()> {
        events.set_control_flow(ControlFlow::Wait);
        let physical = self.window.inner_size();
        let size = UVec2::new(physical.width, physical.height);
        if self.hidden
            || !display::drawable(size, self.display.device.limits().max_texture_dimension_2d)
        {
            return Ok(());
        }
        let previous = self.book.active.kind;
        match self.book.poll(&self.display.device, &mut self.frame) {
            Ok(true) => {
                self.input.clear();
                if previous != self.book.active.kind {
                    self.pose = self.book.home();
                    self.material = frame::material(self.book.active.kind);
                    self.orbit = 0;
                }
                self.title();
                self.hud.dirty = true;
                self.notice.clear();
            }
            Err(e) => self.notify(e),
            _ => {}
        }
        let Some(surface) = self.display.acquire(&self.window, size)? else {
            events.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(100),
            ));
            return Ok(());
        };
        let now = Instant::now();
        let dt = now - self.last;
        self.last = now;
        self.timing(dt);
        if now >= self.expires && !self.notice.is_empty() {
            self.notice.clear();
            self.hud.dirty = true
        }
        let internal = self.preset.internal(size);
        let proposed = self
            .input
            .propose(self.pose, dt, self.book.active.scene.speed);
        if proposed != self.pose {
            if proposed
                .pick(self.book.active.scene.window, internal)
                .is_ok()
            {
                self.pose = proposed;
            } else {
                self.input.clear();
                self.notify("Edge of scene   /   R to reset the camera");
            }
        }
        let target = surface.texture.create_view(&Default::default());
        let device = &self.display.device;
        let queue = &self.display.queue;
        self.frame.format(device, self.display.format());
        self.options.crosshair = self.overlay && !self.menu;
        let cpu = self.frame.draw(
            (device, queue),
            &target,
            internal,
            self.pose,
            self.options,
            None,
        )?;
        if self.profile
            && (self.last_cpu.bytes != cpu.bytes || self.last_cpu.retraced != cpu.retraced)
        {
            self.hud.dirty = true;
        }
        self.last_cpu = cpu;
        if self.overlay {
            let info = Info {
                scene: self.book.active.kind,
                state: self.book.active.state,
                menu: self.menu,
                captured: self.grab,
                options: self.options,
                bytes: self.frame.upload.size_bytes(),
                internal,
                preset: self.preset,
                width: BRUSHES[self.brush],
                edits: self.book.active.history.len(),
                material: self.material,
                ms: self.ms,
                cpu: self.profile.then_some(cpu),
                notice: &self.notice,
                pending: self.book.pending(),
            };
            self.hud.draw(
                device,
                queue,
                &target,
                self.window.scale_factor() as f32,
                info,
            );
        }
        self.window.pre_present_notify();
        queue.present(surface);
        if self.input.active() || self.display.needs_configuration() {
            self.window.request_redraw()
        } else if self.book.pending().is_some() {
            events.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(40),
            ));
        } else if !self.notice.is_empty() {
            events.set_control_flow(ControlFlow::WaitUntil(self.expires));
        }
        Ok(())
    }
}

struct App {
    launch: Launch,
    viewer: Option<Viewer>,
    failure: Option<Box<dyn std::error::Error>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.viewer.is_none() {
            match Viewer::new(events, self.launch) {
                Ok(viewer) => self.viewer = Some(viewer),
                Err(e) => {
                    self.failure = Some(e);
                    events.exit();
                    return;
                }
            }
        }
        if let Some(v) = self.viewer.as_mut() {
            v.hidden = false;
            v.dirty();
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        if let Some(v) = self.viewer.as_mut() {
            v.capture(false);
            v.hidden = true;
            v.display.discard_surface();
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. })
            && let Some(v) = self.viewer.as_ref()
        {
            v.window.request_redraw();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(v) = self.viewer.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                v.capture(false);
                events.exit();
            }
            WindowEvent::Focused(false) => v.capture(false),
            WindowEvent::Occluded(hidden) => {
                v.hidden = hidden;
                if hidden { v.capture(false) } else { v.dirty() }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => v.dirty(),
            WindowEvent::CursorMoved { position, .. } => {
                v.cursor = egui::pos2(position.x as f32, position.y as f32)
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                if let Err(e) = v.mouse(button) {
                    v.notify(e)
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if amount != 0.0 {
                    v.change_brush(if amount > 0.0 { 1 } else { -1 })
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                if let PhysicalKey::Code(key) = event.physical_key
                    && let Err(e) = v.key(key, event.state.is_pressed(), event.repeat)
                {
                    v.notify(e)
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = v.redraw(events) {
                    v.capture(false);
                    self.failure = Some(e);
                    events.exit();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let Some(v) = self.viewer.as_mut()
            && v.grab
            && let DeviceEvent::MouseMotion { delta } = event
        {
            v.input.motion(delta);
            v.window.request_redraw();
        }
    }
}

pub(super) fn run(launch: Launch) -> Result<()> {
    let mut app = App {
        launch,
        viewer: None,
        failure: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}
