//! Interactive, bounded Tree64 diagnostic and material viewer. See docs/1cm-viewer.md.

mod camera;
#[cfg(test)]
#[path = "../support/cm_capture.rs"]
mod cm_capture;
#[cfg(test)]
#[path = "../support/cm_perspective.rs"]
mod cm_perspective;
#[path = "../support/cm_fixture.rs"]
mod cm_preview;
#[cfg(test)]
#[path = "../support/cm_software.rs"]
mod cm_software;
mod display;
mod frame;
mod present;
mod scene;
mod state;

use camera::Input;
use cm_preview::Result;
use display::Display;
use frame::Frame;
use glam::UVec2;
use state::{View, internal_size};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

const TITLE: &str =
    "Lithium · 1 cm   |   WASD + E/Q move   ·   Click to look   ·   Esc release   ·   R reset";

struct Viewer {
    window: Arc<Window>,
    display: Display,
    frame: Option<Frame>,
    next: View,
    input: Input,
    last: Instant,
    captured: bool,
    occluded: bool,
    rejected: bool,
    title_dirty: bool,
}

impl Viewer {
    fn new(events: &ActiveEventLoop) -> Result<Self> {
        let attrs = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(PhysicalSize::new(960, 720));
        let window = Arc::new(events.create_window(attrs)?);
        let display = Display::new(&window)?;
        Ok(Self {
            window,
            display,
            frame: None,
            next: View::initial(UVec2::ONE)?,
            input: Input::default(),
            last: Instant::now(),
            captured: false,
            occluded: false,
            rejected: false,
            title_dirty: true,
        })
    }

    fn capture(&mut self, grab: bool) {
        if !grab {
            self.input.clear();
        }
        // A failed ungrab must never prevent Escape from retrying.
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
            eprintln!("Cursor grab change failed: {error}. Use arrow keys to look.");
            if grab {
                return;
            }
        }
        self.window.set_cursor_visible(!grab);
        self.captured = grab;
        self.title_dirty = true;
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
            KeyCode::Escape => self.capture(false),
            KeyCode::KeyR => {
                self.input.clear();
                self.rejected = false;
                self.next.pose = camera::Pose::default();
                self.next.range_cm = camera::RANGE_CM;
            }
            KeyCode::KeyT => self.next.bar = !self.next.bar,
            KeyCode::KeyM => self.next.missing = !self.next.missing,
            KeyCode::KeyB => {
                self.next.work = if self.next.work == camera::WORK {
                    1
                } else {
                    camera::WORK
                }
            }
            KeyCode::KeyV => self.next.material = !self.next.material,
            KeyCode::KeyP => self.next.alternate = !self.next.alternate,
            KeyCode::BracketLeft => self.next.range_cm = (self.next.range_cm - 50.0).max(60.0),
            KeyCode::BracketRight => self.next.range_cm = (self.next.range_cm + 50.0).min(1010.0),
            KeyCode::F5 => self.display.discard_surface(),
            _ => return,
        }
        self.title_dirty = true;
        self.window.request_redraw();
    }

    fn redraw(&mut self, events: &ActiveEventLoop) -> Result<()> {
        events.set_control_flow(ControlFlow::Wait);
        let physical = self.window.inner_size();
        let size = UVec2::new(physical.width, physical.height);
        if self.occluded || size.min_element() == 0 {
            return Ok(());
        }
        if !display::drawable(size, self.display.device.limits().max_texture_dimension_2d) {
            self.window
                .set_title("Lithium · 1 cm   |   Surface too large. Reduce window size.");
            self.title_dirty = true;
            return Ok(());
        }
        let Some(texture) = self.display.acquire(&self.window, size)? else {
            // A timeout must wake up even if no other input arrives.
            events.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(100),
            ));
            return Ok(());
        };
        let device = &self.display.device;
        let queue = &self.display.queue;
        let format = self.display.format();
        let target = texture.texture.create_view(&Default::default());
        let internal = internal_size(size).expect("drawable surfaces have nonzero dimensions");
        if self.frame.is_none() {
            // Establish a valid first image before applying any queued controls.
            let initial = View::initial(internal)?;
            let mut frame = Frame::new(device, format, initial)?;
            frame.submit(device, queue, &target, initial)?;
            self.frame = Some(frame);
            self.next.size = internal;
        } else if let Some(frame) = self.frame.as_mut() {
            frame.change_format(device, format);
            let now = Instant::now();
            self.next.pose = self.input.propose(self.next.pose, now - self.last);
            self.last = now;
            self.title_dirty |= internal != self.next.size;
            self.next.size = internal;
            match frame.submit(device, queue, &target, self.next) {
                // An expose or key release alone must not erase a rejection.
                Ok(state::Work::Present) => {}
                Ok(_) => {
                    self.title_dirty |= self.rejected;
                    self.rejected = false;
                }
                Err(frame::SubmitError::Rejected(error)) => {
                    self.next = frame.current();
                    self.input.clear();
                    if !self.rejected {
                        eprintln!("View rejected: {error}. Last accepted image retained.");
                        self.window.set_title(&format!(
                            "Lithium · View rejected · {error} · [ shorter range · R reset"
                        ));
                    }
                    self.rejected = true;
                }
                Err(error) => return Err(error.into()),
            }
        }
        // A toggle queued before the first image needs a second redraw.
        // Keep the title in sync with what has actually been submitted.
        let pending = self
            .frame
            .as_ref()
            .is_some_and(|f| self.next != f.current());
        if self.title_dirty && !self.rejected && !pending {
            let v = self.next;
            let mode = if v.material { "unlit" } else { "diagnostic" };
            let palette = if v.alternate { 2 } else { 1 };
            let grab = if self.captured {
                "Esc release"
            } else {
                "Click to look"
            };
            let bar = if v.bar { "on" } else { "off" };
            let data = if v.missing { "missing" } else { "ready" };
            self.window.set_title(&format!(
                "Lithium · 1 cm   |   {}×{} · {} cm · V {mode} · P palette {palette} · {grab} · \
                 T bar {bar} · M {data} · B {} probes · R reset",
                internal.x, internal.y, v.range_cm, v.work
            ));
            self.title_dirty = false;
        }
        self.window.pre_present_notify();
        queue.present(texture);
        if self.input.active() || self.display.needs_configuration() || pending {
            self.window.request_redraw();
        }
        Ok(())
    }
}

#[derive(Default)]
struct App {
    viewer: Option<Viewer>,
    failure: Option<Box<dyn std::error::Error>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.viewer.is_none() {
            match Viewer::new(events) {
                Ok(viewer) => self.viewer = Some(viewer),
                Err(error) => {
                    self.failure = Some(error);
                    events.exit();
                    return;
                }
            }
        }
        if let Some(viewer) = &mut self.viewer {
            viewer.occluded = false;
            viewer.window.request_redraw();
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        if let Some(viewer) = &mut self.viewer {
            viewer.capture(false);
            viewer.occluded = true;
            viewer.display.discard_surface();
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. })
            && let Some(viewer) = &self.viewer
        {
            viewer.window.request_redraw();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                viewer.capture(false);
                events.exit();
            }
            WindowEvent::Focused(false) => viewer.capture(false),
            WindowEvent::Occluded(hidden) => {
                viewer.occluded = hidden;
                if hidden {
                    viewer.capture(false);
                } else {
                    viewer.window.request_redraw();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                viewer.window.request_redraw()
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => viewer.capture(true),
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
                if let Err(error) = viewer.redraw(events) {
                    viewer.capture(false);
                    self.failure = Some(error);
                    events.exit();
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

fn main() -> Result<()> {
    env_logger::init();
    eprintln!(
        "{TITLE}\nArrows look, -/= widen/narrow, [/] range, T bar, M missing, B budget, \
         V diagnostic/unlit, P palette 1/2, F5 recreate surface."
    );
    let mut app = App::default();
    EventLoop::new()?.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}
