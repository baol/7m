//! What passes between a player's seat and the game once a drawn frame: `Actions` down
//! (what the player asks for), `CarFeel` up (what the car does to the hands). What passes
//! once a physics step is `Controller` and `CarSide`, in the parent module.

// until Task 4 of the controller interface plan reads it
#![cfg_attr(not(test), allow(dead_code))]

use super::function::FunctionSet;
use super::shaping::RawInput;

/// Whose devices: 0 is player 1's (as `views::ViewId` for the views).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Player(pub usize);

impl Player {
    /// Player 1.
    pub const FIRST: Player = Player(0);
}

/// A kind of device.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeviceKind {
    Keyboard,
    Controller,
    /// A steering wheel with its pedals.
    Wheel,
    /// The controls drawn on a touch screen.
    Touch,
}

/// Which kind of device the positions in `Actions::raw` came from; `None`: no device (a
/// script, or nothing read yet).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Source {
    pub steer: Option<DeviceKind>,
    /// Throttle and brake.
    pub pedals: Option<DeviceKind>,
}

/// What a player asks for in one drawn frame. The player's seat owns and fills it, once a
/// frame; the game reads it. The physics steps of the frame, none or many, all run on the
/// same one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Actions {
    /// The functions given in this frame, each press in one frame only.
    pub pressed: FunctionSet,
    /// The functions whose control is down in this frame.
    pub held: FunctionSet,
    /// The positions asked for, merged from the player's devices, before shaping.
    pub raw: RawInput,
    /// What gave those positions.
    pub from: Source,
    /// The traction aid, the player's setting (`shaping::Aids::traction`).
    pub aid: bool,
    /// Flick steering on the stick, the player's setting (`shaping::Aids::flick`).
    pub flick: bool,
}

impl Default for Actions {
    /// Nothing asked for; both aids on, as a new player has them.
    fn default() -> Self {
        Actions {
            pressed: FunctionSet::default(),
            held: FunctionSet::default(),
            raw: RawInput::default(),
            from: Source::default(),
            aid: true,
            flick: true,
        }
    }
}

/// What the car does to its driver's hands, once a drawn frame, from the state after the
/// frame's last physics step. The game's force-feedback system (`ffb`) fills it from the
/// player's car; the feel stage reads it, as `ffb::FfbInput` (in f32) and as the slide
/// rumble's input.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct CarFeel {
    /// Steering-wheel torque from the tie rods [Nm], positive pushes the wheel to the
    /// right; low-passed (`SimCar::steer_torque`). Read as `FfbInput::torque_nm`.
    pub steer_torque_nm: f64,
    /// Speed of the player's steering wheel [rad/s], right positive: the car's
    /// `SimCar::steer_rate` [lock fractions/s] times half the wheel's rotation for full
    /// lock [rad], a setting of the wheel. Read as `FfbInput::wheel_rate` (damping).
    pub wheel_rate: f64,
    /// Steering position, −1..1 of lock, right positive (the car's `Controls::steer` of
    /// the last step). Read as `FfbInput::steer` (centring).
    pub steer: f64,
    /// Forward speed [m/s], negative in reverse, from the telemetry. Read as
    /// `FfbInput::speed`. (The rumble's gate takes the horizontal speed instead, from the
    /// car's velocity: in a slide the two differ.)
    pub speed: f64,
    /// Mean slip angle of the rear axle [rad] (`ffb::rear_slip`). Read by the rumble.
    pub rear_alpha: f64,
    /// Mean slip ratio of the rear axle, positive = wheelspin (`ffb::rear_slip`). Read by
    /// the rumble.
    pub rear_kappa: f64,
    /// How many times the car was put somewhere else (`SimCar::resets`, wrapping). Read by
    /// the force's gate: it holds the force off for a moment after a change.
    pub resets: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_seat_asks_for_nothing_with_the_aids_on() {
        let a = Actions::default();
        assert!(a.pressed.is_empty() && a.held.is_empty());
        assert_eq!(a.raw, RawInput::default());
        assert_eq!(a.from.steer, None);
        assert_eq!(a.from.pedals, None);
        // The sim's defaults.
        let aids = crate::controls::shaping::Aids::default();
        assert!(a.aid && a.flick);
        assert_eq!((a.aid, a.flick), (aids.traction, aids.flick));
        assert_eq!(Player::default(), Player::FIRST);
    }
}
