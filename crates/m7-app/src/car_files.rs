//! The cars' files, `cars/<key>/car.ron`: each car's physics, read once at the start
//! (`m7_physics::car_file`). A car's file in the player's own folder of cars
//! (`paths::cars_dir`) is taken before the game's own; a car without a file, or with a wrong
//! one, stops the run with what is wrong. In a browser the page's own files are fetched before
//! the game starts (`web`).

use crate::cars::CarKind;
use m7_physics::car_file::{CarFile, NAME};
use std::path::PathBuf;
use std::sync::OnceLock;

/// The cars of this run, in `CarKind::ALL`'s order.
static CARS: OnceLock<Vec<CarFile>> = OnceLock::new();

/// Read every car for the rest of the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn install() -> Result<(), String> {
    keep(read_from(&folders())?)
}

/// Read every car from the texts the page fetched, in `CarKind::ALL`'s order.
#[cfg(target_arch = "wasm32")]
pub fn install_texts(texts: &[(String, String)]) -> Result<(), String> {
    keep(all_or_faults(texts.iter().map(|(file, text)| CarFile::read(file, text).map_err(|e| e.0)))?)
}

fn keep(cars: Vec<CarFile>) -> Result<(), String> {
    CARS.set(cars).map_err(|_| "the cars are already read".to_string())
}

/// A car's file as read.
pub fn of(kind: CarKind) -> &'static CarFile {
    #[cfg(test)]
    let cars = CARS.get_or_init(|| read_from(&folders()).unwrap_or_else(|e| panic!("{e}")));
    #[cfg(not(test))]
    let cars = CARS.get().expect("the cars' files are read at the start (`car_files::install`)");
    &cars[kind as usize]
}

/// The folders of cars, the first that has a car's file gives it: the player's own, then
/// the game's beside it (`world_fetch::beside_the_game`'s places).
fn folders() -> Vec<PathBuf> {
    // (Tests and builds run from a checkout, whatever folder they are started in.)
    #[cfg(test)]
    return vec![PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cars"))];
    #[cfg(not(test))]
    {
        let mut all = vec![crate::paths::cars_dir()];
        all.extend(crate::world_fetch::beside_the_game("cars"));
        all
    }
}

/// Every car from the first of `folders` that has it; all that is wrong, if anything is.
fn read_from(folders: &[PathBuf]) -> Result<Vec<CarFile>, String> {
    all_or_faults(CarKind::ALL.into_iter().map(|k| {
        let homes = folders.iter().map(|f| f.join(k.key()));
        let Some(home) = homes.into_iter().find(|f| f.join(NAME).is_file()) else {
            let looked: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
            return Err(format!("no file {}/{NAME} in any folder of cars: {}", k.key(), looked.join(", ")));
        };
        CarFile::load(&home).map_err(|e| e.0)
    }))
}

fn all_or_faults(read: impl Iterator<Item = Result<CarFile, String>>) -> Result<Vec<CarFile>, String> {
    let (cars, faults): (Vec<_>, Vec<_>) = read.partition(Result::is_ok);
    if faults.is_empty() {
        Ok(cars.into_iter().flatten().collect())
    } else {
        Err(faults.into_iter().filter_map(Result::err).collect::<Vec<_>>().join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> PathBuf {
        folders().remove(0)
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-car-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("piera")).unwrap();
        d
    }

    /// A car in the player's own folder is taken before the game's; the others are the game's.
    #[test]
    fn a_players_file_goes_before_the_games() {
        let own = scratch("own");
        let text = std::fs::read_to_string(game().join("piera").join(NAME)).unwrap();
        let changed = text.replacen("wheelbase: 1.84,", "wheelbase: 1.85,", 1);
        assert_ne!(text, changed);
        std::fs::write(own.join("piera").join(NAME), changed).unwrap();
        let cars = read_from(&[own.clone(), game()]).unwrap();
        assert_eq!(cars[CarKind::Piera as usize].physics.wheelbase, 1.85);
        assert_eq!(cars[CarKind::Bus as usize].physics.wheelbase, of(CarKind::Bus).physics.wheelbase);
        let _ = std::fs::remove_dir_all(&own);
    }

    /// A wrong file and a missing one are both said, each by its file; the game's own car does
    /// not stand in for a wrong one of the player's.
    #[test]
    fn what_is_wrong_is_said_file_by_file() {
        let own = scratch("wrong");
        std::fs::write(own.join("piera").join(NAME), "(format: 1, physics: (wheelbas: 1.0))").unwrap();
        let said = read_from(&[own.clone(), game()]).unwrap_err();
        assert!(said.contains("piera") && said.contains("line 1") && said.contains("wheelbas"), "{said}");
        let said = read_from(&[own.clone()]).unwrap_err();
        assert_eq!(said.lines().count(), CarKind::ALL.len(), "{said}");
        assert!(said.contains("no file bus/car.ron"), "{said}");
        let _ = std::fs::remove_dir_all(&own);
    }

    /// The engines the game lists for a car are its file's, in the file's order, and a car
    /// that lets the player choose tyres has sets to choose from.
    #[test]
    fn the_games_lists_are_the_files() {
        for k in CarKind::ALL {
            let file: Vec<&str> = of(k).physics.engines.iter().map(|e| e.id.as_str()).collect();
            let listed: Vec<&str> = k.engines().iter().map(|(code, _)| *code).collect();
            assert_eq!(file, listed, "{}", k.key());
            if crate::cars::options::find(k, crate::cars::options::Role::Tyres).is_some() {
                assert!(of(k).physics.tyres.len() > 1, "{}", k.key());
            }
        }
    }
}
