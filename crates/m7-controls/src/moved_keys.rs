//! The game's keys that have changed place (`assets/controls/moved_keys.ron`), by which a player's
//! key that is still the game's of its day follows the game's of today.

use super::bindings::Bindings;
use super::function::Function;
use crate::keymap::{parse_bind, Bind};
use serde_json::Value;
use std::sync::OnceLock;

const FILE: &str = "assets/controls/moved_keys.ron";
const TEXT: &str = include_str!("../../../assets/controls/moved_keys.ron");

/// What a function had in a layout, or in a variant's, before a revision.
#[derive(Debug)]
pub struct Moved {
    before: f64,
    pub function: Function,
    pub layout: String,
    pub variant: Option<String>,
    /// None: no key.
    pub was: Option<Bind>,
    /// Its name in the message.
    pub says: String,
}

fn read(text: &str) -> Result<Vec<Moved>, String> {
    const FIELDS: [&str; 6] = ["before", "function", "layout", "variant", "was", "says"];
    let all: Vec<Value> = m7_physics::car_file::notation()
        .from_str(text)
        .map_err(|e| format!("{FILE}: {e}"))?;
    let moved = all.iter().map(|e| {
        let wrong = |what: &str| format!("{FILE}: {what} is missing or not known in {e:?}");
        let fields = e.as_object().ok_or_else(|| wrong("an entry"))?;
        if let Some(k) = fields.keys().find(|k| !FIELDS.contains(&k.as_str())) {
            return Err(wrong(k));
        }
        let text = |field: &str| match e.get(field) {
            Some(v) => v.as_str().map(Some).ok_or_else(|| wrong(field)),
            None => Ok(None),
        };
        let needed = |field: &str| text(field)?.ok_or_else(|| wrong(field));
        let was = text("was")?.map(|k| parse_bind(k).ok_or_else(|| wrong("was")));
        Ok(Moved {
            before: e
                .get("before")
                .and_then(Value::as_f64)
                .ok_or_else(|| wrong("before"))?,
            function: Function::from_key(needed("function")?).ok_or_else(|| wrong("function"))?,
            layout: needed("layout")?.to_string(),
            variant: text("variant")?.map(str::to_string),
            was: was.transpose()?,
            says: needed("says")?.to_string(),
        })
    });
    moved.collect()
}

fn all() -> &'static [Moved] {
    static ALL: OnceLock<Vec<Moved>> = OnceLock::new();
    ALL.get_or_init(|| read(TEXT).unwrap_or_else(|e| panic!("{e}")))
}

/// What a file of `revision` was made with that has changed since: for each place its first
/// change after that revision.
pub fn since(revision: f64) -> Vec<&'static Moved> {
    let place = |m: &Moved| (m.function, m.layout.clone(), m.variant.clone());
    let later = |m: &&Moved| m.before > revision;
    let first = |m: &&Moved| {
        let mut others = all().iter().filter(later);
        !others.any(|o| place(o) == place(m) && o.before < m.before)
    };
    all().iter().filter(later).filter(first).collect()
}

/// Which of `asked`, keys the player has not touched, go to the key `game` has now (None: to
/// none), `bound` being every key of the player's. They are looked at together, as one may take
/// the place another leaves. One whose new key the player has on something else stays, and so
/// does whatever waits for its place. A key is given up for none only to one that takes it, and
/// not a function's last.
pub fn free(
    asked: Vec<&'static Moved>,
    bound: &[(Function, Bind)],
    game: &Bindings,
) -> Vec<(&'static Moved, Option<Bind>)> {
    let now = |m: &Moved| game.layout(&m.layout).and_then(|l| l.key(m.function));
    let mut going: Vec<_> = asked.into_iter().map(|m| (m, now(m))).collect();
    going.retain(|(m, to)| *to != m.was);
    loop {
        let leaves = |(f, k): &(Function, Bind)| {
            going
                .iter()
                .any(|(m, _)| m.function == *f && m.was == Some(*k))
        };
        let stays: Vec<_> = bound.iter().filter(|b| !leaves(b)).collect();
        let goes = |(m, to): &&(&'static Moved, Option<Bind>)| match to {
            Some(k) => !stays
                .iter()
                .any(|(f, b)| b == k && (*f == m.function || !f.shares_a_control_with(m.function))),
            None => {
                stays.iter().any(|(f, _)| *f == m.function)
                    && going.iter().any(|(_, to)| to.is_some() && *to == m.was)
            }
        };
        let next: Vec<_> = going.iter().filter(goes).copied().collect();
        if next.len() == going.len() {
            return next;
        }
        going = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file is read, and each of its entries is a place of the game's whose key is another
    /// now, changed in a revision there has been.
    #[test]
    fn the_moved_keys_are_places_of_the_games() {
        let game = crate::bindings::keyboard();
        let file: Value = serde_json::from_str(crate::figures::KEYBOARD.text).unwrap();
        let revision = file["revision"].as_f64().unwrap();
        assert!(since(revision).is_empty());
        for m in all() {
            assert!(m.before <= revision, "{m:?}");
            let layout = game.layout(&m.layout).expect("a layout");
            assert_ne!(layout.key(m.function), m.was, "{m:?}");
        }
        for wrong in [
            "[(before: 7)]",
            "[(before: 7, function: \"globe\", layout: \"arrows\", says: \"\", when: 1)]",
            "[(before: 7, function: \"fly\", layout: \"arrows\", says: \"\")]",
        ] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }
}
