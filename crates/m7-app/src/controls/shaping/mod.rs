//! Driver input shaping (app side, not physics): rate-limited, speed-sensitive steering
//! with self-centring for keyboards (`keyboard`), the stick law for gamepads (a steering
//! angle, with caster countersteer when the tail slides, and flick steering: `stick`), a
//! steering wheel used as it is (`wheel`), ramped pedals (`pedals`). Runs at the physics
//! rate so it is frame-rate independent and identical in the self-test.
//!
//! One file per kind of device, over shared pieces (`rate`, `curve`, `pedals`). A kind does
//! not use another: what the stick takes from the keyboard's law while it flicks is handed
//! to it here (`Hands::step`).

pub mod curve;
pub mod keyboard;
pub mod pedals;
pub mod rate;
pub mod stick;
pub mod wheel;

pub use keyboard::*;
pub use rate::*;
pub use stick::*;

use super::CarSide;
use m7_physics::Controls;

/// Raw driver intent for one frame, from keyboard / gamepad / script.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawInput {
    /// −1 (left) .. 1 (right).
    pub steer: f64,
    /// True when `steer` is an analogue stick value (no speed limit, light smoothing).
    pub analog_steer: bool,
    /// Pedal targets 0..1.
    pub throttle: f64,
    pub brake: f64,
    pub handbrake: f64,
    /// True when pedals are analogue triggers (follow closely instead of ramping).
    pub analog_pedals: bool,
    /// Steering wheel: `steer` is the road-wheel lock fraction itself (1:1 with the wheel
    /// angle), used as is with no shaping and no aids.
    pub direct_steer: bool,
    /// Wheel pedals: throttle / brake used as is (linear, no smoothing, no aids).
    pub direct_pedals: bool,
    /// Clutch pedal 0..1 (1 = pressed), passed straight to the physics; 0 = auto clutch.
    pub clutch: f64,
    /// Stick: how far the thumb has pushed the stick, −1..1 (after the deadzone, before the
    /// response curve), for flick steering. `None` (scripts, recordings): taken back from
    /// `steer` through the gamepad's default response curve.
    pub stick_travel: Option<f64>,
}

/// The driver's aids that are on.
#[derive(Clone, Copy, Debug)]
pub struct Aids {
    /// Keyboard "throttle foot": a digital key cannot modulate, so when this is on the
    /// keyboard throttle target is eased back while the driven wheels spin up (what a
    /// driver's right foot does). Input side only; the physics never sees it. On a
    /// gamepad the same switch enables the speed-sensitive stick lock and the progressive
    /// trigger curve instead.
    pub traction: bool,
    /// Flick steering on the stick (Controller tab, saved in `controls.json`; on by
    /// default): a flick turns the wheel at the keyboard's rates instead of jumping to the
    /// stick's angle. Off: the plain proportional stick.
    pub flick: bool,
}

/// The driver's hands and feet: where the controls are now, whatever device moves them. One
/// state for all of them, so a change of device carries on from the last position.
#[derive(Clone, Copy, Debug)]
pub struct Hands {
    steer: f64,
    throttle: f64,
    brake: f64,
    handbrake: f64,
    /// Current throttle ceiling from the traction aid (0..1).
    throttle_cap: f64,
    /// State of the flick detector (stick only).
    flick: Flick,
}

impl Default for Hands {
    fn default() -> Self {
        Hands {
            steer: 0.0,
            throttle: 0.0,
            brake: 0.0,
            handbrake: 0.0,
            throttle_cap: 1.0,
            flick: Flick::default(),
        }
    }
}

impl Hands {
    /// One physics tick of `dt` seconds: the controls moved as the driver asks. Steering and
    /// pedals each follow their own device.
    pub fn step(&mut self, raw: &RawInput, aids: Aids, car: &CarSide, dt: f64) -> Controls {
        if raw.direct_steer {
            self.steer = wheel::wheel_steer(raw);
        } else if raw.analog_steer {
            self.steer = stick_steer(self.steer, &mut self.flick, raw, aids, car, key_rates, dt);
        } else {
            self.steer = key_steer(self.steer, raw, car, dt);
        }
        if !raw.analog_steer || raw.direct_steer {
            // Not the stick: a flick does not carry over to it.
            self.flick = Flick::default();
        }

        if raw.direct_pedals {
            self.throttle_cap = 1.0;
            (self.throttle, self.brake) = wheel::wheel_pedals(raw);
        } else if raw.analog_pedals {
            (self.throttle, self.brake) = pedals::triggers(self.throttle, self.brake, raw, dt);
        } else {
            self.throttle_cap =
                pedals::throttle_cap(self.throttle_cap, aids.traction, car.rear_slip, dt);
            (self.throttle, self.brake) =
                pedals::keys(self.throttle, self.brake, self.throttle_cap, raw, dt);
        }
        self.handbrake = pedals::handbrake(self.handbrake, raw, dt);

        Controls {
            steer: self.steer,
            throttle: self.throttle,
            brake: self.brake,
            clutch: raw.clutch.clamp(0.0, 1.0),
            handbrake: self.handbrake,
            shift_up: false,
            shift_down: false,
        }
    }

    /// Hands and feet off everything.
    pub fn reset(&mut self) {
        *self = Hands::default();
    }
}

/// `Hands` with its aids and the car's figures as fields, for the callers that set them one
/// by one before `update`.
#[derive(Clone, Copy, Debug)]
pub struct InputShaper {
    /// Mean front slip angle [rad], set by the sim before `update` (free-wheel return).
    pub front_alpha: f64,
    /// Road-wheel angle at full lock [deg] for the current rack travel, set by the sim.
    pub full_lock_deg: f64,
    /// The car's steering-wheel rotation lock to lock [deg] and wheelbase [m], set by the
    /// sim (the hands' speed limit is in steering-wheel degrees; the stick's corner is the
    /// car's own).
    pub wheel_turn_deg: f64,
    pub wheelbase: f64,
    /// Body-slip rate [rad/s]: yaw rate (positive left) minus the turn rate of the path
    /// (lateral acceleration / speed), set by the sim; the stick's catch in a slide.
    pub slip_rate: f64,
    pub steer: f64,
    pub throttle: f64,
    pub brake: f64,
    pub handbrake: f64,
    /// Keyboard "throttle foot": a digital key cannot modulate, so when this is on the
    /// keyboard throttle target is eased back while the driven wheels spin up (what a
    /// driver's right foot does). Input side only; the physics never sees it. On a
    /// gamepad the same switch enables the speed-sensitive stick lock and the progressive
    /// trigger curve instead.
    pub traction_aid: bool,
    /// Current throttle ceiling from the traction aid (0..1).
    pub throttle_cap: f64,
    /// Flick steering on the stick (Controller tab, saved in `controls.json`; on by
    /// default): a flick turns the wheel at the keyboard's rates instead of jumping to the
    /// stick's angle. Off: the plain proportional stick.
    pub flick: bool,
    /// State of the flick detector (stick path only).
    pub(crate) flick_state: Flick,
}

impl Default for InputShaper {
    fn default() -> Self {
        InputShaper {
            steer: 0.0,
            throttle: 0.0,
            brake: 0.0,
            handbrake: 0.0,
            traction_aid: true,
            throttle_cap: 1.0,
            front_alpha: 0.0,
            full_lock_deg: 24.7,
            wheel_turn_deg: WHEEL_TURN,
            wheelbase: STICK_WHEELBASE,
            slip_rate: 0.0,
            flick: true,
            flick_state: Flick::default(),
        }
    }
}

impl InputShaper {
    fn hands(&self) -> Hands {
        Hands {
            steer: self.steer,
            throttle: self.throttle,
            brake: self.brake,
            handbrake: self.handbrake,
            throttle_cap: self.throttle_cap,
            flick: self.flick_state,
        }
    }

    fn set_hands(&mut self, h: Hands) {
        self.steer = h.steer;
        self.throttle = h.throttle;
        self.brake = h.brake;
        self.handbrake = h.handbrake;
        self.throttle_cap = h.throttle_cap;
        self.flick_state = h.flick;
    }

    fn aids(&self) -> Aids {
        Aids {
            traction: self.traction_aid,
            flick: self.flick,
        }
    }

    fn car_side(&self, speed: f64, rear_slip: f64, rear_alpha: f64) -> CarSide {
        CarSide {
            wheel_turn_deg: self.wheel_turn_deg,
            full_lock_deg: self.full_lock_deg,
            wheelbase_m: self.wheelbase,
            speed,
            front_alpha: self.front_alpha,
            rear_alpha,
            rear_slip,
            slip_rate: self.slip_rate,
        }
    }

    /// `stick::servo_rate`.
    pub fn servo_rate(v: f64) -> f64 {
        stick::servo_rate(v)
    }

    /// `keyboard::key_steer_limit`.
    pub fn key_steer_limit(v: f64, lock: f64) -> f64 {
        keyboard::key_steer_limit(v, lock)
    }

    /// The hands' steering rate in lock fractions per second (`HAND_SPEED`).
    pub fn hand_rate() -> f64 {
        Self::hand_rate_for(WHEEL_TURN)
    }

    /// `rate::hand_rate_for`.
    pub fn hand_rate_for(wheel_turn: f64) -> f64 {
        rate::hand_rate_for(wheel_turn)
    }

    /// `keyboard::key_rates`.
    pub fn key_rates(v: f64, lock: f64) -> (f64, f64, f64) {
        keyboard::key_rates(v, lock)
    }

    /// `stick::stick_steer_limit_wb` with the roadster's wheelbase.
    pub fn stick_steer_limit(v: f64, rear_alpha: f64, lock: f64) -> f64 {
        Self::stick_steer_limit_wb(v, rear_alpha, lock, STICK_WHEELBASE)
    }

    /// `stick::stick_steer_limit_wb`.
    pub fn stick_steer_limit_wb(v: f64, rear_alpha: f64, lock: f64, wheelbase: f64) -> f64 {
        stick::stick_steer_limit_wb(v, rear_alpha, lock, wheelbase)
    }

    /// `rear_slip` is the larger driven-wheel slip ratio (positive = wheelspin).
    /// `rear_alpha` is the mean rear slip angle [rad] (how far the tail is out).
    pub fn update(
        &mut self,
        raw: &RawInput,
        speed: f64,
        rear_slip: f64,
        rear_alpha: f64,
        dt: f64,
    ) -> Controls {
        let mut hands = self.hands();
        let car = self.car_side(speed, rear_slip, rear_alpha);
        let c = hands.step(raw, self.aids(), &car, dt);
        self.set_hands(hands);
        c
    }

    /// `stick::stick_for`.
    pub fn stick_for(&self, target: f64, slip: f64, speed: f64, rear_alpha: f64) -> f64 {
        // (The rears' slip ratio is the pedals' alone.)
        let car = self.car_side(speed, 0.0, rear_alpha);
        stick::stick_for(target, slip, self.aids(), &car)
    }

    /// `stick::slip_rate_of`.
    pub fn slip_rate_of(yaw_rate: f64, lat_g: f64, speed: f64) -> f64 {
        stick::slip_rate_of(yaw_rate, lat_g, speed)
    }

    pub fn reset(&mut self) {
        let mut hands = self.hands();
        hands.reset();
        *self = InputShaper {
            traction_aid: self.traction_aid,
            flick: self.flick,
            wheel_turn_deg: self.wheel_turn_deg,
            wheelbase: self.wheelbase,
            ..InputShaper::default()
        };
        self.set_hands(hands);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_input_bypasses_shaping() {
        let mut s = InputShaper::default();
        assert!(s.traction_aid);
        s.front_alpha = 0.1; // the stick path would steer relative to this
                             // Wheel at 0.4 of lock, full throttle with the rears spinning, 30 % brake, clutch
                             // half down: all reach the physics unchanged in the very first millisecond.
        let raw = RawInput {
            steer: 0.4,
            direct_steer: true,
            throttle: 1.0,
            brake: 0.3,
            direct_pedals: true,
            clutch: 0.5,
            ..Default::default()
        };
        let c = s.update(&raw, 25.0, 0.5, 0.2, 0.001);
        assert_eq!(
            (c.steer, c.throttle, c.brake, c.clutch),
            (0.4, 1.0, 0.3, 0.5)
        );
        assert_eq!(s.throttle_cap, 1.0, "no traction aid");
        // Full lock at speed (the stick and keyboard paths limit it).
        let c = s.update(&RawInput { steer: -1.0, ..raw }, 30.0, 0.0, 0.0, 0.001);
        assert_eq!(c.steer, -1.0);
        // The same values from a stick are shaped.
        let mut p = InputShaper::default();
        let c = p.update(
            &RawInput {
                steer: 0.4,
                analog_steer: true,
                throttle: 1.0,
                analog_pedals: true,
                ..Default::default()
            },
            25.0,
            0.5,
            0.2,
            0.001,
        );
        assert!(c.steer.abs() < 0.1 && c.throttle < 0.1 && c.clutch == 0.0);
    }

    #[test]
    fn limits_are_road_wheel_angles_and_servo_slows_with_speed() {
        // The default rack's lock, the one the limits were calibrated on (held equal to the
        // physics' by a test of `cars/roadster.rs`).
        let lock = BASE_LOCK_DEG;
        // A long rack (the drift setup: 90 mm, 48 deg): full lock when parking, the same
        // road-wheel angles as the default from 50 km/h, keyboard and stick.
        let long = 48.2;
        assert_eq!(InputShaper::key_steer_limit(0.0, long), 1.0);
        for v in [14.0, 20.0, 30.0, 45.0] {
            let (a, b) = (
                InputShaper::key_steer_limit(v, long) * long,
                InputShaper::key_steer_limit(v, lock) * lock,
            );
            assert!(
                (a - b).abs() < 0.01 * b + 0.05,
                "key at {v}: {a:.2} vs {b:.2} deg"
            );
            let (a, b) = (
                InputShaper::stick_steer_limit(v, 0.0, long) * long,
                InputShaper::stick_steer_limit(v, 0.0, lock) * lock,
            );
            assert!((a - b).abs() < 1e-9, "stick at {v}: {a:.2} vs {b:.2} deg");
        }
        // Servo rate: 12 /s to 59 km/h, then (16.5 / v)^2.5.
        assert_eq!(InputShaper::servo_rate(10.0), SERVO_RATE);
        assert!((InputShaper::servo_rate(120.0 / 3.6) - 2.06).abs() < 0.02);
        assert!((InputShaper::servo_rate(160.0 / 3.6) - 1.01).abs() < 0.02);
    }

    /// The keyboard law before `key_rates` was factored out, verbatim.
    fn legacy_key(s: &mut InputShaper, raw: &RawInput, speed: f64, dt: f64) {
        let v = speed.abs();
        let lock = s.full_lock_deg.max(5.0);
        let limit = InputShaper::key_steer_limit(v, lock);
        let scale = limit / InputShaper::key_steer_limit(v, BASE_LOCK_DEG);
        let target = raw.steer.clamp(-1.0, 1.0) * limit;
        let turn_rate = scale * 2.2 / (1.0 + v / 10.0);
        let centre_rate = scale * 3.5 / (1.0 + v / 25.0);
        let towards_centre = target.abs() < s.steer.abs() || target * s.steer < 0.0;
        let rate = if towards_centre {
            centre_rate.max(turn_rate)
        } else {
            turn_rate
        };
        s.steer = towards(s.steer, target, rate, rate, dt);
    }

    /// A deterministic, busy driving sequence: (stick or key value, speed, rear slip angle,
    /// front slip angle, body-slip rate) per millisecond, with flicks, holds, slow sweeps,
    /// slides both ways and speeds from parking to 200 km/h.
    pub(super) fn busy(n: usize) -> Vec<(f64, f64, f64, f64, f64)> {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        let (mut stick, mut hold) = (0.0, 0usize);
        (0..n)
            .map(|i| {
                if hold == 0 {
                    hold = 5 + (rnd() * 300.0) as usize;
                    stick = match (rnd() * 4.0) as u32 {
                        0 => 0.0,
                        1 => {
                            if rnd() < 0.5 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        _ => rnd() * 2.0 - 1.0,
                    };
                }
                hold -= 1;
                let t = i as f64 * 0.001;
                let speed = 28.0 + 27.0 * (0.37 * t).sin();
                let ra = 0.25 * (0.9 * t).sin() * (0.23 * t).cos();
                (
                    stick,
                    speed,
                    ra,
                    0.1 * (1.7 * t).sin(),
                    0.6 * (2.3 * t).cos(),
                )
            })
            .collect()
    }

    pub(super) fn stick_raw(steer: f64) -> RawInput {
        RawInput {
            steer,
            analog_steer: true,
            ..Default::default()
        }
    }

    #[test]
    fn wheel_and_keyboard_untouched_bit_for_bit() {
        for flick in [true, false] {
            // Keyboard: the same as before `key_rates` was factored out.
            let mut s = InputShaper {
                flick,
                ..Default::default()
            };
            let mut r = s;
            for (k, (x, v, ra, fa, sr)) in busy(60_000).into_iter().enumerate() {
                s.front_alpha = fa;
                s.slip_rate = sr;
                let key = x.round();
                let raw = RawInput {
                    steer: key,
                    ..Default::default()
                };
                s.update(&raw, v, 0.0, ra, 0.001);
                legacy_key(&mut r, &raw, v, 0.001);
                assert_eq!(
                    s.steer.to_bits(),
                    r.steer.to_bits(),
                    "key, flick {flick}, step {k}"
                );
            }
            // Wheel: as is.
            let mut s = InputShaper {
                flick,
                ..Default::default()
            };
            for (x, v, ra, _, _) in busy(5_000) {
                let raw = RawInput {
                    steer: x,
                    direct_steer: true,
                    stick_travel: Some(x),
                    ..Default::default()
                };
                assert_eq!(
                    s.update(&raw, v, 0.0, ra, 0.001).steer.to_bits(),
                    x.to_bits()
                );
            }
        }
    }
}
