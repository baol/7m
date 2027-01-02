//! A finger on the screen that steers. It goes by the gamepad's law and figures, but for two things: it
//! has no help with slides (`Hands::step`), and with the aids on the last part of its travel takes the wheels past the car's best cornering,
//! where the gamepad's stick ends. Its own figure is data (`FingerLaw`), from the touch layer's file
//! (`assets/controls/touch.ron`). That file is the game's alone: no player has one of their own, and the
//! drawer does not show it.

use super::gamepad::{opened, reach, stick_angle, without_aids, StickLaw};
use super::Aids;
use crate::CarSide;
use serde_json::Value;
use std::sync::OnceLock;

/// The finger's own figures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FingerLaw {
    /// Aids on: the share of the travel that ends at the car's best cornering [%].
    pub limit_at: f64,
}

impl FingerLaw {
    fn from_text(text: &str) -> Result<FingerLaw, String> {
        let file: Value = m7_physics::car_file::notation()
            .from_str(text)
            .map_err(|e| e.to_string())?;
        // (The one entry of `v`, which has no other.)
        let only = |v: &Value, name: &str| {
            let entries = v.as_object().filter(|o| o.len() == 1);
            let entry = entries.and_then(|o| o.get(name)).cloned();
            entry.ok_or_else(|| format!("should have {name} and nothing else, is {v}"))
        };
        let limit_at = only(&only(&file, "steering")?, "limit_at")?;
        let at = limit_at.as_f64().ok_or("limit_at should be a number")?;
        // (Each of the two parts of the travel is divided by its length.)
        if (10.0..=95.0).contains(&at) {
            Ok(FingerLaw { limit_at: at })
        } else {
            Err(format!("limit_at should be 10 to 95 %, is {at}"))
        }
    }

    /// Of the text of one of the files that are built in.
    pub(crate) fn of_file(file: &str, text: &str) -> FingerLaw {
        FingerLaw::from_text(text).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    /// The game's own.
    pub fn built_in() -> &'static FingerLaw {
        static LAW: OnceLock<FingerLaw> = OnceLock::new();
        LAW.get_or_init(|| {
            let text = include_str!("../../../../assets/controls/touch.ron");
            FingerLaw::of_file("assets/controls/touch.ron", text)
        })
    }
}

/// The road-wheel angle [deg] a finger asks for at travel `x`, -1..1. Aids off: the stick's. Aids on:
/// up to `limit_at` the stick's whole curve, which ends at the best cornering, and from there on to what the whole
/// travel gives with the aids off. The second part begins as steeply as the first ends and grows
/// steeper. Against a slide both ends are further by the angle the tail is out, as the stick's.
pub fn finger_angle(x: f64, aids: Aids, car: &CarSide, k: &StickLaw, f: &FingerLaw) -> f64 {
    let (at, out) = (f.limit_at / 100.0, x.abs().min(1.0));
    if !aids.traction || out <= at {
        let x = if aids.traction { x / at } else { x };
        return stick_angle(x, aids, car, k);
    }
    let limit = opened(x, reach(car), car);
    let whole = opened(x, without_aids(car, k).max(reach(car)), car);
    // Of the second part: how far along, and what it would give at the first one's last slope.
    let u = (out - at) / (1.0 - at);
    let on = (limit * k.power(aids) * (1.0 - at) / at).min(whole - limit);
    (limit + on * u + (whole - limit - on) * u * u).copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::shaping::tests::Rig;
    use crate::shaping::RawInput;

    const ON: Aids = Aids { traction: true };
    const OFF: Aids = Aids { traction: false };

    fn car(kmh: f64, tail: f64) -> CarSide {
        CarSide {
            speed: kmh / 3.6,
            rear_alpha: tail.to_radians(),
            ..Rig::default().car
        }
    }

    fn figures() -> (StickLaw, FingerLaw) {
        let s = Settings::fixture();
        (s.controller.stick, s.finger)
    }

    /// Aids on: the whole stick's angle at three quarters of the travel, the whole stick's
    /// without the aids at the end, or the first where that is more.
    #[test]
    fn a_finger_goes_to_the_limit_and_past_it() {
        let (k, f) = figures();
        for kmh in [0.0, 30.0, 60.0, 100.0, 150.0, 220.0, -40.0] {
            let c = car(kmh, 0.0);
            let at = |x| finger_angle(x, ON, &c, &k, &f);
            let (limit, free) = (stick_angle(1.0, ON, &c, &k), stick_angle(1.0, OFF, &c, &k));
            assert!((at(0.75) - limit).abs() < 1e-9, "{kmh}");
            assert!((at(0.375) - stick_angle(0.5, ON, &c, &k)).abs() < 1e-9);
            assert!((at(1.0) - free.max(limit)).abs() < 1e-9, "{kmh}");
            assert_eq!(at(-0.9), -at(0.9));
        }
    }

    /// A player's own figures may give less with the aids off than the best cornering: the last part
    /// of the travel then stays there and takes nothing back.
    #[test]
    fn a_finger_never_ends_short_of_the_limit() {
        let (mut k, f) = figures();
        k.least = 1.0;
        let c = car(200.0, 0.0);
        let at = |x| finger_angle(x, ON, &c, &k, &f);
        let limit = stick_angle(1.0, ON, &c, &k);
        assert!(stick_angle(1.0, OFF, &c, &k) < 0.9 * limit);
        for x in [0.75, 0.85, 1.0] {
            assert!((at(x) - limit).abs() < 1e-9, "{x}");
        }
    }

    /// The angle never falls as the finger goes out, and neither it nor its slope takes a step at the
    /// limit where there is more to give.
    #[test]
    fn the_join_is_even() {
        let (k, f) = figures();
        for (kmh, tail) in [
            (0.0, 0.0),
            (30.0, 0.0),
            (60.0, 10.0),
            (100.0, 0.0),
            (200.0, -4.0),
        ] {
            let c = car(kmh, tail);
            let at = |i: i32| finger_angle(f64::from(i) / 1000.0, ON, &c, &k, &f);
            for i in -1000..1000 {
                let step = at(i + 1) - at(i);
                assert!((0.0..0.25).contains(&step), "{kmh} {tail} {i}: {step}");
            }
            let (before, after) = (at(750) - at(749), at(751) - at(750));
            if at(1000) > 1.5 * at(750) {
                assert!((after - before).abs() < 1e-3, "{kmh}: {before} {after}");
            }
        }
    }

    /// Aids off a finger is the stick, bit for bit; against a slide both its ends open by the tail's
    /// angle.
    #[test]
    fn what_a_finger_shares_with_the_stick() {
        let (k, f) = figures();
        for (kmh, tail) in [(0.0, 0.0), (60.0, 10.0), (130.0, -4.0)] {
            let c = car(kmh, tail);
            for x in [-1.0, -0.8, -0.3, 0.0, 0.5, 0.75, 1.0] {
                let stick = stick_angle(x, OFF, &c, &k);
                assert_eq!(finger_angle(x, OFF, &c, &k, &f), stick);
            }
        }
        for x in [0.75, 1.0] {
            let end = |tail| finger_angle(-x, ON, &car(100.0, tail), &k, &f).abs();
            let lock = Rig::default().car.full_lock_deg;
            assert!((end(6.0) - (end(0.0) + 6.0).min(lock)).abs() < 1e-9, "{x}");
        }
    }

    /// `Hands::step` takes the finger's law for a finger alone.
    #[test]
    fn the_hands_know_a_finger_from_a_stick() {
        let drive = |finger| {
            let mut s = Rig::default();
            let raw = RawInput {
                steer: 1.0,
                analog_steer: true,
                finger,
                ..Default::default()
            };
            (0..1000)
                .map(|_| s.step(&raw, 28.0, 0.0, 0.0).steer)
                .last()
                .unwrap()
        };
        assert!(drive(true) > 1.5 * drive(false));
    }

    #[test]
    fn a_share_that_leaves_no_second_part_is_refused() {
        let read = FingerLaw::from_text;
        assert!(read("(steering: (limit_at: 75))").is_ok());
        assert!(read("(steering: (limit_at: 100))").is_err());
        assert!(read("(steering: (limit: 75))").is_err());
        assert!(read("(steering: (limit_at: 75, more: 1))").is_err());
    }
}
