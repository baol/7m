//! The shades of the houses whose colour the map gives in a word (`m7_scene::house_colours`), read once at the start
//! from `houses/colours.ron` beside the game, as its cars are; a browser's start fetches it (`web`). Without the file, or
//! with a mistake in it, the game says so and those houses have ordinary colours.

use m7_scene::house_colours::Shades;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::OnceLock;

/// The file, under the game's data.
pub const FILE: &str = "houses/colours.ron";

static SHADES: OnceLock<Shades> = OnceLock::new();

/// The run's shades.
pub fn shades() -> &'static Shades {
    #[cfg(not(target_arch = "wasm32"))]
    let read = || of(text_in(&folders()));
    #[cfg(target_arch = "wasm32")]
    let read = Shades::default;
    SHADES.get_or_init(read)
}

/// Keeps what the page fetched: the file's text, or why there is none.
#[cfg(target_arch = "wasm32")]
pub fn keep(text: Result<String, String>) {
    let _ = SHADES.set(of(text.map(|t| (FILE.to_string(), t))));
}

/// Where the folder may lie. (The tests take the checkout's, whatever folder they are started in.)
#[cfg(not(target_arch = "wasm32"))]
fn folders() -> Vec<PathBuf> {
    match cfg!(test) {
        true => vec![PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/houses"))],
        false => crate::world_fetch::beside_the_game("houses"),
    }
}

/// The name and the text of the file in the first of `folders` that has it.
#[cfg(not(target_arch = "wasm32"))]
fn text_in(folders: &[PathBuf]) -> Result<(String, String), String> {
    let file = folders.iter().map(|f| f.join("colours.ron")).find(|f| f.is_file()).ok_or(format!("no {FILE} beside the game"))?;
    let name = file.display().to_string();
    std::fs::read_to_string(&file).map_err(|e| format!("{name}: {e}")).map(|text| (name, text))
}

/// The shades of a file, or none and a message.
fn of(file: Result<(String, String), String>) -> Shades {
    let read = file.and_then(|(name, text)| Shades::read(&text).map_err(|e| format!("{name}: {e}")));
    read.unwrap_or_else(|e| {
        say(&format!("7m: {e}\n7m: houses whose colour the map gives in a word are drawn in ordinary colours"));
        Shades::default()
    })
}

/// (The file is read before the app is made, and its log with it: to the terminal, or the browser's console.)
fn say(line: &str) {
    #[cfg(target_arch = "wasm32")]
    web_sys::console::warn_1(&line.into());
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shades are the file's as it is at the start: a changed figure needs no build. A missing or a wrong file
    /// gives none.
    #[test]
    fn the_shades_are_those_of_the_file_beside_the_game() {
        let dir = std::env::temp_dir().join(format!("7m-house-colours-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, gone) = (dir.join("colours.ron"), dir.join("none"));
        let read = || of(text_in(&[gone.clone(), dir.clone()]));
        assert_eq!(read(), Shades::default());
        let ours = std::fs::read_to_string(folders()[0].join("colours.ron")).unwrap();
        std::fs::write(&file, &ours).unwrap();
        assert!(read() == *shades() && read() != Shades::default());
        let (before, figure) = ours.split_once("word: \"red\", wall: (").unwrap();
        let after = &figure[figure.find(')').unwrap()..];
        std::fs::write(&file, format!("{before}word: \"red\", wall: (1, 2, 3{after}")).unwrap();
        assert!(read() != *shades() && read() != Shades::default());
        std::fs::write(&file, &ours[..ours.len() / 2]).unwrap();
        assert_eq!(read(), Shades::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
