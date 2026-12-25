//! The set of scene bricks (`M7_WORLD`) draws every building it should, brick by brick: the
//! coast's mapped ones, whose map is in the repository, by their outlines; and in every brick
//! as many as `buildings.txt` records, so houses only the lidar has are held too. A brick that
//! gains or loses buildings on purpose gets its new line there, in the same change. Without
//! `M7_WORLD` nothing is checked: the set is held by a run on it (`docs/world-publishing.md`).

use m7_scene::bake::{count, spec};
use std::path::{Path, PathBuf};

fn set() -> Option<PathBuf> {
    let set = std::env::var_os("M7_WORLD").map(PathBuf::from);
    if set.is_none() {
        eprintln!("skipped: no set of scene bricks (M7_WORLD)");
    }
    set
}

#[test]
fn every_brick_draws_as_many_buildings_as_recorded() {
    let Some(set) = set() else { return };
    let drawn = count::drawn(&set).unwrap();
    for (token, n) in &drawn {
        println!("{token} {n}");
    }
    let mut wrong = Vec::new();
    let mut unrecorded = drawn.clone();
    for l in include_str!("buildings.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let (token, n) = l.split_once(' ').unwrap();
        let n: usize = n.trim().parse().unwrap();
        unrecorded.remove(token);
        match drawn.get(token) {
            Some(d) if *d == n => {}
            Some(d) => wrong.push(format!("brick {token}: {d} buildings, {n} recorded")),
            None => wrong.push(format!("brick {token}: not in the set")),
        }
    }
    for (token, n) in unrecorded {
        wrong.push(format!("brick {token}: {n} buildings, no line in buildings.txt"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_mapped_building_of_the_coast_is_in_its_brick() {
    let Some(set) = set() else { return };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/tusa-cefalu");
    // (a hut of 30 m2 on the shore at Castel di Tusa that lies on a road whole)
    let said = count::buildings(
        &set,
        spec::by_name("tusa-cefalu").unwrap(),
        &dir,
        &[1088983379],
    );
    println!("{}", said.unwrap_or_else(|e| panic!("{e}")));
}
