//! The traction aid, the player's (`Aids::traction`): a layer over the throttle, whichever
//! kind of device gave it. It gives a ceiling from the driven wheels' slip and knows no
//! device; `Hands::step` decides whose throttle goes under it, today the keys' alone.

/// Slip ratio of the driven wheels above which the aid backs the throttle off. An assumed
/// figure, as the ramp's 2, 20 and 8 [1/s] below: carried unchanged from the shaping before
/// this module, no measured basis is recorded for them.
const AID_SLIP: f64 = 0.12;

/// The traction aid's throttle ceiling after one tick, from `cap`: eased back while the
/// driven wheels spin (`rear_slip`), given back when they grip, 1 with the aid off.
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
