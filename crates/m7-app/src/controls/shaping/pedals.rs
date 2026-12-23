//! How fast the throttle and brake follow a controller's triggers, and the handbrake whatever
//! pulls it, by the figures they are given. (The keys' pedals are the keyboard's,
//! `keyboard::key_pedals`.)

use super::rate::{towards, RiseFall};
use super::RawInput;

/// How the throttle and the brake follow the triggers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Triggers {
    pub throttle: RiseFall,
    pub brake: RiseFall,
}

/// (throttle, brake) after one tick on triggers. A trigger has ~8 mm of travel where a
/// throttle pedal has ~50 mm: the progressive curve is applied where the pad is read
/// (`curve`, default half trigger = 24 % pedal). Here the pedal follows that value with only
/// a little smoothing (~30 ms with the game's figures).
pub fn triggers(throttle: f64, brake: f64, raw: &RawInput, k: &Triggers, dt: f64) -> (f64, f64) {
    let (t, b) = (&k.throttle, &k.brake);
    (
        towards(throttle, raw.throttle.clamp(0.0, 1.0), t.rise, t.fall, dt),
        towards(brake, raw.brake.clamp(0.0, 1.0), b.rise, b.fall, dt),
    )
}

/// The handbrake after one tick, on any device, at that device's rates.
pub fn handbrake(handbrake: f64, raw: &RawInput, k: &RiseFall, dt: f64) -> f64 {
    towards(handbrake, raw.handbrake.clamp(0.0, 1.0), k.rise, k.fall, dt)
}
