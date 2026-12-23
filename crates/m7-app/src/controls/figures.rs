//! The figures of a kind of device's settings, one table per kind: each figure's place in the
//! file, its name for a person, unit, range and what it does. Whatever reads, writes, shows or
//! sets a figure goes by the table. It holds no values: the game's are in the game's file, the
//! frozen ones in the fixture.

use super::device_file::DeviceFile;
use super::shaping::KeySettings;
use crate::data_file::{sig, FileError};
use serde_json::{json, Value};

/// One figure of the settings `S`.
pub struct Figure<S> {
    /// Its place under the file's `settings` (`brake.press_speed`).
    pub path: &'static str,
    pub label: &'static str,
    /// The unit of the file and the screen. (The settings hold a km/h figure in m/s.)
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

/// The keyboard's table as a group among the setup's: its key and its title. On the control
/// channel a figure is `keyboard.<path>`.
pub const KEYBOARD_GROUP: (&str, &str) = ("keyboard_feel", "Keyboard feel");

/// The keyboard's parts, what a key does: the first word of its figures' paths and the name
/// shown over them.
pub const KEYBOARD_PARTS: [(&str, &str); 4] = [
    ("steer", "Steering"),
    ("throttle", "Throttle"),
    ("brake", "Brake"),
    ("handbrake", "Handbrake"),
];

/// The part a figure belongs to: the first word of its path.
pub fn part<S>(f: &Figure<S>) -> &'static str {
    f.path.split('.').next().unwrap_or(f.path)
}

/// The keyboard's figure the control channel calls `name`.
pub fn keyboard_figure(name: &str) -> Option<&'static Figure<KeySettings>> {
    let path = name.strip_prefix("keyboard.")?;
    KEYBOARD.iter().find(|f| f.path == path)
}

/// The keyboard's.
pub static KEYBOARD: &[Figure<KeySettings>] = figures! { KeySettings:
    "steer.turn_in_speed" = steer.turn_in_speed, "Turn-in speed", "full locks per second",
        0.2, 10.0,
        "how fast the wheel turns while a steering key is held, standing still";
    "steer.turn_in_halves_at" = steer.turn_in_halves_at, "Turn-in halves at", "km/h", 5.0, 200.0,
        "the speed at which the wheel turns in half as fast";
    "steer.return_speed" = steer.return_speed, "Return speed", "full locks per second", 0.2, 10.0,
        "how fast the wheel comes back when the key is let go, standing still; it never comes \
         back slower than it turns in";
    "steer.return_halves_at" = steer.return_halves_at, "Return halves at", "km/h", 5.0, 300.0,
        "the speed at which the wheel comes back half as fast";
    "steer.reach_halves_at" = steer.reach_halves_at, "Reach halves at", "km/h", 5.0, 200.0,
        "the speed at which the reach of a held steering key, how far it steers, is half of \
         what it is when parking";
    "steer.least_reach" = steer.least_reach, "Least reach", "share of full lock", 0.01, 1.0,
        "a held steering key always reaches at least this far, however fast";
    "steer.reach_sharpness" = steer.reach_sharpness, "Reach sharpness", "power", 1.0, 8.0,
        "how sharply the reach of a held steering key shrinks around the speed at which it \
         halves; meant as a whole number, a fraction works";
    "steer.parking_lock_halves_at" = steer.parking_lock_halves_at, "Parking lock halves at",
        "km/h", 2.0, 100.0,
        "a car with more lock than the reference: the speed at which half of its extra lock is \
         left";
    "steer.parking_lock_sharpness" = steer.parking_lock_sharpness, "Parking lock sharpness",
        "power", 1.0, 8.0,
        "how sharply the extra lock of a car with more than the reference goes away around the \
         speed at which it halves; meant as a whole number, a fraction works";
    "throttle.press_speed" = throttle.press_speed, "Throttle press speed",
        "pedal travels per second", 0.5, 20.0,
        "how fast the throttle goes down while its key is held; 5 is a fifth of a second for \
         all of it";
    "throttle.release_speed" = throttle.release_speed, "Throttle release speed",
        "pedal travels per second", 0.5, 20.0,
        "how fast the throttle comes up when its key is let go";
    "throttle.full_press" = throttle.full_press, "Throttle full press", "share of pedal", 0.05, 1.0,
        "how far a held throttle key presses";
    "brake.full_press" = brake.full_press, "Brake full press", "share of pedal", 0.05, 1.0,
        "how far a held brake key presses; 1 is all the way, which locks wheels";
    "brake.press_speed" = brake.press_speed, "Brake press speed", "pedal travels per second",
        0.5, 20.0,
        "how fast the brake goes down while its key is held";
    "brake.release_speed" = brake.release_speed, "Brake release speed", "pedal travels per second",
        0.5, 20.0,
        "how fast the brake comes up when its key is let go";
    "handbrake.pull_speed" = handbrake.rise, "Handbrake pull speed", "lever travels per second",
        0.5, 20.0,
        "how fast the handbrake comes on";
    "handbrake.release_speed" = handbrake.fall, "Handbrake release speed",
        "lever travels per second", 0.5, 20.0,
        "how fast the handbrake lets go";
};

impl<S> Figure<S> {
    /// Its part of the settings and its name there.
    fn place(&self) -> (&'static str, &'static str) {
        self.path.split_once('.').expect("a part and a name")
    }

    /// How many of its unit are one of the settings'.
    fn per(&self) -> f64 {
        if self.unit == "km/h" {
            3.6
        } else {
            1.0
        }
    }

    /// What it is set to, in its unit, without the noise of the conversion.
    pub fn value(&self, s: &S) -> f64 {
        sig((self.get)(s) * self.per())
    }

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
        (self.set)(s, x / self.per());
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

/// A file's JSON as it is written.
fn written(v: &Value) -> String {
    format!("{v:#}\n")
}

/// A player's `text` with the figures of `table` it lacks (an older game wrote it) taken from
/// `game`, the text of the game's file; and which those are. None with nothing to add.
pub fn completed<S>(
    table: &[Figure<S>],
    game: &str,
    text: &str,
) -> Option<(String, Vec<&'static str>)> {
    let game: Value = serde_json::from_str(game).ok()?;
    let mut mine: Value = serde_json::from_str(text).ok()?;
    let settings = mine.get_mut("settings")?.as_object_mut()?;
    let mut added = Vec::new();
    for f in table {
        let (part, name) = f.place();
        let part_of = settings.entry(part).or_insert_with(|| json!({}));
        let part_of = part_of.as_object_mut()?;
        if !part_of.contains_key(name) {
            part_of.insert(name.to_string(), game["settings"][part][name].clone());
            added.push(f.path);
        }
    }
    (!added.is_empty()).then(|| (written(&mine), added))
}

/// A whole file for the player: `base` (theirs, or the game's) with every figure of `table`
/// as in `s`, and `made_from`, the name and revision of the game's file, `game`.
pub fn to_text<S>(table: &[Figure<S>], game: &str, base: &str, s: &S) -> String {
    let read = |text| serde_json::from_str::<Value>(text).expect("a file read before");
    let (game, mut v) = (read(game), read(base));
    for f in table {
        let (part, name) = f.place();
        v["settings"][part][name] = json!(f.value(s));
    }
    v["made_from"] = json!({ "file": game["kind"], "revision": game["revision"] });
    written(&v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file::edited;
    use crate::controls::settings::{Settings, KEYBOARD_FIXTURE};

    /// Every figure's part has its name, and every named part has a figure.
    #[test]
    fn every_part_is_named() {
        for f in KEYBOARD {
            assert!(KEYBOARD_PARTS.iter().any(|p| p.0 == part(f)), "{}", f.path);
        }
        for (p, _) in KEYBOARD_PARTS {
            assert!(KEYBOARD.iter().any(|f| part(f) == p), "{p}");
        }
    }

    /// The manual's table of the keyboard has these figures, in this order, by the same unit
    /// and words. (Its values are the game's file's, written by hand.)
    #[test]
    fn the_manuals_table_is_this_one() {
        let manual = include_str!("../../../../docs/manual.md");
        let cells = |l: &str| l.split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>();
        let (_, table) = manual.split_once("| Figure | Game's | Unit |").expect("the table");
        let rows = table.lines().skip(2).take_while(|l| l.starts_with('|'));
        let rows: Vec<_> = rows.map(cells).collect();
        assert_eq!(rows.len(), KEYBOARD.len());
        for (row, f) in rows.iter().zip(KEYBOARD) {
            assert_eq!(row[1], format!("`{}`", f.path));
            assert_eq!((row[3].as_str(), row[4].as_str()), (f.unit, f.description));
        }
    }

    /// The table walked: each figure set alone changes nothing else, takes the ends of its range
    /// from a file and is refused beyond them, by its field.
    #[test]
    fn every_figure_is_its_own() {
        let frozen = Settings::fixture().keys;
        for f in KEYBOARD {
            let mut s = frozen;
            let x = f.min + 0.4 * (f.max - f.min);
            f.put(&mut s, x);
            for g in KEYBOARD {
                let same = f.path == g.path;
                let expected = if same { x } else { g.value(&frozen) };
                let got = g.value(&s);
                assert!((got - expected).abs() < 1e-9, "{} by {}", g.path, f.path);
            }
            let (part, name) = f.place();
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
