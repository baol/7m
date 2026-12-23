//! The figures of each kind of device's settings, and of the aids', one description per kind
//! (`Kind`): its table of figures (each one's place in the file, its name for a person, unit,
//! range and what it does), which of them stay in order, and where the kind belongs (its files,
//! its group on the screen, its part of the `Settings`). Whatever reads, writes, shows or sets a
//! figure goes by it, through the list of them all (`GROUPS`). No value is written here: the
//! game's are in the game's file, the frozen ones in the fixture.

use super::device_file::DeviceFile;
use super::settings::Settings;
use super::shaping::KeySettings;
use crate::data_file::{digits, sig, FileError};
use crate::paths;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// What is told of a figure.
pub struct Row {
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
}

/// One figure of the settings `S`.
pub struct Figure<S> {
    pub row: Row,
    get: fn(&S) -> f64,
    set: fn(&mut S, f64),
}

/// A kind's table: `"place in the file" = its field, label, unit, least, most, description;`.
macro_rules! figures {
    ($s:ty: $($path:literal = $($field:ident).+, $label:literal, $unit:literal,
        $min:literal, $max:literal, $what:literal;)+) => {
        &[$(Figure {
            row: Row {
                path: $path,
                label: $label,
                unit: $unit,
                min: $min,
                max: $max,
                description: $what,
            },
            get: |s: &$s| s.$($field).+,
            set: |s: &mut $s, x: f64| s.$($field).+ = x,
        }),+]
    };
}

/// Where the drawer shows a kind's figures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// At the top of the Keyboard tab, unfolded.
    KeyboardTab,
}

/// All there is to say of a kind whose settings are `S`.
pub struct Kind<S: 'static> {
    /// Its file's `kind`, and the first word of its figures on the control channel
    /// (`keyboard.brake.press_speed`).
    word: &'static str,
    /// Its group among the setup's: key and title.
    key: &'static str,
    title: &'static str,
    shown: Shown,
    /// Its parts: the first word of its figures' paths and the name shown over them.
    parts: &'static [(&'static str, &'static str)],
    table: &'static [Figure<S>],
    /// The figures that stay in order, by their paths: in each pair the second is above the
    /// first. (What changes between the two is divided by their distance.)
    order: &'static [(&'static str, &'static str)],
    /// The game's own file: its name for the errors, and its text, built in.
    game_file: &'static str,
    pub text: &'static str,
    /// The game's own settings, read once.
    game: fn() -> &'static S,
    of: fn(&Settings) -> &S,
    of_mut: fn(&mut Settings) -> &mut S,
    /// The player's own file, under the folder of their files.
    pub(super) file: fn(&Path) -> PathBuf,
}

/// Every kind, in the order the control channel lists them.
pub static GROUPS: &[&dyn FigureGroup] = &[&KEYBOARD];

pub static KEYBOARD: Kind<KeySettings> = Kind {
    word: "keyboard",
    key: "keyboard_feel",
    title: "Keyboard feel",
    shown: Shown::KeyboardTab,
    parts: &[
        ("steer", "Steering"),
        ("throttle", "Throttle"),
        ("brake", "Brake"),
        ("handbrake", "Handbrake"),
    ],
    table: KEYBOARD_TABLE,
    order: &[],
    game_file: "assets/controls/keyboard.json",
    text: include_str!("../../../../assets/controls/keyboard.json"),
    game: KeySettings::built_in,
    of: |s| &s.keys,
    of_mut: |s| &mut s.keys,
    file: paths::keyboard_file,
};

/// The keyboard's figures.
const KEYBOARD_TABLE: &[Figure<KeySettings>] = figures! { KeySettings:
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

impl Row {
    /// The part it belongs to: the first word of its path.
    pub fn part(&self) -> &'static str {
        self.place().0
    }

    /// Its part of the settings and its name there.
    fn place(&self) -> (&'static str, &'static str) {
        self.path.split_once('.').expect("a part and a name")
    }

    /// `x` if it is within the range.
    fn check(&self, x: f64) -> Result<f64, String> {
        let (min, max, unit) = (self.min, self.max, self.unit);
        if (min..=max).contains(&x) {
            Ok(x)
        } else {
            Err(format!("should be {min} to {max} {unit}, is {x}"))
        }
    }

    /// Whether it is a speed: km/h in the file and on the screen, m/s in the settings.
    fn is_speed(&self) -> bool {
        self.unit == "km/h"
    }
}

impl<S> Figure<S> {
    /// What it is set to, in its unit, without the noise of the conversion. (A speed to five
    /// digits: the settings hold six, and five are the most that come back as they were given.)
    fn value(&self, s: &S) -> f64 {
        let x = (self.get)(s);
        if self.row.is_speed() {
            digits(x * 3.6, 5)
        } else {
            sig(x)
        }
    }

    /// Sets it to `x`, in its unit; from a file, the drawer or the control channel alike.
    ///
    /// A speed is rounded to six digits as the game writes its figures: 47 m/s is 169.2 km/h, and
    /// no double near 169.2 divided by 3.6 is exactly 47; rounded, it is. Every other figure is
    /// kept as given.
    fn put(&self, s: &mut S, x: f64) {
        let x = if self.row.is_speed() { sig(x / 3.6) } else { x };
        (self.set)(s, x);
    }
}

/// A file's JSON as it is written.
fn written(v: &Value) -> String {
    format!("{v:#}\n")
}

impl<S: Copy + Default + PartialEq + 'static> Kind<S> {
    /// The settings of a file of this kind, `file` its name for the errors. The file is whole: a
    /// figure missing, out of range or out of order refuses it. Fields the table does not know
    /// are let through.
    pub fn from_text(&self, file: &str, text: &str) -> Result<S, FileError> {
        let file = DeviceFile::open(file, text, self.word)?;
        let mut s = S::default();
        for f in self.table {
            let path = f.row.path;
            let x = f.row.check(file.number(path)?);
            f.put(&mut s, x.map_err(|e| file.refused(path, e))?);
        }
        if let Some((low, high)) = self.disorder(&s) {
            let (from, start) = (low.row.place().1, low.value(&s));
            let e = format!("should be above \"{from}\", {start}, is {}", high.value(&s));
            return Err(file.refused(high.row.path, e));
        }
        Ok(s)
    }

    /// The settings of the game's own file, which is whole.
    pub fn read_game(&self) -> S {
        self.from_text(self.game_file, self.text)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// The game's own settings.
    pub(super) fn game(&self) -> &'static S {
        (self.game)()
    }

    /// The first pair of figures that is not in order in `s`: the lower and the higher one.
    fn disorder(&self, s: &S) -> Option<(&'static Figure<S>, &'static Figure<S>)> {
        let table = self.table;
        let at = |path: &str| table.iter().find(|f| f.row.path == path);
        self.order
            .iter()
            .map(|&(low, high)| {
                let (low, high) = (at(low), at(high));
                (low.expect("a figure's path"), high.expect("a figure's path"))
            })
            .find(|(low, high)| low.value(s) >= high.value(s))
    }

    /// Whether `s` has its figures in order; if not, which two are not, in a sentence.
    fn allowed(&self, s: &S) -> Result<(), String> {
        let Some((low, high)) = self.disorder(s) else {
            return Ok(());
        };
        let name = |r: &Row| format!("{} ({}.{})", r.label, self.word, r.path);
        Err(format!(
            "{} should be above {}, {} {}, is {}",
            name(&high.row),
            name(&low.row),
            low.value(s),
            low.row.unit,
            high.value(s)
        ))
    }

    /// A player's `text` with the figures it lacks (an older game wrote it) taken from the
    /// game's file; and which those are. None with nothing to add.
    pub(super) fn completed(&self, text: &str) -> Option<(String, Vec<&'static str>)> {
        let game: Value = serde_json::from_str(self.text).ok()?;
        let mut mine: Value = serde_json::from_str(text).ok()?;
        let settings = mine.get_mut("settings")?.as_object_mut()?;
        let mut added = Vec::new();
        for f in self.table {
            let (part, name) = f.row.place();
            let part_of = settings.entry(part).or_insert_with(|| json!({}));
            let part_of = part_of.as_object_mut()?;
            if !part_of.contains_key(name) {
                part_of.insert(name.to_string(), game["settings"][part][name].clone());
                added.push(f.row.path);
            }
        }
        (!added.is_empty()).then(|| (written(&mine), added))
    }

    /// `s` as a player's whole file: over `own`, the text of the one they have (else the
    /// game's), with every figure as in `s` and the name and revision of the game's file it was
    /// made from.
    pub fn to_text(&self, own: Option<&str>, s: &S) -> String {
        let read = |text| serde_json::from_str::<Value>(text).expect("a file read before");
        let (game, mut v) = (read(self.text), read(own.unwrap_or(self.text)));
        for f in self.table {
            let (part, name) = f.row.place();
            v["settings"][part][name] = json!(f.value(s));
        }
        v["made_from"] = json!({ "file": game["kind"], "revision": game["revision"] });
        written(&v)
    }
}

/// A kind without the type of its settings, for whoever walks them all (`GROUPS`): its figures
/// go by their place in `rows`, its settings are its part of the whole `Settings`.
pub trait FigureGroup: Sync {
    fn word(&self) -> &'static str;
    fn key(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn shown(&self) -> Shown;
    fn parts(&self) -> &'static [(&'static str, &'static str)];
    /// Its figures, those of a part together.
    fn rows(&self) -> Vec<&'static Row>;
    /// What figure `i` is set to, in its unit.
    fn value(&self, s: &Settings, i: usize) -> f64;
    /// The game's own of figure `i`.
    fn game_value(&self, i: usize) -> f64;
    /// Sets figures, each to a value in its unit: all of them, or none and why, when one is out
    /// of its range or they leave two out of order.
    fn set(&self, s: &mut Settings, to: &[(usize, f64)]) -> Result<(), String>;
    /// Whether the two have other figures of this kind.
    fn differs(&self, a: &Settings, b: &Settings) -> bool;
    /// Its figures back to the game's.
    fn reset(&self, s: &mut Settings);
    /// The player's own file under `config`.
    fn file(&self, config: &Path) -> PathBuf;
    /// Its figures from the player's file under `config`, if there is one; and what there is to
    /// say of that (`settings.rs`, as the next two).
    fn load(&self, config: &Path, s: &mut Settings) -> Option<String>;
    /// Its figures saved as the player's file.
    fn save(&self, config: &Path, s: &Settings) -> Result<(), String>;
    /// The player's file moved aside, and where it is now.
    fn move_aside(&self, config: &Path) -> Result<Option<PathBuf>, String>;

    /// Figure `i` as the control channel calls it.
    fn name(&self, i: usize) -> String {
        format!("{}.{}", self.word(), self.rows()[i].path)
    }
}

/// The figure the control channel calls `name`: its kind, and its place there.
pub fn find(name: &str) -> Option<(&'static dyn FigureGroup, usize)> {
    GROUPS.iter().find_map(|&g| {
        let path = name.strip_prefix(g.word())?.strip_prefix('.')?;
        let i = g.rows().iter().position(|r| r.path == path)?;
        Some((g, i))
    })
}

impl<S: Copy + Default + PartialEq + 'static> FigureGroup for Kind<S> {
    fn word(&self) -> &'static str {
        self.word
    }

    fn key(&self) -> &'static str {
        self.key
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn shown(&self) -> Shown {
        self.shown
    }

    fn parts(&self) -> &'static [(&'static str, &'static str)] {
        self.parts
    }

    fn rows(&self) -> Vec<&'static Row> {
        let table = self.table;
        table.iter().map(|f| &f.row).collect()
    }

    fn value(&self, s: &Settings, i: usize) -> f64 {
        self.table[i].value((self.of)(s))
    }

    fn game_value(&self, i: usize) -> f64 {
        self.table[i].value(self.game())
    }

    fn set(&self, s: &mut Settings, to: &[(usize, f64)]) -> Result<(), String> {
        let mut mine = *(self.of)(s);
        for &(i, x) in to {
            let f = &self.table[i];
            let x = f.row.check(x);
            f.put(&mut mine, x.map_err(|e| format!("{}: {e}", self.name(i)))?);
        }
        self.allowed(&mine)?;
        *(self.of_mut)(s) = mine;
        Ok(())
    }

    fn differs(&self, a: &Settings, b: &Settings) -> bool {
        (self.of)(a) != (self.of)(b)
    }

    fn reset(&self, s: &mut Settings) {
        *(self.of_mut)(s) = *self.game();
    }

    fn file(&self, config: &Path) -> PathBuf {
        (self.file)(config)
    }

    fn load(&self, config: &Path, s: &mut Settings) -> Option<String> {
        let (read, said) = self.read_player(config);
        if let Some(read) = read {
            *(self.of_mut)(s) = read;
        }
        said
    }

    fn save(&self, config: &Path, s: &Settings) -> Result<(), String> {
        self.save_player(config, (self.of)(s))
    }

    fn move_aside(&self, config: &Path) -> Result<Option<PathBuf>, String> {
        self.move_player_aside(config)
    }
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
