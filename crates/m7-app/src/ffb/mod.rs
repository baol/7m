//! Force feedback: the car's steering-column torque, felt through the wheel.
//!
//! The path is sim -> feel -> writer -> device:
//! - `feel`: the torque (and the speed, the steering, the rear slide) to a force for the
//!   wheel's motor. Pure code, the same on every system.
//! - `writer`: a thread that sends the latest force 500 times a second with a slew limit,
//!   a ramp and a watchdog, and adds the slide rumble.
//! - `device`: what a wheel offers the writer (`FfbDevice`); `classic_hid` is the raw-HID
//!   backend for the G29 family, `fake` records what it is sent (tests).
//!
//! This file holds the frame side: the Bevy resource, plugin and systems.

mod classic_hid;
mod device;
mod feel;
mod writer;

use bevy::platform::time::Instant;
pub use classic_hid::cli_test;
pub use feel::{
    rear_slip, slide_rumble, target_force, FfbInput, FfbSettings, REAR_SLIDE_DEG, RUMBLE_MAX,
};
pub use writer::{Ffb, Status};

/// Frame side: the writer handle and the calibration state.
#[derive(bevy::prelude::Resource, Default)]
pub struct FfbRes {
    pub ffb: Option<Ffb>,
    /// Direction test played; waiting for the owner's answer.
    pub awaiting_confirm: bool,
    pub status: Status,
    /// Force (right +) we asked for this frame, before the output stage.
    pub target: f32,
    /// `--demo-wheel` without a device: show the UI with a fake status.
    pub demo: bool,
    last_resets: u32,
    hold_until: f64,
}

impl FfbRes {
    pub fn play_test(&mut self) {
        if let Some(f) = &self.ffb {
            f.send(|c| c.test = Some(Instant::now()));
            self.awaiting_confirm = true;
        }
    }
}

pub struct FfbPlugin {
    /// Start the writer thread (off for screenshots and `--no-ffb`).
    pub enabled: bool,
    pub demo: bool,
}

impl bevy::prelude::Plugin for FfbPlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        use bevy::prelude::*;
        let mut res = FfbRes {
            ffb: if self.enabled {
                Some(Ffb::start())
            } else {
                None
            },
            ..Default::default()
        };
        if self.demo && !self.enabled {
            res.demo = true;
            res.status.device = Some(("demo".into(), "Demo FFB wheel (no device)".into()));
            res.status.force = -0.35;
        }
        app.insert_resource(res)
            .add_systems(Update, ffb_system.in_set(crate::Stage::Hud))
            .add_systems(Last, ffb_on_exit);
    }
}

#[allow(clippy::too_many_arguments)]
fn ffb_system(
    mut res: bevy::prelude::ResMut<FfbRes>,
    mut wheel: bevy::prelude::ResMut<crate::wheel::WheelState>,
    sim: bevy::prelude::Res<crate::SimRes>,
    raw: bevy::prelude::Res<crate::RawInputRes>,
    flags: bevy::prelude::Res<crate::UiFlags>,
    windows: bevy::prelude::Query<&bevy::window::Window>,
    time: bevy::prelude::Res<bevy::prelude::Time>,
) {
    let res = &mut *res;
    let Some(ffb) = res.ffb.as_ref() else {
        if !wheel.ffb_label.is_empty() {
            wheel.ffb_label.clear();
        }
        return;
    };
    let status = ffb.status();
    let now = time.elapsed_secs_f64();
    let sim = &sim.0;
    let Some((key, _)) = status.device.clone() else {
        ffb.send(|c| c.active = false);
        res.status = status;
        if !wheel.ffb_label.is_empty() {
            wheel.ffb_label.clear();
        }
        return;
    };
    let set = *wheel.ffb.entry(key).or_default();
    // Steering inverted in the binding: the car's right is the wheel's left.
    let flip = wheel
        .devices
        .iter()
        .filter(|d| d.connected)
        .find_map(|d| {
            wheel
                .profile(&d.name)
                .and_then(|p| p.get(crate::wheel::Func::Steer))
                .map(|b| b.invert)
        })
        .unwrap_or(false);
    if sim.resets != res.last_resets {
        res.last_resets = sim.resets;
        res.hold_until = now + 0.5;
    }
    let focused = windows.iter().any(|w| w.focused);
    let half_lock = (wheel.settings.lock_deg as f64 / 2.0).to_radians();
    let input = FfbInput {
        torque_nm: sim.steer_torque as f32,
        speed: sim.car.telemetry().speed as f32,
        steer: sim.controls.steer as f32,
        wheel_rate: (sim.steer_rate * half_lock) as f32,
    };
    let mut target = target_force(&input, &set);
    let vel = sim.car.velocity();
    let (rear_alpha, rear_kappa) = rear_slip(sim.car.telemetry());
    let (rumble_amp, rumble_hz) = slide_rumble(
        rear_alpha,
        rear_kappa,
        (vel.x * vel.x + vel.z * vel.z).sqrt() as f32,
        set.slide_rumble,
    );
    if flip {
        target = -target;
    }
    let active = set.enabled
        && set.confirmed
        && focused
        && !flags.paused
        && !flags.frozen
        && !flags.autodrive
        && raw.0.direct_steer
        && wheel.capture.is_none()
        && now >= res.hold_until;
    let range = wheel.settings.range_deg.round().clamp(40.0, 900.0) as u16;
    ffb.send(|c| {
        c.target = target;
        c.rumble_amp = rumble_amp;
        c.rumble_hz = rumble_hz;
        c.active = active;
        c.enabled = set.enabled && set.confirmed;
        c.invert = set.invert;
        c.range_deg = range;
    });
    res.target = target;
    res.status = status;
    let label = if active { " FFB on" } else { " FFB off" };
    if wheel.ffb_label != label {
        wheel.ffb_label = label.into();
    }
}

fn ffb_on_exit(
    mut exit: bevy::prelude::MessageReader<bevy::app::AppExit>,
    mut res: bevy::prelude::ResMut<FfbRes>,
) {
    if exit.read().next().is_some() {
        if let Some(mut f) = res.ffb.take() {
            f.shutdown();
        }
    }
}
