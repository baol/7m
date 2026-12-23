//! Rates shared by the kinds of device: a value moved towards its target at a limited rate,
//! and how fast hands turn a steering wheel.

/// Stick: how fast hands can turn the steering wheel [deg/s of steering-wheel angle]. A
/// thumb-stick moves end to end in a few hundredths of a second; a driver's hands do not.
/// About 800 deg/s is a quick, skilled correction (emergency manoeuvres measured on real
/// drivers peak around 700 to 1000 deg/s). Always applied to the stick's angle mode, with
/// the aid on or off; the slide mode is the caster turning the wheel through light hands
/// and keeps its own rate.
pub const HAND_SPEED: f64 = 800.0;
/// Steering-wheel rotation for the car's full lock, lock to lock [deg] (about 1.7 turns;
/// the same figure as the wheel settings' default).
pub const WHEEL_TURN: f64 = 612.0;

/// `x` moved towards `target` for `dt` seconds, at most `up` per second when rising and
/// `down` when falling.
pub fn towards(x: f64, target: f64, up: f64, down: f64, dt: f64) -> f64 {
    if target > x {
        (x + up * dt).min(target)
    } else {
        (x - down * dt).max(target)
    }
}

/// The keyboard's rate from `steer` towards `target` (also the stick's while it flicks): the
/// centring rate (or the turn rate if faster) when the wheel moves back towards or through
/// the centre.
pub fn key_rate(steer: f64, target: f64, turn_rate: f64, centre_rate: f64) -> f64 {
    let towards_centre = target.abs() < steer.abs() || target * steer < 0.0;
    if towards_centre {
        centre_rate.max(turn_rate)
    } else {
        turn_rate
    }
}

/// The hands' steering rate in lock fractions per second (`HAND_SPEED`) on a steering wheel
/// of `wheel_turn` degrees lock to lock.
pub fn hand_rate_for(wheel_turn: f64) -> f64 {
    HAND_SPEED / (wheel_turn / 2.0)
}
