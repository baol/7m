//! The sets of figures there are to drive on, and who drives on which:
//!
//! - a normal run on `settings()`: for each kind of device and for the aids the player's own
//!   file, if it found one at its start, else the game's;
//! - `--replay` and the runs that take pictures or measure on the game's (`built_in`);
//! - the self-test and every test's scripted driver on a frozen copy (`fixture`), so what they
//!   print and assert stays the same when the game's figures are tuned; `--where` and the
//!   model exports, which build a car and drive nothing, take it too.
//!
//! Whoever builds a car says which (`Sim::with_settings`, `SimCar::new`), and the car's
//! controller keeps it until it is given another (`Sim::set_settings`: a figure tuned while
//! driving). A normal run saves the keyboard's figures when they change (`save_keys`).

use super::shaping::traction::AidSettings;
use super::shaping::wheel::WheelFeel;
use super::shaping::{ControllerSettings, KeySettings};
use crate::data_file::FileError;
use crate::paths;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Every figure of the shaping: each kind of device's and the aids'. (The touch layer has none
/// of its own: its steering and pedals drive on the controller's; its handbrake pressed with
/// no pedal held follows the keyboard's rates, as any handbrake with no analogue pedals.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub keys: KeySettings,
    pub controller: ControllerSettings,
    pub wheel: WheelFeel,
    pub aids: AidSettings,
}

/// The frozen files, one of each kind: the game's as they were on 23 December 2026, on which
/// the scripted drivers' results were recorded. They are never edited: a figure is tuned in
/// the game's file. (A field new in the game's file is added here too, with the value that changes
/// nothing.)
pub(super) const KEYBOARD_FIXTURE: &str =
    include_str!("../../../../assets/controls/fixtures/keyboard.json");
pub(super) const CONTROLLER_FIXTURE: &str =
    include_str!("../../../../assets/controls/fixtures/controller.json");
pub(super) const WHEEL_FIXTURE: &str =
    include_str!("../../../../assets/controls/fixtures/wheel.json");
pub(super) const AIDS_FIXTURE: &str =
    include_str!("../../../../assets/controls/fixtures/aids.json");

/// The settings with the player's own files, put here once by `load_player`.
static PLAYER: OnceLock<Settings> = OnceLock::new();

/// A normal run's settings (without `load_player`: the game's).
pub fn settings() -> Settings {
    PLAYER.get().copied().unwrap_or_else(Settings::built_in)
}

/// The game's keyboard figures, for the drawer and the control channel to show and go back to.
pub fn game_keys() -> &'static KeySettings {
    KeySettings::built_in()
}

/// Reads the player's own files (`paths::keyboard_file` and the ones after it). For the start
/// of a normal run alone, before a car is built (a car starts on the settings it is built with):
/// the self-test, the tests and the tool runs never call it. A refused file is reported and
/// the game's stay in use in its place; a keyboard's that lacks a figure is completed.
pub fn load_player() {
    let (settings, said) = Settings::with_player(&paths::dirs().config);
    for line in said {
        eprintln!("7m: {line}");
    }
    let _ = PLAYER.set(settings);
}

impl Settings {
    /// The game's own.
    pub fn built_in() -> Settings {
        Settings {
            keys: *KeySettings::built_in(),
            controller: *ControllerSettings::built_in(),
            wheel: *WheelFeel::built_in(),
            aids: *AidSettings::built_in(),
        }
    }

    /// The frozen ones, which the self-test and the tests' scripted drivers drive on.
    pub fn fixture() -> Settings {
        static FIXTURE: OnceLock<Settings> = OnceLock::new();
        let read = || Settings::read_fixture().unwrap_or_else(|e| panic!("{e}"));
        *FIXTURE.get_or_init(read)
    }

    fn read_fixture() -> Result<Settings, FileError> {
        const DIR: &str = "assets/controls/fixtures";
        Ok(Settings {
            keys: KeySettings::from_text(&format!("{DIR}/keyboard.json"), KEYBOARD_FIXTURE)?,
            controller: ControllerSettings::from_text(
                &format!("{DIR}/controller.json"),
                CONTROLLER_FIXTURE,
            )?,
            wheel: WheelFeel::from_text(&format!("{DIR}/wheel.json"), WHEEL_FIXTURE)?,
            aids: AidSettings::from_text(&format!("{DIR}/aids.json"), AIDS_FIXTURE)?,
        })
    }

    /// The game's, with each of the player's files under `config` that is there in place of
    /// the game's of its kind; and a line for each that is refused or completed.
    fn with_player(config: &Path) -> (Settings, Vec<String>) {
        let mut s = Settings::built_in();
        let file = paths::keyboard_file(config);
        let completed = complete_keys(&file);
        let results = [
            match &completed {
                Some((keys, _)) => {
                    s.keys = *keys;
                    Ok(())
                }
                None => put(&mut s.keys, &file, KeySettings::from_text),
            },
            put(
                &mut s.controller,
                &paths::controller_file(config),
                ControllerSettings::from_text,
            ),
            put(
                &mut s.wheel,
                &paths::wheel_file(config),
                WheelFeel::from_text,
            ),
            put(
                &mut s.aids,
                &paths::aids_file(config),
                AidSettings::from_text,
            ),
        ];
        let refused = results
            .into_iter()
            .filter_map(Result::err)
            .map(|e| format!("{e} (the game's own figures are used in its place)"));
        (s, completed.map(|c| c.1).into_iter().chain(refused).collect())
    }
}

/// The player's keyboard `file` completed and written back, if all it lacks is figures newer
/// than it: its settings, which hold even where it cannot be written, and what was done.
fn complete_keys(file: &Path) -> Option<(KeySettings, String)> {
    let name = file.display().to_string();
    let text = crate::store::read_to_string(file).ok()?;
    if KeySettings::from_text(&name, &text).is_ok() {
        return None;
    }
    let (whole, added) = KeySettings::completed(&text)?;
    let keys = KeySettings::from_text(&name, &whole).ok()?;
    let mut said = format!("{name}: added from the game's file: {}", added.join(", "));
    if let Err(e) = crate::store::write(file, &whole) {
        said = format!("{said} (for this run: the file cannot be written: {e})");
    }
    Some((keys, said))
}

/// Saves `keys` as the player's keyboard file under `config`, whole. A file that is refused is
/// copied aside first; the game's own figures are not written where there is no file.
pub fn save_keys(config: &Path, keys: &KeySettings) -> Result<(), String> {
    let file = paths::keyboard_file(config);
    let name = file.display().to_string();
    let mut own = None;
    if crate::store::exists(&file) {
        let text =
            crate::store::read_to_string(&file).map_err(|e| format!("cannot read {name}: {e}"))?;
        if KeySettings::from_text(&name, &text).is_ok() {
            own = Some(text);
        } else {
            copy_aside(&file, &text)?;
        }
    } else if keys == KeySettings::built_in() {
        return Ok(());
    }
    let dir = file.parent().unwrap_or(config);
    crate::store::create_dir_all(dir)
        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    crate::store::write(&file, &keys.to_text(own.as_deref()))
        .map_err(|e| format!("cannot write {name}: {e}"))
}

/// The player's keyboard file under `config` moved aside, so the next run is on the game's
/// figures: copied, then taken away. Where it is now; None without one.
pub fn move_keys_aside(config: &Path) -> Result<Option<PathBuf>, String> {
    let file = paths::keyboard_file(config);
    if !crate::store::exists(&file) {
        return Ok(None);
    }
    let name = file.display();
    let text =
        crate::store::read_to_string(&file).map_err(|e| format!("cannot read {name}: {e}"))?;
    let to = copy_aside(&file, &text)?;
    crate::store::remove(&file).map_err(|e| format!("cannot take {name} away: {e}"))?;
    Ok(Some(to))
}

/// A copy of the player's `file`, which holds `text`, beside it under a name that is free:
/// `keyboard.json.before-reset-DATE`. Where it is.
fn copy_aside(file: &Path, text: &str) -> Result<PathBuf, String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let name = format!("{name}.before-reset-{}", crate::snapshot::now_stamp().0);
    let mut to = file.with_file_name(&name);
    let mut n = 1;
    while crate::store::exists(&to) {
        n += 1;
        to = file.with_file_name(format!("{name}-{n}"));
    }
    crate::store::write(&to, text).map_err(|e| format!("cannot write {}: {e}", to.display()))?;
    Ok(to)
}

/// `to` replaced by what the player's `file` holds, read by `from_text`; left as it is without
/// one, or when it is refused.
fn put<T>(
    to: &mut T,
    file: &Path,
    from_text: fn(&str, &str) -> Result<T, FileError>,
) -> Result<(), String> {
    if !crate::store::exists(file) {
        return Ok(());
    }
    let name = file.display().to_string();
    let text =
        crate::store::read_to_string(file).map_err(|e| format!("cannot read {name}: {e}"))?;
    *to = from_text(&name, &text).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file::edited;
    use serde_json::{json, Value};
    use std::collections::BTreeSet;

    const KEYS: &str = include_str!("../../../../assets/controls/keyboard.json");
    const CONTROLLER: &str = include_str!("../../../../assets/controls/controller.json");
    const WHEEL: &str = include_str!("../../../../assets/wheels/wheel.json");
    const AIDS: &str = include_str!("../../../../assets/controls/aids.json");

    /// The game's files are whole and in range (their figures are free to change), and are
    /// what a run without the player's files drives on.
    #[test]
    fn the_games_files_are_read() {
        assert_eq!(settings(), Settings::built_in());
    }

    /// The path of every value in `v` (`settings.brake.rise`), to `out`.
    fn fields(v: &Value, at: &str, out: &mut BTreeSet<String>) {
        match v.as_object() {
            Some(o) => {
                for (k, v) in o {
                    fields(v, &format!("{at}.{k}"), out);
                }
            }
            None => {
                out.insert(at.to_string());
            }
        }
    }

    /// A figure added to one of the game's files is added to the frozen one, and the other way
    /// round: the same fields in both, whatever their values.
    #[test]
    fn a_fixture_has_its_games_fields() {
        for (name, game, frozen) in [
            ("keyboard.json", KEYS, KEYBOARD_FIXTURE),
            ("controller.json", CONTROLLER, CONTROLLER_FIXTURE),
            ("wheel.json", WHEEL, WHEEL_FIXTURE),
            ("aids.json", AIDS, AIDS_FIXTURE),
        ] {
            let [game, frozen] = [game, frozen].map(|text| {
                let v: Value = serde_json::from_str(text).unwrap();
                let mut out = BTreeSet::new();
                fields(&v, "", &mut out);
                out
            });
            assert!(game.len() > 4, "{name}: more than its header: {game:?}");
            let apart: Vec<_> = game.symmetric_difference(&frozen).collect();
            assert!(apart.is_empty(), "{name}: in one file only: {apart:?}");
        }
    }

    /// A keyboard's file from before a figure: it takes that one from the game's, keeps the
    /// rest, is written back whole and said once. Refused for another reason, it is left alone.
    #[test]
    fn a_players_file_missing_a_figure_is_completed() {
        let dir = std::env::temp_dir().join(format!("m7-key-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        let file = paths::keyboard_file(&dir);
        let old = edited(KEYS, |v| {
            v["settings"]["steer"]["return_speed"] = json!(2);
            let throttle = v["settings"]["throttle"].as_object_mut().unwrap();
            throttle.remove("full_press").unwrap();
        });
        std::fs::write(&file, &old).unwrap();
        let mut mine = Settings::built_in();
        mine.keys.steer.return_speed = 2.0;
        // Where it cannot be written, the run has the figures all the same.
        let free = std::fs::metadata(&file).unwrap().permissions();
        let mut locked = free.clone();
        locked.set_readonly(true);
        std::fs::set_permissions(&file, locked).unwrap();
        let (read, said) = Settings::with_player(&dir);
        assert_eq!((read, said.len()), (mine, 1), "{said:?}");
        std::fs::set_permissions(&file, free).unwrap();
        std::fs::write(&file, &old).unwrap();
        let (_, said) = Settings::with_player(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(": throttle.full_press"), "{said:?}");
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        let older = edited(&old, |v| v["format"] = json!(1));
        std::fs::write(&file, &older).unwrap();
        let (read, said) = Settings::with_player(&dir);
        assert_eq!((read, said.len()), (Settings::built_in(), 1));
        assert!(said[0].contains("format: ") && said[0].contains("older"), "{said:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), older);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Figures saved are the next run's. The game's own make no file, and a refused file is
    /// kept beside the new one.
    #[test]
    fn keys_are_saved_whole() {
        let dir = std::env::temp_dir().join(format!("m7-key-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut mine = Settings::built_in();
        save_keys(&dir, &mine.keys).unwrap();
        assert!(!dir.exists(), "the game's figures: nothing to save");
        mine.keys.steer.reach_halves_at = 61.5 / 3.6;
        save_keys(&dir, &mine.keys).unwrap();
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        let file = paths::keyboard_file(&dir);
        std::fs::write(&file, "broken").unwrap();
        save_keys(&dir, &mine.keys).unwrap();
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));
        let beside = crate::store::list(file.parent().unwrap());
        let aside: Vec<_> = beside.iter().filter(|p| **p != file).collect();
        assert_eq!(aside.len(), 1, "{beside:?}");
        let name = aside[0].file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("keyboard.json.before-reset-"), "{name}");
        assert_eq!(std::fs::read_to_string(aside[0]).unwrap(), "broken");

        // Moved aside: the file as it was under another name, and none in use.
        let text = std::fs::read_to_string(&file).unwrap();
        let to = move_keys_aside(&dir).unwrap().expect("there was one");
        assert_eq!(std::fs::read_to_string(to).unwrap(), text);
        let game = Settings::built_in();
        assert_eq!(Settings::with_player(&dir), (game, Vec::new()));
        assert_eq!(move_keys_aside(&dir), Ok(None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The player's files: none, one, all four, and one refused with its name while the others
    /// are read. (`with_player` alone: nothing is put in use here.)
    #[test]
    fn a_players_files() {
        let dir = std::env::temp_dir().join(format!("m7-device-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        std::fs::create_dir_all(dir.join("wheels")).unwrap();
        let game = Settings::built_in();
        assert_eq!(Settings::with_player(&dir), (game, Vec::new()));

        let write = |file: &str, text: String| std::fs::write(dir.join(file), text).unwrap();
        let keys = |press: f64| {
            edited(KEYS, |v| v["settings"]["brake"]["full_press"] = json!(press))
        };
        write("controls/keyboard.json", keys(0.5));
        let mut mine = game;
        mine.keys.brake.full_press = 0.5;
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        write(
            "controls/controller.json",
            edited(CONTROLLER, |v| v["settings"]["flick"]["edge"] = json!(0.7)),
        );
        write(
            "wheels/wheel.json",
            edited(WHEEL, |v| v["settings"]["handbrake"]["rise"] = json!(5)),
        );
        write(
            "controls/aids.json",
            edited(AIDS, |v| v["settings"]["traction"]["slip"] = json!(0.2)),
        );
        mine.controller.flick.edge = 0.7;
        mine.wheel.handbrake.rise = 5.0;
        mine.aids.traction.slip = 0.2;
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        write("controls/keyboard.json", keys(2.0));
        mine.keys = game.keys;
        let (read, refused) = Settings::with_player(&dir);
        assert_eq!(read, mine, "the others are read");
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].contains("keyboard.json:")
                && refused[0].contains("settings.brake.full_press"),
            "the file, line and field: {}",
            refused[0]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
