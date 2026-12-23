//! Which settings of a device this run uses: the player's own file, if a normal run found one
//! at its start, else the game's. (The keyboard's now; the other kinds' follow.)

use super::shaping::KeySettings;
use std::path::Path;
use std::sync::OnceLock;

/// The player's keyboard settings, put here once by `load_player`.
static PLAYER_KEYS: OnceLock<KeySettings> = OnceLock::new();

/// The keyboard's settings in use.
pub fn keys() -> KeySettings {
    *PLAYER_KEYS.get().unwrap_or_else(KeySettings::built_in)
}

/// Reads the player's own file (`paths::keyboard_file`). For the start of a normal run alone,
/// before a car is built (a car keeps the settings it was built with): the self-test, the
/// tests and the tool runs never call it, so they drive on the game's settings. A refused
/// file is reported and the game's stay in use.
pub fn load_player() {
    match read(&crate::paths::keyboard_file()) {
        Ok(Some(keys)) => {
            let _ = PLAYER_KEYS.set(keys);
        }
        Ok(None) => {}
        Err(e) => eprintln!("7m: {e} (the game's own keyboard settings are used)"),
    }
}

/// The settings in the player's `file`; `None` without one.
fn read(file: &Path) -> Result<Option<KeySettings>, String> {
    if !crate::store::exists(file) {
        return Ok(None);
    }
    let name = file.display().to_string();
    let text =
        crate::store::read_to_string(file).map_err(|e| format!("cannot read {name}: {e}"))?;
    KeySettings::from_text(&name, &text)
        .map(Some)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tests_use_the_games_settings() {
        assert_eq!(keys(), *KeySettings::built_in());
    }

    /// A player's file read, refused with its name, and absent. (`read` alone: nothing is put
    /// in use here.)
    #[test]
    fn a_players_file() {
        let dir = std::env::temp_dir().join(format!("m7-keyboard-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("keyboard.json");
        assert_eq!(read(&file), Ok(None));
        let part = |limit: f64| {
            serde_json::json!({
                "format": 1, "revision": 1, "kind": "keyboard", "name": "Mine",
                "settings": {
                    "steer": {
                        "turn": 1, "turn_half_speed": 1, "centre": 1, "centre_half_speed": 1,
                        "limit_half_speed": 1, "limit_floor": 1, "extra_lock_speed": 1
                    },
                    "throttle": { "rise": 1, "fall": 1 },
                    "brake": { "limit": limit, "rise": 3, "fall": 1 }
                }
            })
            .to_string()
        };
        std::fs::write(&file, part(0.5)).unwrap();
        let mine = read(&file).unwrap().expect("the file is there");
        assert_eq!((mine.brake.limit, mine.brake.rise), (0.5, 3.0));
        std::fs::write(&file, part(2.0)).unwrap();
        let e = read(&file).unwrap_err();
        assert!(
            e.contains("keyboard.json:1: settings.brake.limit"),
            "the file, line and field: {e}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
