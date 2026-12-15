//! Window/input lifecycle; image and sound authority remain in the shared host.

use crate::{
    Result,
    audio::{AudioHost, Readiness, StartOutcome},
    camera::Input,
    display::{self, Display},
    event::StormEvent,
    host::{DrawOutcome, StormHost},
    scene::{self, SceneKey, Scenes},
    state::{Recovery, View, internal_size},
};
use glam::UVec2;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

const FRAME: Duration = Duration::from_micros(16_667);

#[derive(Clone, Copy, PartialEq)]
struct TitleState {
    size: UVec2,
    range: f64,
    key: SceneKey,
    captured: bool,
    busy: bool,
    muted: usize,
    ready: Readiness,
    work: u32,
    pending: bool,
    requested_range: f64,
}

struct Viewer {
    window: Arc<Window>,
    display: Display,
    host: StormHost,
    next: View,
    next_key: SceneKey,
    input: Input,
    last: Instant,
    last_service: Instant,
    captured: bool,
    occluded: bool,
    retry_surface: bool,
    request_strike: bool,
    silent: bool,
    silent_block: [f32; 1600],
    title: Option<TitleState>,
    recovery: Recovery,
}

impl Viewer {
    fn new(
        events: &ActiveEventLoop,
        event: Arc<StormEvent>,
        scenes: Arc<Scenes>,
        silent: bool,
    ) -> Result<Self> {
        let window = Arc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Lithium · Storm · preparing shared GPU and audio owners")
                    .with_inner_size(PhysicalSize::new(960, 720)),
            )?,
        );
        let display = Display::new(&window)?;
        let audio = if silent {
            AudioHost::manual(Arc::clone(&event.sound), 48_000)?
        } else {
            AudioHost::live(Arc::clone(&event.sound)).map_err(|error| format!("Audio output failed: {error}. Use --silent for an explicit device-free visual timeline."))?
        };
        let next = scene::initial(UVec2::new(320, 240))?;
        let next_key = SceneKey::default();
        let host = StormHost::new(
            &display.device,
            display.format(),
            event,
            scenes,
            audio,
            next,
            next_key,
        )?;
        Ok(Self {
            window,
            display,
            host,
            next,
            next_key,
            input: Input::default(),
            last: Instant::now(),
            last_service: Instant::now(),
            captured: false,
            occluded: false,
            retry_surface: false,
            request_strike: true,
            silent,
            silent_block: [0.0; 1600],
            title: None,
            recovery: Recovery::default(),
        })
    }

    fn grab(&mut self, grab: bool) {
        if !grab {
            self.input.clear();
        }
        if grab && self.captured {
            return;
        }
        let result = if grab {
            self.window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined))
        } else {
            self.window.set_cursor_grab(CursorGrabMode::None)
        };
        if let Err(error) = result {
            eprintln!("Cursor capture: {error}; arrow keys remain available.");
            if grab {
                return;
            }
        }
        self.captured = grab;
        self.window.set_cursor_visible(!grab);
        self.window.request_redraw();
    }

    fn key(&mut self, key: KeyCode, pressed: bool, repeat: bool) {
        if repeat {
            return;
        }
        if !self.input.active() {
            self.last = Instant::now();
        }
        if self.input.key(key, pressed) {
            self.window.request_redraw();
            return;
        }
        if !pressed {
            return;
        }
        match key {
            KeyCode::Escape => self.grab(false),
            KeyCode::Space => self.request_strike = true,
            KeyCode::KeyT => self.next_key.wall = !self.next_key.wall,
            KeyCode::KeyM => self.next_key.missing = !self.next_key.missing,
            KeyCode::KeyB => {
                self.next.work = if self.next.work == 1 {
                    crate::camera::WORK
                } else {
                    1
                }
            }
            KeyCode::KeyR => {
                if let Ok(initial) = scene::initial(self.next.size) {
                    self.next = initial;
                }
                self.input.clear();
                self.recovery.clear();
            }
            KeyCode::BracketLeft => self.next.range_cm = (self.next.range_cm - 50.0).max(50.0),
            KeyCode::BracketRight => self.next.range_cm = (self.next.range_cm + 50.0).min(900.0),
            KeyCode::F5 => {
                self.display.discard_surface();
                self.recovery.clear();
            }
            _ => return,
        }
        self.window.request_redraw();
    }

    fn service(&mut self) -> Result<()> {
        self.last_service = Instant::now();
        if !self.drawable() {
            self.host.hide()?;
            return Ok(());
        }
        // Silent mode is an explicitly stepped 60 Hz timeline, including the tail.
        if self.silent && self.host.audio.is_busy() {
            self.host.audio.render_manual(&mut self.silent_block)?;
        }
        self.host.poll()?;
        self.update_title();
        if self.host.visual_due()
            || self.input.active()
            || self.retry_surface
            || self.display.needs_configuration()
            || self.request_strike
        {
            self.window.request_redraw();
        }
        Ok(())
    }

    fn update_title(&mut self) {
        let status = self.host.audio.status();
        let view = self.host.frame.current();
        let current = TitleState {
            size: view.size,
            range: view.range_cm,
            key: self.host.key(),
            captured: self.captured,
            busy: status.active || status.preparing,
            muted: status.paths.muted,
            ready: status.readiness,
            work: view.work,
            pending: self.next != view || self.next_key != self.host.key(),
            requested_range: self.next.range_cm,
        };
        if self.title == Some(current) {
            return;
        }
        self.title = Some(current);
        let audio = if current.ready == Readiness::RestartRequired {
            "audio restart required"
        } else if self.silent {
            "silent · stepped clock"
        } else {
            "live audio clock"
        };
        let strike = if current.busy {
            "strike active"
        } else {
            "Space strike"
        };
        let pending = if current.pending {
            " pending · [ shorten · R reset"
        } else {
            ""
        };
        self.window.set_title(&format!(
            "Lithium · Storm | {}×{} · {audio} · {strike} | T wall {} · M missing {} · {} muted | {} cm{pending} · {} probes | WASD EQ · arrows · Esc release",
            view.size.x, view.size.y, current.key.wall, current.key.missing, current.muted, current.requested_range, view.work));
    }

    fn redraw(&mut self) -> Result<()> {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last);
        self.last = now;
        let surface = self.window.inner_size();
        let size = UVec2::new(surface.width, surface.height);
        if self.occluded || size.min_element() == 0 {
            self.host.hide()?;
            return Ok(());
        }
        if !display::drawable(size, self.display.device.limits().max_texture_dimension_2d) {
            self.host.hide()?;
            self.window
                .set_title("Lithium · Storm | Surface too large; reduce window size");
            self.title = None;
            return Ok(());
        }
        let Some(texture) = self.display.acquire(&self.window, size)? else {
            self.retry_surface = true;
            self.host.hide()?;
            return Ok(());
        };
        self.retry_surface = false;
        self.next.size = internal_size(size).ok_or("nonzero surface has no internal image")?;
        self.next.pose = self.input.propose(self.next.pose, dt);
        let target = texture.texture.create_view(&Default::default());
        self.host
            .frame
            .change_format(&self.display.device, self.display.format())?;
        if self.recovery.should_try(self.next, self.next_key.id()) {
            match self.host.draw(
                &self.display.device,
                &self.display.queue,
                Some(&target),
                self.next,
                self.next_key,
            )? {
                DrawOutcome::Accepted { .. } => {
                    self.recovery.clear();
                    self.next = self.host.frame.current();
                }
                DrawOutcome::Rejected(error) => {
                    eprintln!(
                        "View retained: {error}. Pending range {} cm; shorten with [ or reset with R.",
                        self.next.range_cm
                    );
                    self.recovery.reject(self.next, self.next_key.id());
                    self.input.clear();
                    self.draw_accepted(&target)?;
                }
            }
        } else {
            // A rejected resize must not freeze a bright accepted image or reset
            // the user's pending range on each further bracket-key adjustment.
            self.draw_accepted(&target)?;
        }
        if self.request_strike {
            let outcome = self.host.trigger()?;
            match outcome {
                StartOutcome::Started(schedule) => eprintln!(
                    "Strike {} scheduled at device frame {} ({} Hz)",
                    schedule.id, schedule.start_device_frame, schedule.sample_rate_hz
                ),
                StartOutcome::Preparing => {}
                StartOutcome::Busy => {
                    eprintln!("Strike still active; replay is available after retirement.")
                }
                StartOutcome::RestartRequired => eprintln!(
                    "Audio device epoch changed. Restart this viewer to prepare the new device rate."
                ),
                StartOutcome::Backpressure => {
                    return Err("strike publication unexpectedly backpressured".into());
                }
            }
            self.request_strike = matches!(outcome, StartOutcome::Preparing);
        }
        self.update_title();
        self.window.pre_present_notify();
        self.display.queue.present(texture);
        Ok(())
    }

    fn draw_accepted(&mut self, target: &wgpu::TextureView) -> Result<()> {
        let view = self.host.frame.current();
        let key = self.host.key();
        match self.host.draw(
            &self.display.device,
            &self.display.queue,
            Some(target),
            view,
            key,
        )? {
            DrawOutcome::Accepted { .. } => Ok(()),
            DrawOutcome::Rejected(error) => {
                Err(format!("previously accepted view could not be reused: {error}").into())
            }
        }
    }

    fn interval(&self) -> Option<Duration> {
        if !self.drawable() {
            return (!self.silent && self.host.audio.is_busy())
                .then_some(Duration::from_millis(50));
        }
        if self.retry_surface {
            Some(Duration::from_millis(100))
        } else if self.input.active()
            || self.host.visual_due()
            || self.display.needs_configuration()
            || (self.silent && self.host.audio.is_busy())
            || self.request_strike
        {
            Some(FRAME)
        } else if self.host.audio.is_busy() {
            Some(Duration::from_millis(50))
        } else {
            None
        }
    }

    fn drawable(&self) -> bool {
        let size = self.window.inner_size();
        !self.occluded
            && display::drawable(
                UVec2::new(size.width, size.height),
                self.display.device.limits().max_texture_dimension_2d,
            )
    }
}

struct App {
    event: Arc<StormEvent>,
    scenes: Arc<Scenes>,
    silent: bool,
    viewer: Option<Viewer>,
    failure: Option<Box<dyn std::error::Error>>,
}

impl App {
    fn fail(&mut self, events: &ActiveEventLoop, error: Box<dyn std::error::Error>) {
        if let Some(viewer) = &mut self.viewer {
            viewer.grab(false);
        }
        self.failure = Some(error);
        events.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.viewer.is_none() {
            match Viewer::new(
                events,
                Arc::clone(&self.event),
                Arc::clone(&self.scenes),
                self.silent,
            ) {
                Ok(viewer) => self.viewer = Some(viewer),
                Err(error) => {
                    self.fail(events, error);
                    return;
                }
            }
        }
        if let Some(viewer) = &mut self.viewer {
            viewer.occluded = false;
            viewer.window.request_redraw();
        }
    }

    fn suspended(&mut self, events: &ActiveEventLoop) {
        if let Some(viewer) = &mut self.viewer {
            viewer.grab(false);
            viewer.occluded = true;
            viewer.display.discard_surface();
            if let Err(error) = viewer.host.hide() {
                self.fail(events, error);
            }
        }
    }

    fn new_events(&mut self, events: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. })
            && let Some(viewer) = &mut self.viewer
            && let Err(error) = viewer.service()
        {
            self.fail(events, error);
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let deadline = self.viewer.as_ref().and_then(|viewer| {
            viewer
                .interval()
                .map(|duration| viewer.last_service + duration)
        });
        events.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                viewer.grab(false);
                events.exit();
            }
            WindowEvent::Focused(false) => viewer.grab(false),
            WindowEvent::Occluded(hidden) => {
                viewer.occluded = hidden;
                if hidden {
                    viewer.grab(false);
                    if let Err(error) = viewer.host.hide() {
                        self.fail(events, error);
                    }
                } else {
                    viewer.window.request_redraw();
                }
            }
            WindowEvent::Resized(size) => {
                if (size.width == 0 || size.height == 0)
                    && let Err(error) = viewer.host.hide()
                {
                    self.fail(events, error);
                    return;
                }
                viewer.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => viewer.window.request_redraw(),
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => viewer.grab(true),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    viewer.key(code, event.state.is_pressed(), event.repeat);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = viewer.redraw() {
                    self.fail(events, error);
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let Some(viewer) = &mut self.viewer
            && viewer.captured
            && let DeviceEvent::MouseMotion { delta } = event
        {
            viewer.input.motion(delta);
            viewer.window.request_redraw();
        }
    }
}

pub(super) fn run(event: Arc<StormEvent>, scenes: Arc<Scenes>, silent: bool) -> Result<()> {
    eprintln!(
        "Storm controls: Space strike; T wall; M unavailable geometry; B ray budget; R camera reset; [/] range; WASD/EQ move; arrows or captured mouse look; -/= FOV; F5 recreate surface."
    );
    if silent {
        eprintln!(
            "Silent mode: one 800-sample Kira block per visible 60 Hz timer tick; hidden windows pause this explicit manual timeline."
        );
    }
    let mut app = App {
        event,
        scenes,
        silent,
        viewer: None,
        failure: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}
