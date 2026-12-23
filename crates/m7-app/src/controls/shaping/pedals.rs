//! Pedals that are not a pedal set: how fast the throttle, brake and handbrake follow keys
//! and triggers, and the traction aid's throttle ceiling.

use super::rate::towards;
use super::RawInput;

/// Rear slip ratio above which the keyboard traction aid backs the throttle off.
const AID_SLIP: f64 = 0.12;

/// The traction aid's throttle ceiling after one tick, from `cap`: eased back while the
/// driven wheels spin (`rear_slip`), given back when they grip, 1 with the aid off. For
/// keys only (`Hands::step`).
pub fn throttle_cap(cap: f64, traction: bool, rear_slip: f64, dt: f64) -> f64 {
    if traction {
        let cap = if rear_slip > AID_SLIP {
            cap - (2.0 + 20.0 * (rear_slip - AID_SLIP)).min(8.0) * dt
        } else {
            cap + 1.2 * dt
        };
        cap.clamp(0.1, 1.0)
    } else {
        1.0
    }
}

/// (throttle, brake) after one tick on keys, the throttle under the ceiling `cap`.
pub fn keys(throttle: f64, brake: f64, cap: f64, raw: &RawInput, dt: f64) -> (f64, f64) {
    // ~0.2 s to full throttle, ~0.12 s to lift.
    let target = raw.throttle.clamp(0.0, 1.0) * cap;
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
