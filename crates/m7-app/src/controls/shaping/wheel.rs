//! A steering wheel and its pedals: the driver's hands and feet are the shaping, so their
//! positions are used as they are.

use super::RawInput;

/// The steering: the road-wheel lock fraction the wheel asks for.
pub fn wheel_steer(raw: &RawInput) -> f64 {
    raw.steer.clamp(-1.0, 1.0)
}

/// (throttle, brake) from the pedals.
pub fn wheel_pedals(raw: &RawInput) -> (f64, f64) {
    (raw.throttle.clamp(0.0, 1.0), raw.brake.clamp(0.0, 1.0))
}
