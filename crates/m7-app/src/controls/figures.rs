//! The figures of a kind of device's settings, one table per kind: each figure's place in the
//! file, its name for a person, unit, range and what it does. Whatever reads, writes, shows or
//! sets a figure goes by the table. It holds no values: the game's are in the game's file, the
//! frozen ones in the fixture.

use super::device_file::DeviceFile;
use super::shaping::KeySettings;
use crate::data_file::FileError;

/// One figure of the settings `S`.
#[allow(dead_code)] // (The label, the description and `get` are for the drawer and the channel.)
pub struct Figure<S> {
    /// Its place under the file's `settings` (`brake.rise`).
    pub path: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    /// The least and the most it may be. The ranges are assumed: wide enough to feel what the
    /// figure does, on neither side a measured limit.
    pub min: f64,
    pub max: f64,
    pub description: &'static str,
    get: fn(&S) -> f64,
    set: fn(&mut S, f64),
}

/// A kind's table: `"place in the file" = its field, label, unit, least, most, description;`.
macro_rules! figures {
    ($s:ty: $($path:literal = $($field:ident).+, $label:literal, $unit:literal,
        $min:literal, $max:literal, $what:literal;)+) => {
        &[$(Figure {
            path: $path,
            label: $label,
            unit: $unit,
            min: $min,
            max: $max,
            description: $what,
            get: |s: &$s| s.$($field).+,
            set: |s: &mut $s, x: f64| s.$($field).+ = x,
        }),+]
    };
}

/// The keyboard's.
pub static KEYBOARD: &[Figure<KeySettings>] = figures! { KeySettings:
    "steer.turn" = steer.turn, "Turn-in speed", "full locks per second", 0.2, 10.0,
        "how fast the wheel turns while a steering key is held, standing still";
    "steer.turn_half_speed" = steer.turn_half_speed, "Turn-in halves at", "m/s", 1.0, 60.0,
        "the speed at which it turns in half as fast";
    "steer.centre" = steer.centre, "Return speed", "full locks per second", 0.2, 10.0,
        "how fast the wheel comes back when the key is let go, standing still; it never comes \
         back slower than it turns in";
    "steer.centre_half_speed" = steer.centre_half_speed, "Return halves at", "m/s", 1.0, 90.0,
        "the speed at which it comes back half as fast";
    "steer.limit_half_speed" = steer.limit_half_speed, "Reach halves at", "m/s", 1.0, 60.0,
        "the speed at which a held key steers half as far as when parking";
    "steer.limit_floor" = steer.limit_floor, "Least reach", "share of full lock", 0.01, 1.0,
        "a held key always steers at least this far, however fast";
    "steer.extra_lock_speed" = steer.extra_lock_speed, "Parking lock halves at", "m/s", 0.5, 30.0,
        "a car with more lock than the reference: the speed at which half of its extra lock is \
         left";
    "throttle.rise" = throttle.rise, "Throttle press speed", "pedal travels per second", 0.5, 20.0,
        "how fast the throttle goes down while its key is held";
    "throttle.fall" = throttle.fall, "Throttle release speed", "pedal travels per second",
        0.5, 20.0,
        "how fast the throttle comes up when its key is let go";
    "brake.limit" = brake.limit, "Brake full press", "share of pedal", 0.05, 1.0,
        "how far a held brake key presses; 1 is all the way, which locks wheels";
    "brake.rise" = brake.rise, "Brake press speed", "pedal travels per second", 0.5, 20.0,
        "how fast the brake goes down while its key is held";
    "brake.fall" = brake.fall, "Brake release speed", "pedal travels per second", 0.5, 20.0,
        "how fast the brake comes up when its key is let go";
    "handbrake.rise" = handbrake.rise, "Handbrake pull speed", "lever travels per second",
        0.5, 20.0,
        "how fast the handbrake comes on";
    "handbrake.fall" = handbrake.fall, "Handbrake release speed", "lever travels per second",
        0.5, 20.0,
        "how fast the handbrake lets go";
};

impl<S> Figure<S> {
    /// `x` if it is within the range.
    pub fn check(&self, x: f64) -> Result<f64, String> {
        let (min, max, unit) = (self.min, self.max, self.unit);
        if (min..=max).contains(&x) {
            Ok(x)
        } else {
            Err(format!("should be {min} to {max} {unit}, is {x}"))
        }
    }

    /// Sets it to `x`, in its unit.
    pub fn put(&self, s: &mut S, x: f64) {
        (self.set)(s, x);
    }
}

/// The settings of a kind's file: every figure of its `table`, there and within its range.
pub fn read<S: Default>(table: &[Figure<S>], file: &DeviceFile) -> Result<S, FileError> {
    let mut s = S::default();
    for f in table {
        let x = file.number(f.path)?;
        let x = f.check(x).map_err(|e| file.refused(f.path, e))?;
        f.put(&mut s, x);
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file::edited;
    use crate::controls::settings::{Settings, KEYBOARD_FIXTURE};
    use serde_json::json;

    /// The table walked: each figure is named and described, set alone changes nothing else,
    /// takes the ends of its range from a file and is refused beyond them, by its field.
    #[test]
    fn every_figure_is_its_own() {
        let frozen = Settings::fixture().keys;
        for f in KEYBOARD {
            assert!(!f.unit.is_empty() && !f.description.is_empty(), "{}", f.path);
            assert!(!f.label.is_empty() && f.label.len() <= 32, "{}", f.path);
            let mut s = frozen;
            let x = f.min + 0.4 * (f.max - f.min);
            f.put(&mut s, x);
            for g in KEYBOARD {
                let same = f.path == g.path;
                let expected = if same { x } else { (g.get)(&frozen) };
                assert!(((g.get)(&s) - expected).abs() < 1e-9, "{} by {}", g.path, f.path);
            }
            let (part, name) = f.path.split_once('.').expect("part.name");
            let read = |x: f64| {
                let text = edited(KEYBOARD_FIXTURE, |v| v["settings"][part][name] = json!(x));
                KeySettings::from_text("keyboard.json", &text)
            };
            assert!(read(f.min).is_ok() && read(f.max).is_ok(), "{}", f.path);
            for x in [0.9 * f.min, 1.1 * f.max] {
                let e = read(x).unwrap_err();
                assert_eq!(e.field, format!("settings.{}", f.path));
                assert!(e.line > 1 && e.what.contains(f.unit), "{e}");
            }
        }
    }
}
