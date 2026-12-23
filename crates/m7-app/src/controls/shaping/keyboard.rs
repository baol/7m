//! Keyboard steering: rate-limited and speed-sensitive, with self-centring. (Its pedals are
//! `pedals::keys`.)

use super::rate::{key_rate, towards};
use super::RawInput;
use crate::controls::CarSide;

/// Keyboard brake pedal target. Full pedal locks the rears (intended physics); a digital
/// key presses most of the way, which is about the threshold of a hard stop.
pub const KEY_BRAKE: f64 = 0.7;

/// Road-wheel angle at full lock with the roadster's default rack [deg]: the keyboard and
/// stick limits are road-wheel angles calibrated on it, for every car, so a setup with more
/// lock gets the same angles at speed and its extra lock only where it is used (parking,
/// opposite lock). The roadster's lock as the physics computes it from the front suspension
/// at full rack travel on macOS, Apple silicon; on another platform the physics' own figure
/// may differ from it in the last digit. A test in `cars/roadster.rs` holds the two
/// together.
pub const BASE_LOCK_DEG: f64 = 24.70004945873819;

/// Largest keyboard steering fraction at forward speed `v` [m/s] with `lock` [deg] at
/// full lock. As a road-wheel angle: the default rack's full lock (24.7 deg) when parking,
/// falling as 1/(1 + (v / 14 m/s)^2) (8.4 deg at 70 km/h), never below 4.4 deg so there
/// is always countersteer; a rack with more lock adds its extra only at walking pace
/// (fading as 1/(1 + (v / 4 m/s)^4): 0.3 of it at 18 km/h, under 1 % from 50 km/h).
pub fn key_steer_limit(v: f64, lock: f64) -> f64 {
    let (lock, base) = (lock.max(5.0), BASE_LOCK_DEG);
    let v = v.abs();
    let frac = (1.0 / (1.0 + (v / 14.0).powi(2))).max(0.18);
    let extra = (lock - base).max(0.0) / (1.0 + (v / 4.0).powi(4));
    (frac * (base / lock) + extra / lock).min(1.0)
}

/// Keyboard steering at forward speed `v` [m/s] with `lock` [deg] at full lock: (limit,
/// turn rate, centring rate), rates in lock fractions per second. Limits and rates are
/// road-wheel angles calibrated on the default lock, so more lock changes nothing at
/// speed (`key_steer_limit`); the rates are scaled with the limit so the time to reach
/// it is the same. Also the stick's rates while it flicks.
pub fn key_rates(v: f64, lock: f64) -> (f64, f64, f64) {
    let limit = key_steer_limit(v, lock);
    let scale = limit / key_steer_limit(v, BASE_LOCK_DEG);
    // Steering-wheel rate in lock fractions per second (default lock), slower at speed.
    let turn_rate = scale * 2.2 / (1.0 + v / 10.0);
    // Self-centring is faster than turning in (the caster pulls the wheel back).
    let centre_rate = scale * 3.5 / (1.0 + v / 25.0);
    (limit, turn_rate, centre_rate)
}

/// The steering after one tick on the keys (`key_rates`), from `steer`.
pub fn key_steer(steer: f64, raw: &RawInput, car: &CarSide, dt: f64) -> f64 {
    let v = car.speed.abs();
    let lock = car.full_lock_deg.max(5.0);
    let (limit, turn_rate, centre_rate) = key_rates(v, lock);
    let target = raw.steer.clamp(-1.0, 1.0) * limit;
    let rate = key_rate(steer, target, turn_rate, centre_rate);
    towards(steer, target, rate, rate, dt)
}
