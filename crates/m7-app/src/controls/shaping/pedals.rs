//! Pedals that are not a pedal set: how fast the throttle, brake and handbrake follow keys
//! and triggers.

use super::rate::towards;
use super::RawInput;

/// (throttle, brake) after one tick on keys, the throttle at most `limit` (0..1) of what the key
/// asks.
pub fn keys(throttle: f64, brake: f64, limit: f64, raw: &RawInput, dt: f64) -> (f64, f64) {
    // ~0.2 s to full throttle, ~0.12 s to lift.
    let target = raw.throttle.clamp(0.0, 1.0) * limit;
    (
        towards(throttle, target, 5.0, 8.0, dt),
        // ~0.2 s to the key brake target, quick release.
        towards(brake, raw.brake.clamp(0.0, 1.0), 1.0 / 0.2, 10.0, dt),
    )
}

/// (throttle, brake) after one tick on triggers. A trigger has ~8 mm of travel where a
/// throttle pedal has ~50 mm: the progressive curve is applied where the pad is read
/// (`curve`, default half trigger = 24 % pedal). Here the pedal follows that value with only
/// ~30 ms of smoothing.
pub fn triggers(throttle: f64, brake: f64, raw: &RawInput, dt: f64) -> (f64, f64) {
    (
        towards(throttle, raw.throttle.clamp(0.0, 1.0), 30.0, 40.0, dt),
        towards(brake, raw.brake.clamp(0.0, 1.0), 20.0, 20.0, dt),
    )
}

/// The handbrake after one tick, on any device.
pub fn handbrake(handbrake: f64, raw: &RawInput, dt: f64) -> f64 {
    towards(handbrake, raw.handbrake.clamp(0.0, 1.0), 10.0, 10.0, dt)
}
