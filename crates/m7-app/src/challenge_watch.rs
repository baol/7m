//! `--watch-challenges`: read the list of challenges and the coast run's file again when
//! the user's copies change (`challenge_file::user_file`: `list.json` and `coast.json` in
//! the user's `challenges` folder). Native builds only.
//!
//! Once a second the two files' modification times are compared with those last seen (a
//! copy made or removed is a change too: then the game's own is read). A change waits
//! while a coast run is under way (its start pressed, armed or running): the run is not
//! changed. Then the list is read again (`challenge_list::reload`) and the coast run's file
//! checked against the coast road's scene when that is the one driven
//! (`road_course::from_file`); what read is taken in (`challenge_list::file_moved`), and
//! the road scene is rebuilt round the car, which stays where it is, stopped
//! (`Sim::reload_scene`, as `--watch-scene` does): its streamed chunks, with the painted
//! start boxes, its flags and the course's marks are drawn again from the new figures,
//! and the run's course is placed again. A file that does not read keeps what is there,
//! is reported once (its name, the line and the field) and is tried again when it changes
//! again. On the lot the list is read again and nothing is rebuilt: its challenges are
//! built in code, and the list is read there by the globe and the drawer only. A coast
//! file changed off its scene is checked when that scene is next driven.

use crate::course_run::Runs;
use crate::courses::{Phase, Place};
use crate::SimRes;
use bevy::prelude::*;
use std::time::SystemTime;

pub fn install(app: &mut App) {
    app.insert_resource(Watch::default())
        .add_systems(Update, watch);
}

/// The files watched, by their ids (`challenge_file::user_file`): the list and the coast
/// run's file.
const FILES: [&str; 2] = ["list", crate::road_course::PLACE.key];

#[derive(Resource, Default)]
struct Watch {
    next_look: f64,
    /// The files' modification times when last looked at (none: no user's copy); none
    /// before the first look, whose files are those the game has read.
    seen: Option<[Option<SystemTime>; 2]>,
    /// The files changed since they were last taken in.
    waiting: [bool; 2],
    /// The wait for a run under way has been said.
    told: bool,
}

fn modified(id: &str) -> Option<SystemTime> {
    std::fs::metadata(crate::challenge_file::user_file(id))
        .and_then(|m| m.modified())
        .ok()
}

/// Whether a coast run is under way: its start pressed (the course coming out), armed or
/// running. A finished one, or one not started, is not.
fn coast_under_way(runs: &Runs) -> bool {
    runs.run.as_ref().is_some_and(|(k, r)| {
        runs.courses.get(*k).is_some_and(|c| c.place == Place::Coast)
            && (r.arming.is_some() || matches!(r.phase, Phase::Armed | Phase::Running))
    })
}

fn watch(
    mut w: ResMut<Watch>,
    mut sim: ResMut<SimRes>,
    runs: Option<Res<Runs>>,
    time: Res<Time<Real>>,
) {
    let w = &mut *w;
    let now = time.elapsed_secs_f64();
    if now < w.next_look {
        return;
    }
    w.next_look = now + 1.0;
    let times = FILES.map(modified);
    let Some(seen) = w.seen.replace(times) else {
        return;
    };
    for (waiting, (new, old)) in w.waiting.iter_mut().zip(times.iter().zip(&seen)) {
        if new != old {
            *waiting = true;
        }
    }
    if !w.waiting.iter().any(|&x| x) {
        return;
    }
    if runs.as_deref().is_some_and(coast_under_way) {
        if !std::mem::replace(&mut w.told, true) {
            info!("--watch-challenges: a file changed; taken in once the run is over");
        }
        return;
    }
    w.told = false;
    let [list, coast] = std::mem::take(&mut w.waiting);
    let mut moved = false;
    if list {
        match crate::challenge_list::reload() {
            Ok(n) => {
                info!("--watch-challenges: the list read again, {n} challenges");
                moved = true;
            }
            Err(e) => warn!("--watch-challenges: {e}; the list stays as it was"),
        }
    }
    if coast {
        // (Checked on the ground it is placed on: a scene file's roads, a world of bricks'
        // metres; its lines there as their ground is drawn, `course_view::course_marks`.)
        let on_scene = |r: &std::sync::Arc<crate::scene::RoadScene>| {
            let here = r.scene.name == crate::road_course::SCENE_KEY;
            here.then(|| crate::road_course::from_file(r))
        };
        let check = match (&sim.0.road, &sim.0.world) {
            (Some(r), _) => on_scene(r),
            (None, Some(w)) => Some(crate::road_course::from_file_in(w)),
            (None, None) => None,
        };
        match check {
            Some(Err(e)) => {
                warn!("--watch-challenges: {e}; the coast run stays as it was")
            }
            _ => {
                crate::challenge_list::file_moved();
                info!("--watch-challenges: the coast run's file read again");
                moved = true;
            }
        }
    }
    if !moved {
        return;
    }
    if let Some(road) = sim.0.road.clone() {
        sim.0.reload_scene(road);
        info!("--watch-challenges: the scene rebuilt round the car");
    }
}
