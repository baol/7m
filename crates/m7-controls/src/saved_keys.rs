//! The keys saved in `controls.json`, under `"keyboard"`: where the Keyboard tab kept them before
//! a player's keyboard file had them. They are read once (`move_over`): `controls.json` as it is
//! is copied to `controls-v1.json` (`-v1-2`, ... where that one has another text), the keys go
//! into `controls/keyboard.json` and the section is taken out. A keyboard file that has the
//! player's own keys already goes before them; one that
//! is refused is left for the player to mend, and until then the keys stay where they are and
//! are played from there (`waiting`).

use super::bindings;
use super::figures::KEYBOARD;
use super::moved_keys;
use super::own_keys::{self, keys_of, GameFile, News, Taken};
use super::settings;
use super::Function;
use crate::keymap::{bind_name, bind_text, Bind, KeyMap, OFFERED, SLOTS};
use m7_files::paths;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// The name of the section.
const SECTION: &str = "keyboard";

/// `controls.json` under `config` with the section in it: the text and what it says.
fn with_section(config: &Path) -> Option<(String, Map<String, Value>)> {
    let text = m7_files::store::read_to_string(&paths::controls_file_in(config)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let root = v.as_object().filter(|r| r.contains_key(SECTION))?.clone();
    Some((text, root))
}

/// The keys of `section`, read as the game that saved them would have (`KeyMap::from_json`) and
/// brought to this game's day as those of a keyboard file are (`GameFile::bring_up`); a line for
/// each that cannot be played any more, and what the player is told.
fn read(section: &Value) -> (KeyMap, Vec<String>, News) {
    let game = KEYBOARD.keys_file().expect("the keyboard has keys");
    let mut v = as_a_file(section, &game);
    let news = game.bring_up(&mut v).news;
    let keys = KEYBOARD.read_whole("controls.json", &v.to_string());
    let keys = keys.ok().and_then(|(_, keys)| keys);
    let refused = keys.is_none();
    let keys = keys.unwrap_or_default();
    let mut said = Vec::new();
    for &Taken { key: k, from: f } in &news.taken {
        said.push(format!(
            "controls.json: {} is another of the game's own keys and is left out for \"{}\", \
             which has: {}",
            bind_text(k),
            f.def().title,
            keys.label(f)
        ));
    }
    if refused {
        said.push(
            "controls.json: its keys leave a driving control without one: the game's are used"
                .into(),
        );
    }
    (keys, said, news)
}

/// The keys of `section` as a keyboard file of the first revision with a player's own, before its
/// keys are brought to this game's day. A function the section has no keys for that can be read had
/// the game's of its day, those that the player does not have on something else. With none of them
/// free the file does not name it: it is one the file is older than.
fn as_a_file(section: &Value, game: &GameFile) -> Value {
    // (A section that is a list or a number has no keys in it.)
    let mut section = section.as_object().cloned().unwrap_or_default();
    let can_be_read = |keys: &Value| {
        let all = keys.as_array().map(Vec::len);
        all.is_some_and(|n| n <= SLOTS && keys_of(keys).len() == n)
    };
    let missing = |f: &Function| match section.get(f.def().key) {
        Some(keys) => !can_be_read(keys),
        None => !f.old_keys().iter().any(|k| section.contains_key(*k)),
    };
    let missing: Vec<Function> = OFFERED.into_iter().filter(missing).collect();
    let mut all: Vec<Bind> = section.values().flat_map(keys_of).collect();
    let since = moved_keys::since(own_keys::OWN_SINCE);
    let mut unnamed = Vec::new();
    for f in missing {
        let had = bindings::LAYOUTS.into_iter().zip(f.defaults());
        let had = had.filter_map(|(l, now)| {
            let mut moved = since.iter().filter(|m| m.variant.is_none());
            let moved = moved.find(|m| m.function == f && m.layout == l);
            moved.map_or(now, |m| m.was)
        });
        let had: Vec<Bind> = had.filter(|k| !all.contains(k)).collect();
        if had.is_empty() {
            unnamed.push(f);
        }
        let list = had.iter().filter_map(|k| bind_name(*k)).collect();
        section.insert(f.def().key.into(), list);
        all.extend(had);
    }
    let keys = KeyMap::from_json(&Value::Object(section));
    unnamed.retain(|f| keys.count(*f) == 0);
    let mut v = game.file.clone();
    v["revision"] = json!(own_keys::OWN_SINCE);
    // (None: the game's are no player's, and would stand in place of the keys saved.)
    v["variants"] = json!({});
    for layout in keys.layouts() {
        let entry =
            |f: Function| Some((f.def().key.to_string(), json!([bind_name(layout.key(f)?)?])));
        v["layouts"][&layout.name] = Value::Object(OFFERED.into_iter().filter_map(entry).collect());
    }
    // (One the player left without a key is named, or it would be taken for a new one.)
    let none = |f: &Function| keys.count(*f) == 0 && !unnamed.contains(f);
    for f in OFFERED.into_iter().filter(none) {
        v["layouts"][bindings::LAYOUTS[0]][f.def().key] = json!([]);
    }
    v
}

/// What the player is told of the keys saved in `controls.json` under `config`.
pub(super) fn news(config: &Path) -> News {
    with_section(config).map_or(News::default(), |(_, root)| read(&root[SECTION]).2)
}

/// The keys still saved in `controls.json` under `config`, if there are any.
pub(super) fn waiting(config: &Path) -> Option<KeyMap> {
    let (_, root) = with_section(config)?;
    Some(read(&root[SECTION]).0)
}

/// A copy of `controls.json` as it is, `text`, that has been read back the same: the one there
/// is already, else a new one under a name that is free. Where it is.
fn copy_kept(config: &Path, text: &str) -> Result<PathBuf, String> {
    m7_files::store::keep_copy(&paths::controls_before_file(config), text)
}

/// Moves the keys saved in `controls.json` under `config` to the player's keyboard file, once;
/// what there is to say of it.
pub fn move_over(config: &Path) -> Vec<String> {
    let Some((text, mut root)) = with_section(config) else {
        return Vec::new();
    };
    let file = paths::keyboard_file(config);
    let own = KEYBOARD.read_own(config);
    // (Refused: `Kind::read_player` has said so, and that these keys are the ones played.)
    if matches!(own, Some(Err(_))) {
        return Vec::new();
    }
    let has_keys = own
        .and_then(Result::ok)
        .is_some_and(|own| own.keys.is_some());
    let kept = |e: String| format!("the keys stay in controls.json for now: {e}");
    let before = match copy_kept(config, &text) {
        Ok(copy) => copy,
        Err(e) => return vec![kept(e)],
    };
    let (keys, mut said, _) = read(&root[SECTION]);
    let done = if has_keys {
        said.clear();
        format!(
            "the keys in {} are the ones played; those in controls.json are taken out",
            file.display()
        )
    } else if keys.is_default() {
        "controls.json: the keys in it are the game's and are taken out".to_string()
    } else {
        if let Err(e) = settings::save_keys(config, &keys) {
            said.push(kept(e));
            return said;
        }
        format!(
            "the keys saved in controls.json are in {} now",
            file.display()
        )
    };
    said.push(format!("{done} (as it was: {})", before.display()));
    root.remove(SECTION);
    let controls = paths::controls_file_in(config);
    let text = format!("{:#}\n", Value::Object(root));
    if let Err(e) = m7_files::store::write_whole(&controls, &text) {
        said.push(format!("cannot write {}: {e}", controls.display()));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_file::edited;
    use crate::settings::player_keys;
    use crate::Function;
    use bevy_input::keyboard::KeyCode as K;

    /// A folder of its own for the test `name`, with `keys` saved in its `controls.json`.
    fn folder(name: &str, keys: Value) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("m7-saved-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        let v = json!({ "version": 1, "other_tool": [1, 2], "keyboard": keys });
        std::fs::write(paths::controls_file_in(&dir), v.to_string()).unwrap();
        dir
    }

    fn text(file: &Path) -> String {
        std::fs::read_to_string(file).unwrap()
    }

    /// The camera on Z beside C, saved as the Keyboard tab did.
    fn camera_on_z() -> (KeyMap, Value) {
        let mut keys = KeyMap::default();
        keys.take_over(Function::Camera, 1, K::Digit5).unwrap();
        let v = keys.to_json();
        (keys, v)
    }

    /// Without a keyboard file: the keys are in one after the move, `controls.json` has the rest
    /// alone, and its copy is as it was. A second start moves nothing.
    #[test]
    fn saved_keys_are_moved_once() {
        let (keys, v) = camera_on_z();
        let dir = folder("once", v);
        let [controls, before] = [
            paths::controls_file_in(&dir),
            paths::controls_before_file(&dir),
        ];
        let was = text(&controls);
        assert_eq!(player_keys(&dir), keys, "played from there until they move");
        let said = move_over(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("keyboard.json now"), "{said:?}");
        assert!(said[0].contains("controls-v1.json"), "{said:?}");
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&before), was);
        let left: Value = serde_json::from_str(&text(&controls)).unwrap();
        assert_eq!(left, json!({ "version": 1, "other_tool": [1, 2] }));

        let files = [paths::keyboard_file(&dir), controls.clone(), before.clone()];
        let first = files.clone().map(|f| text(&f));
        assert_eq!(move_over(&dir), Vec::<String>::new());
        assert_eq!(files.map(|f| text(&f)), first);

        // Keys saved there again by an older game: the keyboard file's go before them. The
        // first copy stays as it is, and this text has one of its own, which the line names.
        let older = json!({ "version": 1, "keyboard": { "camera": ["KeyJ"] } });
        std::fs::write(&controls, older.to_string()).unwrap();
        let said = move_over(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("controls-v1-2.json"), "{said:?}");
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&before), was);
        let second = dir.join("controls-v1-2.json");
        assert_eq!(text(&second), older.to_string());
        assert!(!text(&controls).contains("keyboard"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A game that ends after the keyboard file is written and before the section is taken out:
    /// the next start has the same keys, takes the section out and makes no second copy. A copy
    /// cut short is no copy: another is made.
    #[test]
    fn a_move_cut_short_is_finished_at_the_next_start() {
        let (keys, v) = camera_on_z();
        let dir = folder("cut", v);
        let controls = paths::controls_file_in(&dir);
        let was = text(&controls);
        std::fs::write(paths::controls_before_file(&dir), &was[..20]).unwrap();
        move_over(&dir);
        let copy = dir.join("controls-v1-2.json");
        assert_eq!(text(&copy), was);
        let file = text(&paths::keyboard_file(&dir));

        std::fs::write(&controls, &was).unwrap();
        assert_eq!(move_over(&dir).len(), 1);
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&paths::keyboard_file(&dir)), file);
        assert!(!text(&controls).contains("keyboard"));
        assert!(!dir.join("controls-v1-3.json").exists());
        assert_eq!(move_over(&dir), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A keyboard file of the first revision has figures of the player's and the game's keys of
    /// its day: the figures stay, the keys are those of `controls.json`.
    #[test]
    fn saved_keys_go_before_the_first_revisions() {
        let (keys, v) = camera_on_z();
        let dir = folder("figures", v);
        let first = edited(KEYBOARD.text, |v| {
            v["revision"] = json!(1);
            v["name"] = json!("Mine");
            v["settings"]["steer"]["return_speed"] = json!(2);
            v["layouts"]["letters"]["camera"] = json!(["Digit1"]);
        });
        let file = paths::keyboard_file(&dir);
        std::fs::write(&file, first).unwrap();
        move_over(&dir);
        let own = KEYBOARD.read_own(&dir).unwrap().unwrap();
        assert_eq!(own.settings.steer.return_speed, 2.0);
        assert_eq!(own.keys, Some(keys));
        let v: Value = serde_json::from_str(&text(&file)).unwrap();
        assert_eq!((&v["name"], &v["revision"]), (&json!("Mine"), &json!(7)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The screenshot saved on a key of the globe's: that key is left out with a line, the game's
    /// stays, and the file written is read again.
    #[test]
    fn a_screenshot_on_the_globes_keys_has_the_games() {
        for (saved, minimap, want) in [
            (json!(["Home"]), json!(["KeyU"]), vec![K::KeyI]),
            (json!(["Digit5", "Home"]), json!(["KeyU"]), vec![K::Digit5]),
            // (The game's I is the minimap's by then: none.)
            (json!(["PageUp"]), json!(["KeyI"]), vec![]),
        ] {
            let mut v = KeyMap::default().to_json();
            v["screenshot"] = saved.clone();
            v["minimap"] = minimap.clone();
            v["camera"] = json!(["Digit1"]);
            let dir = folder("screenshot", v);
            let said = move_over(&dir);
            assert_eq!(said.len(), 2, "{said:?}");
            assert!(said[0].contains("screenshot"), "{said:?}");
            let own = KEYBOARD
                .read_own(&dir)
                .expect("a file")
                .expect("read again");
            let keys = own.keys.expect("the player's");
            let of = |f: Function| keys.keys(f).collect::<Vec<_>>();
            assert_eq!(of(Function::Screenshot), want, "{saved}");
            assert_eq!(json!(format!("{:?}", of(Function::Minimap)[0])), minimap[0]);
            assert_eq!(of(Function::Camera), [K::Digit1]);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Keys saved with the game's of their day are in the game's places now, those of a function the
    /// saving game did not have too.
    #[test]
    fn saved_keys_follow_the_games() {
        let mut v = KeyMap::default().to_json();
        for (f, keys) in [
            ("shift_down", json!(["KeyM", "KeyQ"])),
            ("engine", json!(["KeyL"])),
            ("car_control", json!(["KeyX", "KeyJ"])),
            ("camera", json!(["Digit5"])),
        ] {
            v[f] = keys;
        }
        for newer in ["lights", "globe"] {
            v.as_object_mut().unwrap().remove(newer);
        }
        let dir = folder("moved", v);
        let moved: Vec<&str> = news(&dir).moved.iter().map(|m| m.1).collect();
        assert_eq!(moved, ["globe", "lights", "gear down", "engine"]);
        move_over(&dir);
        let mut want = KeyMap::default();
        want.take_over(Function::Camera, 0, K::Digit5).unwrap();
        assert_eq!(player_keys(&dir), want);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the game had before its revision 7, by function: the arrows' key and the letters'.
    fn old_defaults() -> Vec<(Function, [Option<Bind>; SLOTS])> {
        let since = moved_keys::since(5.0);
        let had = |f: Function| {
            let mut keys = f.defaults();
            for (l, k) in bindings::LAYOUTS.into_iter().zip(&mut keys) {
                let mut moved = since.iter().filter(|m| m.variant.is_none());
                if let Some(m) = moved.find(|m| m.function == f && m.layout == l) {
                    *k = m.was;
                }
            }
            (f, keys)
        };
        OFFERED.into_iter().map(had).collect()
    }

    /// `keys` as a keyboard file of revision 5, read by this game.
    fn from_a_file(keys: &[(Function, [Option<Bind>; SLOTS])]) -> (KeyMap, News) {
        let game = KEYBOARD.keys_file().unwrap();
        let mut v = game.file.clone();
        v["revision"] = json!(5);
        v["variants"]["web"]["layouts"]["arrows"]["globe"] = json!([]);
        for (i, l) in bindings::LAYOUTS.into_iter().enumerate() {
            let list =
                |k: Option<Bind>| json!(k.and_then(bind_name).into_iter().collect::<Vec<_>>());
            let entries = keys.iter().map(|(f, k)| (f.def().key.into(), list(k[i])));
            v["layouts"][l] = Value::Object(entries.collect());
        }
        let news = game.bring_up(&mut v).news;
        let own = KEYBOARD.read_whole("mine.json", &v.to_string());
        let own = own.unwrap_or_else(|e| panic!("{e}\n{keys:?}"));
        (own.1.expect("the player's"), news)
    }

    /// `keys` as an older game saved them in `controls.json`, read by this game.
    fn from_a_section(keys: &[(Function, [Option<Bind>; SLOTS])]) -> (KeyMap, News) {
        let list = |k: &[Option<Bind>]| k.iter().flatten().filter_map(|k| bind_name(*k)).collect();
        let entries = keys.iter().map(|(f, k)| (f.def().key.into(), list(k)));
        let (keys, _, news) = read(&Value::Object(entries.collect()));
        (keys, news)
    }

    /// The car's own control on 2 or 3, which are the game's now, and J, and X on something else: it
    /// keeps J, its last key, and the arrows' gear down the one it had, from either file.
    #[test]
    fn a_key_taken_leaves_a_function_its_other() {
        for taken in [K::Digit2, K::Digit3] {
            let mut old = old_defaults();
            for (f, keys) in &mut old {
                match f {
                    Function::CarControl => *keys = [Some(taken.into()), Some(K::KeyJ.into())],
                    Function::Camera => *keys = [Some(K::KeyX.into()), None],
                    _ => {}
                }
            }
            for (keys, news) in [from_a_file(&old), from_a_section(&old)] {
                let of = |f: Function| keys.keys(f).collect::<Vec<_>>();
                assert_eq!(of(Function::CarControl), [K::KeyJ]);
                assert_eq!(of(Function::ShiftDown), [K::KeyM, K::KeyQ]);
                assert_eq!(of(Function::Camera), [K::KeyX]);
                let (key, from) = (taken.into(), Function::CarControl);
                assert_eq!(news.taken, [Taken { key, from }]);
            }
        }
    }

    /// Many made-up sets of keys, each the game's of the day with some changed, read from either
    /// file: the same keys come out, none with two owners, none of the player's lost but 2 and 3,
    /// and no function that had another key is without one.
    #[test]
    fn no_key_of_the_players_is_lost() {
        let mut pool: Vec<Bind> = old_defaults().iter().flat_map(|d| d.1).flatten().collect();
        // (2 and 3 often, as they are what this is about.)
        for name in [
            "Digit2", "Digit3", "Digit2", "Digit3", "Digit5", "KeyJ", "KeyX", "KeyZ", "KeyL",
            "KeyM", "KeyV",
        ] {
            pool.push(crate::keymap::parse_bind(name).unwrap());
        }
        let gone = [K::Digit2, K::Digit3].map(Bind::from);
        let mut seed = 7u64;
        let mut roll = |n: usize| {
            // (A linear congruential generator: the same sets at every run.)
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let (mut took, mut moved) = (0, 0);
        for _ in 0..1_000 {
            let was = old_defaults();
            let mut old = was.clone();
            // (The control that has lost a key of its own besides, in half of them.)
            let control = old.iter_mut().find(|(f, _)| *f == Function::CarControl);
            if let (Some((_, keys)), 0) = (control, roll(2)) {
                keys[0] = Some(gone[roll(2)]);
            }
            for _ in 0..1 + roll(8) {
                let (at, slot, k) = (roll(old.len()), roll(SLOTS), pool[roll(pool.len())]);
                // (No game has let the course map's own keys open it, say.)
                let refused = !gone.contains(&k) && bindings::keyboard().refuses(k, old[at].0);
                // (Y saved for the restart in `controls.json` is the game's of an earlier day.)
                let earlier = old[at].0 == Function::RestartRun && k == K::KeyY.into();
                if refused || earlier {
                    continue;
                }
                let before = old.clone();
                for (_, keys) in &mut old {
                    for s in keys.iter_mut().filter(|s| **s == Some(k)) {
                        *s = None;
                    }
                }
                old[at].1[slot] = (roll(5) > 0).then_some(k);
                // (`controls.json` has a function's keys without their layouts: the arrows' first.
                // A driving control keeps one that is not taken.)
                let bad = |(f, [a, b]): &(Function, [Option<Bind>; SLOTS])| {
                    let left = [a, b].into_iter().flatten().any(|k| !gone.contains(k));
                    (a.is_none() && b.is_some()) || (f.driving() && !left)
                };
                if old.iter().any(bad) {
                    old = before;
                }
            }
            let (keys, news) = from_a_file(&old);
            let (saved, told) = from_a_section(&old);
            assert_eq!(keys, saved, "{old:?}");
            assert_eq!(news, told, "{old:?}");
            (took, moved) = (took + news.taken.len(), moved + news.moved.len());

            let all: Vec<Bind> = OFFERED
                .into_iter()
                .flat_map(|f| keys.bound(f).collect::<Vec<_>>())
                .collect();
            for (i, k) in all.iter().enumerate() {
                assert!(!all[..i].contains(k) && !gone.contains(k), "{k:?}: {old:?}");
            }
            for ((f, had), (_, games)) in old.iter().zip(&was) {
                let now: Vec<Bind> = keys.bound(*f).collect();
                let stays = had.iter().flatten().filter(|k| !gone.contains(k));
                assert!(
                    !now.is_empty() || stays.clone().count() == 0,
                    "{f:?}: {old:?}"
                );
                for k in stays {
                    // (One that is still the game's of that day may have followed it.)
                    let untouched = games.contains(&Some(*k)) && !f.defaults().contains(&Some(*k));
                    assert!(now.contains(k) || untouched, "{f:?} {k:?}: {old:?}");
                }
            }
        }
        assert!(took > 100 && moved > 100, "{took} taken, {moved} moved");
    }

    /// Keys of a section that does not name every function: the player's go before the game's.
    #[test]
    fn a_function_the_section_does_not_name_gives_way() {
        let keys = read(&json!({ "camera": ["KeyG"], "body": ["KeyM"], "minimap": ["KeyX"], "reset": ["KeyW"] })).0;
        let of = |f: Function| keys.keys(f).collect::<Vec<_>>();
        assert_eq!(of(Function::Camera), [K::KeyG]);
        assert_eq!(of(Function::Body), [K::KeyM]);
        assert_eq!(of(Function::Minimap), [K::KeyX]);
        assert_eq!(of(Function::Reset), [K::KeyW]);
        assert_eq!(of(Function::Throttle), [K::ArrowUp]);
        assert!(OFFERED
            .into_iter()
            .all(|f| !f.driving() || keys.count(f) > 0));
    }

    /// A section that is no list of functions has no keys: the game's are played.
    #[test]
    fn a_section_that_is_no_object_is_empty() {
        for wrong in [json!([]), json!("x"), json!(5), json!(true), json!(null)] {
            let dir = folder("wrong", wrong.clone());
            assert_eq!(player_keys(&dir), KeyMap::default(), "{wrong}");
            news(&dir);
            move_over(&dir);
            assert_eq!(player_keys(&dir), KeyMap::default(), "{wrong}");
            assert!(!text(&paths::controls_file_in(&dir)).contains("keyboard"));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Keys saved on the defaults of their day get today's before they move: here every one is
    /// the game's then, and no file is made of them.
    #[test]
    fn old_defaults_are_todays_before_the_move() {
        let mut v = KeyMap::default().to_json();
        v["back_to_start"] = json!(["Backspace"]);
        v["restart_run"] = json!(["KeyY"]);
        let dir = folder("old", v.clone());
        assert_eq!(move_over(&dir).len(), 1);
        assert_eq!(player_keys(&dir), KeyMap::default());
        assert!(!paths::keyboard_file(&dir).exists());
        assert!(paths::controls_before_file(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);

        v["camera"] = json!(["Digit5"]);
        let dir = folder("old", v);
        move_over(&dir);
        let mut want = KeyMap::default();
        want.take_over(Function::Camera, 0, K::Digit5).unwrap();
        assert_eq!(player_keys(&dir), want);
        assert!(paths::keyboard_file(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Beside a keyboard file that is refused nothing moves: the keys are played from
    /// `controls.json` until it is mended.
    #[test]
    fn a_refused_file_waits_to_be_mended() {
        let (keys, v) = camera_on_z();
        let dir = folder("refused", v);
        let file = paths::keyboard_file(&dir);
        std::fs::write(&file, "{").unwrap();
        let was = text(&paths::controls_file_in(&dir));
        // (One line for the two files: why, and what is played.)
        let said = KEYBOARD.read_player(&dir).1.expect("refused");
        assert!(said.contains("keyboard.json"), "{said}");
        assert!(said.contains("the keys saved in controls.json"), "{said}");
        assert_eq!(move_over(&dir), Vec::<String>::new());
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&file), "{");
        assert_eq!(text(&paths::controls_file_in(&dir)), was);
        assert!(!paths::controls_before_file(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
