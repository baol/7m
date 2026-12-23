//! The controller every car of the sim has: one pair of hands (`shaping::Hands`), told each
//! tick what is asked of it, whoever asks (a player's devices, a script, a recording).

use super::settings::Settings;
use super::shaping::{Aids, Hands, RawInput};
use super::{CarSide, Controller};
use m7_physics::Controls;

/// Hands that do what they were last told (`set`).
#[derive(Clone, Copy, Debug)]
pub struct Scripted {
    hands: Hands,
    raw: RawInput,
    aids: Aids,
}

impl Scripted {
    /// Hands off everything, asked for nothing. `base_lock_deg`: the full lock the shaping is
    /// calibrated on; `settings`: the devices' and the aids' figures (`Hands::new`).
    pub fn new(base_lock_deg: f64, settings: Settings) -> Scripted {
        Scripted {
            hands: Hands::new(base_lock_deg, settings),
            raw: RawInput::default(),
            aids: Aids::default(),
        }
    }

    /// What the steps from here on ask for, until it is set again.
    pub fn set(&mut self, raw: &RawInput, aids: Aids) {
        self.raw = *raw;
        self.aids = aids;
    }

    /// Where the hands and feet are now.
    pub fn hands(&self) -> &Hands {
        &self.hands
    }

    /// To start a replay from the recorded steering (`road_eval`).
    #[cfg(test)]
    pub fn hands_mut(&mut self) -> &mut Hands {
        &mut self.hands
    }
}

impl Controller for Scripted {
    fn step(&mut self, car: &CarSide, dt: f64) -> Controls {
        self.hands.step(&self.raw, self.aids, car, dt)
    }

    /// What was asked for and the aids stay: they are the driver's, not the car's.
    fn reset(&mut self) {
        self.hands.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::super::shaping::TEST_BASE_LOCK_DEG;
    use super::*;

    const CAR: CarSide = CarSide {
        wheel_turn_deg: 612.0,
        full_lock_deg: 24.7,
        wheelbase_m: 2.225,
        speed: 15.0,
        front_alpha: 0.02,
        rear_alpha: 0.01,
        // (The wheels spin: the traction aid's ceiling comes down too.)
        rear_slip: 0.4,
        slip_rate: 0.1,
    };

    fn bits(c: &Controls) -> [u64; 5] {
        [c.steer, c.throttle, c.brake, c.clutch, c.handbrake].map(f64::to_bits)
    }

    /// A reset in the middle of a key press, and in the middle of a flick of the stick: the
    /// controller goes on bit for bit as a new one that is asked the same, the aids as they
    /// were set.
    #[test]
    fn a_reset_starts_from_rest() {
        let settings = Settings::built_in();
        let keys = RawInput {
            steer: 1.0,
            throttle: 1.0,
            brake: 0.7,
            handbrake: 1.0,
            ..Default::default()
        };
        let stick = RawInput {
            steer: 1.0,
            analog_steer: true,
            stick_travel: Some(1.0),
            ..keys
        };
        for raw in [keys, stick] {
            for (traction, flick) in [(true, true), (true, false), (false, true), (false, false)] {
                let aids = Aids { traction, flick };
                let mut used = Scripted::new(TEST_BASE_LOCK_DEG, settings);
                used.set(&raw, aids);
                for _ in 0..80 {
                    used.step(&CAR, 0.001);
                }
                let h = used.hands();
                assert!(h.steer() > 0.0 && h.throttle() > 0.0, "mid press: {h:?}");
                used.reset();
                // (`Debug` shows every field: the flick's state and the aid's ceiling too.)
                assert_eq!(
                    format!("{:?}", used.hands()),
                    format!("{:?}", Hands::new(TEST_BASE_LOCK_DEG, settings))
                );
                // Not set again: what was asked for is kept.
                let mut new = Scripted::new(TEST_BASE_LOCK_DEG, settings);
                new.set(&raw, aids);
                for k in 0..500 {
                    let (a, b) = (used.step(&CAR, 0.001), new.step(&CAR, 0.001));
                    assert_eq!(bits(&a), bits(&b), "{raw:?}, {aids:?}, step {k}");
                }
            }
        }
    }
}
