//! Free-flight controls shared by the two centimetre viewers. Each viewer
//! supplies a local Q12 pose and the flight speed for its scene.

use super::{Pose, Q};
use glam::{Vec2, Vec3};
use std::time::Duration;
use winit::keyboard::KeyCode;

// Positive and negative keys for each axis, in proposal order.
const KEYS: [[KeyCode; 2]; 6] = [
    [KeyCode::KeyW, KeyCode::KeyS],
    [KeyCode::KeyD, KeyCode::KeyA],
    [KeyCode::KeyE, KeyCode::KeyQ],
    [KeyCode::ArrowLeft, KeyCode::ArrowRight],
    [KeyCode::ArrowUp, KeyCode::ArrowDown],
    [KeyCode::Minus, KeyCode::Equal],
];

/// Fixed held-key state and relative mouse motion since the last proposal.
#[derive(Default)]
pub(crate) struct Input {
    held: [[bool; 2]; KEYS.len()],
    mouse: Vec2,
}

impl Input {
    /// Returns whether the key belongs to continuous camera controls.
    pub(crate) fn key(&mut self, key: KeyCode, pressed: bool) -> bool {
        for (keys, held) in KEYS.iter().zip(&mut self.held) {
            if let Some(index) = keys.iter().position(|&code| code == key) {
                held[index] = pressed;
                return true;
            }
        }
        false
    }

    /// Accumulate captured relative mouse movement independently of frame rate.
    pub(crate) fn motion(&mut self, delta: (f64, f64)) {
        self.mouse += Vec2::new(delta.0 as f32, delta.1 as f32);
    }

    /// Opposing keys cancel, so they need no continuous redraws.
    pub(crate) fn active(&self) -> bool {
        self.mouse != Vec2::ZERO || self.held.iter().any(|[plus, minus]| plus != minus)
    }

    /// Drop pending mouse deltas as well as held keys on focus loss.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Integrate at most 50 ms of keyboard motion after a redraw stall.
    /// Round the displacement once, then add only integer ticks to the pose.
    pub(crate) fn advance(&mut self, mut pose: Pose, dt: Duration, speed_cm_s: f32) -> Pose {
        let seconds = dt.as_secs_f32().min(0.05);
        let [forward, strafe, rise, yaw, pitch, fov] = self
            .held
            .map(|[plus, minus]| f32::from(i8::from(plus) - i8::from(minus)));
        let turn = 75_f32.to_radians() * seconds;
        let mouse = std::mem::take(&mut self.mouse) * 0.0025;
        let lens = &mut pose.lens;
        lens.yaw = (lens.yaw + yaw * turn - mouse.x) % std::f32::consts::TAU;
        lens.pitch += pitch * turn - mouse.y;
        lens.clamp_pitch();
        lens.fov_x = (lens.fov_x + fov * 45_f32.to_radians() * seconds)
            .clamp(25_f32.to_radians(), 120_f32.to_radians());
        let right = lens.right();
        let direction = Vec3::Y.cross(right) * forward + right * strafe + Vec3::Y * rise;
        let delta = direction.normalize_or_zero() * (speed_cm_s * Q as f32 * seconds);
        pose.ticks += delta.round().as_ivec3();
        pose
    }
}
