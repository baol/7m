//! The keyboard: rate-limited and speed-sensitive steering with self-centring, and pedals that
//! ramp. Its figures are data (`KeySettings`), the `settings` of the keyboard's device file
//! (`assets/controls/keyboard.json`), and every function here is given them: which settings a
//! run uses is decided in `controls::settings`.

use super::rate::{key_rate, towards};
use super::RawInput;
use crate::controls::CarSide;
use crate::data_file::{self, join, key, FileError, Reader};
use serde_json::Value;
use std::sync::OnceLock;

/// The game's own file, built in.
const BUILT_IN: &str = include_str!("../../../../../assets/controls/keyboard.json");
/// The form of the file this code reads (its `format`).
const FORMAT: f64 = 1.0;

/// How the keys move the controls. The game's own figures are assumed: carried unchanged from
/// the shaping before this module, no measured basis is recorded for them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeySettings {
    pub steer: KeySteer,
    pub throttle: KeyThrottle,
    pub brake: KeyBrake,
}

/// The steering keys. Rates and limits are road-wheel angles on the lock they are calibrated
/// on (`Hands::new`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeySteer {
    /// Turn rate at a standstill [lock fractions/s].
    pub turn: f64,
    /// Speed at which the turn rate has halved [m/s].
    pub turn_half_speed: f64,
    /// Centring rate at a standstill [lock fractions/s]: faster than turning in (the caster
    /// pulls the wheel back).
    pub centre: f64,
    /// Speed at which the centring rate has halved [m/s].
    pub centre_half_speed: f64,
    /// Speed at which the largest steering angle has halved [m/s].
    pub limit_half_speed: f64,
    /// Its least fraction at speed (0..1], so there is always countersteer.
    pub limit_floor: f64,
    /// Speed at which half of a longer rack's extra lock is left [m/s].
    pub extra_lock_speed: f64,
}

/// The throttle key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyThrottle {
    /// Pedal travel per second while pressed [1/s].
    pub rise: f64,
    /// Pedal travel per second when released [1/s].
    pub fall: f64,
}

/// The brake key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyBrake {
    /// How far the key presses the pedal (0..1]. Full pedal locks the rears (intended
    /// physics); a digital key presses most of the way, about the threshold of a hard stop.
    pub limit: f64,
    /// Pedal travel per second while pressed [1/s].
    pub rise: f64,
    /// Pedal travel per second when released [1/s].
    pub fall: f64,
}

impl KeySettings {
    /// The settings of a keyboard's file, `file` its name for the errors. The file is whole:
    /// a field missing or out of range refuses it. Fields this does not know are let through.
    pub fn from_text(file: &str, text: &str) -> Result<KeySettings, FileError> {
        let root = data_file::parse(file, text)?;
        let r = Reader { file, text };
        let format = r.num(r.get(&root, &[], "format")?, &[key("format")])?;
        if format != FORMAT {
            return Err(r.at("format", format!("should be {FORMAT}, is {format}")));
        }
        r.positive(r.get(&root, &[], "revision")?, &[key("revision")])?;
        let kind = r.str(&root, &[], "kind")?;
        if kind != "keyboard" {
            return Err(r.at("kind", format!("should be \"keyboard\", is \"{kind}\"")));
        }
        r.str(&root, &[], "name")?;
        let figure = |part: &str, k: &str| figure(&r, &root, part, k);
        let share = |part: &str, k: &str| {
            let x = figure(part, k)?;
            if x > 1.0 {
                let field = format!("settings.{part}.{k}");
                return Err(r.at(&field, format!("should be at most 1, is {x}")));
            }
            Ok(x)
        };
        Ok(KeySettings {
            steer: KeySteer {
                turn: figure("steer", "turn")?,
                turn_half_speed: figure("steer", "turn_half_speed")?,
                centre: figure("steer", "centre")?,
                centre_half_speed: figure("steer", "centre_half_speed")?,
                limit_half_speed: figure("steer", "limit_half_speed")?,
                limit_floor: share("steer", "limit_floor")?,
                extra_lock_speed: figure("steer", "extra_lock_speed")?,
            },
            throttle: KeyThrottle {
                rise: figure("throttle", "rise")?,
                fall: figure("throttle", "fall")?,
            },
            brake: KeyBrake {
                limit: share("brake", "limit")?,
                rise: figure("brake", "rise")?,
                fall: figure("brake", "fall")?,
            },
        })
    }

    /// The game's own settings.
    pub fn built_in() -> &'static KeySettings {
        static KEYS: OnceLock<KeySettings> = OnceLock::new();
        KEYS.get_or_init(|| {
            KeySettings::from_text("assets/controls/keyboard.json", BUILT_IN)
                .unwrap_or_else(|e| panic!("{e}"))
        })
    }
}

/// The figure `settings.<part>.<k>`, above 0.
fn figure(r: &Reader, root: &Value, part: &str, k: &str) -> Result<f64, FileError> {
    let settings = [key("settings")];
    let of = join(&settings, key(part));
    let v = r.get(root, &[], "settings")?;
    let v = r.get(v, &settings, part)?;
    let v = r.get(v, &of, k)?;
    r.positive(v, &join(&of, key(k)))
}

/// Largest keyboard steering fraction at forward speed `v` [m/s] with `lock` [deg] at
/// full lock. The limits are road-wheel angles calibrated on the full lock `base` [deg]
/// (`Hands::new`), for every car. As a road-wheel angle: `base` when parking, falling as
/// 1/(1 + (v / `limit_half_speed`)^2), never below `limit_floor` of `base`; a rack with more
/// lock adds its extra only at walking pace (fading as 1/(1 + (v / `extra_lock_speed`)^4)).
/// With the game's figures and 24.7 deg: 8.4 deg at 70 km/h, never below 4.4 deg; 0.3 of the
/// extra at 18 km/h, under 1 % from 50 km/h.
pub fn key_steer_limit(v: f64, lock: f64, base: f64, keys: &KeySettings) -> f64 {
    let k = &keys.steer;
    let lock = lock.max(5.0);
    let v = v.abs();
    let frac = (1.0 / (1.0 + (v / k.limit_half_speed).powi(2))).max(k.limit_floor);
    let extra = (lock - base).max(0.0) / (1.0 + (v / k.extra_lock_speed).powi(4));
    (frac * (base / lock) + extra / lock).min(1.0)
}

/// Keyboard steering at forward speed `v` [m/s] with `lock` [deg] at full lock: (limit,
/// turn rate, centring rate), rates in lock fractions per second. Limits and rates are
/// road-wheel angles calibrated on the lock `base` [deg], so more lock changes nothing at
/// speed (`key_steer_limit`); the rates are scaled with the limit so the time to reach
/// it is the same.
pub fn key_rates(v: f64, lock: f64, base: f64, keys: &KeySettings) -> (f64, f64, f64) {
    let k = &keys.steer;
    let limit = key_steer_limit(v, lock, base, keys);
    let scale = limit / key_steer_limit(v, base, base, keys);
    let turn_rate = scale * k.turn / (1.0 + v / k.turn_half_speed);
    let centre_rate = scale * k.centre / (1.0 + v / k.centre_half_speed);
    (limit, turn_rate, centre_rate)
}

/// The steering after one tick on the keys (`key_rates`), from `steer`; `base`: the lock the
/// limits are calibrated on [deg].
pub fn key_steer(
    steer: f64,
    raw: &RawInput,
    car: &CarSide,
    base: f64,
    keys: &KeySettings,
    dt: f64,
) -> f64 {
    let v = car.speed.abs();
    let lock = car.full_lock_deg.max(5.0);
    let (limit, turn_rate, centre_rate) = key_rates(v, lock, base, keys);
    let target = raw.steer.clamp(-1.0, 1.0) * limit;
    let rate = key_rate(steer, target, turn_rate, centre_rate);
    towards(steer, target, rate, rate, dt)
}

/// (throttle, brake) after one tick on keys, the throttle at most `limit` (0..1) of what the key
/// asks. How far the brake key asks is in `raw` already (`KeyBrake::limit`, where the keys are
/// read).
pub fn key_pedals(
    throttle: f64,
    brake: f64,
    limit: f64,
    raw: &RawInput,
    keys: &KeySettings,
    dt: f64,
) -> (f64, f64) {
    let (t, b) = (&keys.throttle, &keys.brake);
    let target = raw.throttle.clamp(0.0, 1.0) * limit;
    (
        towards(throttle, target, t.rise, t.fall, dt),
        towards(brake, raw.brake.clamp(0.0, 1.0), b.rise, b.fall, dt),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The game's own figures, each written down here and nowhere else in the code: a new
    /// default is changed in the file and here.
    #[test]
    fn the_games_figures() {
        let expected = KeySettings {
            steer: KeySteer {
                turn: 2.2,
                turn_half_speed: 10.0,
                centre: 3.5,
                centre_half_speed: 25.0,
                limit_half_speed: 14.0,
                limit_floor: 0.18,
                extra_lock_speed: 4.0,
            },
            throttle: KeyThrottle {
                rise: 5.0,
                fall: 8.0,
            },
            brake: KeyBrake {
                limit: 0.7,
                rise: 5.0,
                fall: 10.0,
            },
        };
        let read = KeySettings::from_text("keyboard.json", BUILT_IN);
        assert_eq!(read, Ok(expected));
        assert_eq!(*KeySettings::built_in(), expected);
    }

    /// The game's file with one edit, read.
    fn edited(edit: impl Fn(&mut Value)) -> Result<KeySettings, FileError> {
        let mut v: Value = serde_json::from_str(BUILT_IN).unwrap();
        edit(&mut v);
        KeySettings::from_text("keyboard.json", &serde_json::to_string_pretty(&v).unwrap())
    }

    #[test]
    fn a_wrong_file_is_refused_with_its_field() {
        let remove = |v: &mut Value, k: &str| {
            v.as_object_mut().unwrap().remove(k).expect("in the file");
        };
        // (A missing field is named with the object it is missing from.)
        let e = edited(|v| remove(&mut v["settings"]["brake"], "rise")).unwrap_err();
        assert_eq!(e.field, "settings.brake");
        assert!(e.what.contains("\"rise\" is missing"), "{e}");
        let e = edited(|v| remove(v, "settings")).unwrap_err();
        assert!(e.what.contains("\"settings\" is missing"), "{e}");

        let e = edited(|v| v["settings"]["steer"]["turn"] = json!(-2.0)).unwrap_err();
        assert_eq!(e.field, "settings.steer.turn");
        assert_eq!(e.file, "keyboard.json");
        assert!(e.line > 1, "{e}");
        let e = edited(|v| v["settings"]["throttle"]["fall"] = json!(0)).unwrap_err();
        assert_eq!(e.field, "settings.throttle.fall");
        let e = edited(|v| v["settings"]["brake"]["limit"] = json!(1.1)).unwrap_err();
        assert_eq!(e.field, "settings.brake.limit");
        let e = edited(|v| v["settings"]["steer"]["limit_floor"] = json!(1.1)).unwrap_err();
        assert_eq!(e.field, "settings.steer.limit_floor");
        let e = edited(|v| v["kind"] = json!("wheel")).unwrap_err();
        assert_eq!(e.field, "kind");
        let e = edited(|v| v["format"] = json!(2)).unwrap_err();
        assert_eq!(e.field, "format");
    }

    /// The whole pedal is a fair limit, and sections this does not read are let through.
    #[test]
    fn what_a_file_may_hold() {
        let k = edited(|v| v["settings"]["brake"]["limit"] = json!(1)).unwrap();
        assert_eq!(k.brake.limit, 1.0);
        let k = edited(|v| v["bindings"] = json!({ "brake": ["KeyS"] })).unwrap();
        assert_eq!(k, *KeySettings::built_in());
    }

    /// One figure changed changes that and nothing else: the brake's rise, pressed for 20 ms
    /// and let go.
    #[test]
    fn the_brakes_rise_is_its_own() {
        let game = *KeySettings::built_in();
        let mut slow = game;
        slow.brake.rise = game.brake.rise / 2.0;
        let on = RawInput {
            throttle: 1.0,
            brake: 1.0,
            ..Default::default()
        };
        let (mut a, mut b) = ((0.0, 0.0), (0.0, 0.0));
        for _ in 0..20 {
            a = key_pedals(a.0, a.1, 1.0, &on, &game, 0.001);
            b = key_pedals(b.0, b.1, 1.0, &on, &slow, 0.001);
            assert_eq!(a.0, b.0, "the throttle");
        }
        assert!((a.1 - 0.02 * game.brake.rise).abs() < 1e-12, "{}", a.1);
        assert!((b.1 - 0.02 * slow.brake.rise).abs() < 1e-12, "{}", b.1);
        // Let go from the same place: both fall alike.
        let off = RawInput::default();
        assert_eq!(
            key_pedals(a.0, 0.5, 1.0, &off, &game, 0.001),
            key_pedals(a.0, 0.5, 1.0, &off, &slow, 0.001)
        );
        assert_eq!(
            key_rates(20.0, 30.0, 24.7, &game),
            key_rates(20.0, 30.0, 24.7, &slow)
        );
    }
}
