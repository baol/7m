//! Which figures this run drives on: for each kind of device and for the aids the player's own
//! file, if a normal run found one at its start, else the game's.

use super::shaping::traction::AidSettings;
use super::shaping::wheel::WheelFeel;
use super::shaping::{ControllerSettings, KeySettings};
use crate::data_file::FileError;
use crate::paths;
use std::path::Path;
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

/// The settings with the player's own files, put here once by `load_player`.
static PLAYER: OnceLock<Settings> = OnceLock::new();

/// The settings in use.
pub fn settings() -> Settings {
    PLAYER.get().copied().unwrap_or_else(Settings::built_in)
}

/// Reads the player's own files (`paths::keyboard_file` and the ones after it). For the start
/// of a normal run alone, before a car is built (a car keeps the settings it was built with):
/// the self-test, the tests and the tool runs never call it, so they drive on the game's
/// settings. A refused file is reported and the game's stay in use in its place.
pub fn load_player() {
    let (settings, refused) = Settings::with_player(&paths::dirs().config);
    for e in refused {
        eprintln!("7m: {e} (the game's own figures are used in its place)");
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

    /// The game's, with each of the player's files under `config` that is there in place of
    /// the game's of its kind; and what is wrong with the ones that are refused.
    fn with_player(config: &Path) -> (Settings, Vec<String>) {
        let mut s = Settings::built_in();
        let results = [
            put(
                &mut s.keys,
                &paths::keyboard_file(config),
                KeySettings::from_text,
            ),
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
        let refused = results.into_iter().filter_map(Result::err).collect();
        (s, refused)
    }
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
    use serde_json::json;

    #[test]
    fn the_tests_use_the_games_settings() {
        assert_eq!(settings(), Settings::built_in());
    }

    /// The player's files: none, one, all four, and one refused with its name while the others
    /// are read. (`with_player` alone: nothing is put in use here.)
    #[test]
    fn a_players_files() {
        const KEYS: &str = include_str!("../../../../assets/controls/keyboard.json");
        const CONTROLLER: &str = include_str!("../../../../assets/controls/controller.json");
        const WHEEL: &str = include_str!("../../../../assets/wheels/wheel.json");
        const AIDS: &str = include_str!("../../../../assets/controls/aids.json");
        let dir = std::env::temp_dir().join(format!("m7-device-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        std::fs::create_dir_all(dir.join("wheels")).unwrap();
        let game = Settings::built_in();
        assert_eq!(Settings::with_player(&dir), (game, Vec::new()));

        let write = |file: &str, text: String| std::fs::write(dir.join(file), text).unwrap();
        let keys = |limit: f64| edited(KEYS, |v| v["settings"]["brake"]["limit"] = json!(limit));
        write("controls/keyboard.json", keys(0.5));
        let mut mine = game;
        mine.keys.brake.limit = 0.5;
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
            refused[0].contains("keyboard.json:") && refused[0].contains("settings.brake.limit"),
            "the file, line and field: {}",
            refused[0]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
