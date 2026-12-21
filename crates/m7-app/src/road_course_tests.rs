//! The coast road's timed run on the baked scene (`road_course`, `courses::Run` one way,
//! `course_run` on the road): the course found by name in the scene, its splits in order
//! and spaced as aimed, its start box on the forecourt before the start line, the climb
//! from there to the route, the gates clear of the houses, a run started
//! from the box as the loop's (and none without a start), a drive down the route timing
//! every split and the finish, lines that do not count backwards or across a jump, and
//! the run's rules. The tests that need
//! the scene print a note and pass without it (`M7_SCENES`, as the other scene tests).

use crate::course_run::{self, coast_verdict, step, Runs};
use crate::courses::{Course, Entrant, Event, Obs, Phase, Place, Run};
use crate::road_course::{self, Resolved};
use crate::scene::{RoadScene, SceneId};
use crate::sim::Sim;
use std::sync::Arc;

fn road() -> Option<Arc<RoadScene>> {
    match crate::scene::road(SceneId::TusaCefalu) {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("tusa-cefalu scene not available, test skipped: {e}");
            None
        }
    }
}

fn resolved(r: &RoadScene) -> Resolved {
    road_course::resolve(&r.scene, &r.terrain).expect("the course in the scene")
}

/// The splits are all found, in order along the road, a split every 1.5 to 3 km (the one
/// gap under 1.5 km, Camping Lo Scoglio to Galleria Tonnara, is 1.45 km: no named place
/// lies between them that keeps both the tonnara and Milianni), the start at the
/// restaurant on the Lampare below the castle, its climb joining the route at Castel di
/// Tusa, and the finish at the scene's Cefalù.
#[test]
fn the_course_is_found_by_name_in_the_scene() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    println!("{}", c.describe());
    for p in std::iter::once(&c.start)
        .chain(&c.splits)
        .chain([&c.finish])
    {
        println!(
            "  {:7.0} m  km {:5.2}  {}  <- {}",
            p.s,
            p.m / 1000.0,
            p.name,
            p.from
        );
    }
    assert!(c.dropped.is_empty(), "left out: {:?}", c.dropped);
    assert_eq!(c.splits.len(), road_course::SPLITS.len());
    for (p, m) in c.splits.iter().zip(road_course::SPLITS) {
        assert_eq!(p.name, m.name);
    }
    // West: against the station.
    assert_eq!(c.dir, -1.0);
    let place = |n: &str| r.scene.places.iter().find(|p| p.name == n).unwrap().s;
    println!(
        "the climb: {:.0} m from the line to the route at station {:.0}, the box {:.1} m before the line",
        c.lead.len, c.lead.join, c.lead.at_line
    );
    assert!(
        (c.lead.join - place("Castel di Tusa")).abs() < 400.0,
        "the climb joins at Castel di Tusa: {}",
        c.lead.join
    );
    // (The streets' centre lines from the loop by the restaurant to the SS113: about 550
    // m on the bake of 21 December 2026.)
    assert!((400.0..700.0).contains(&c.lead.len), "{}", c.lead.len);
    assert_eq!(c.finish.s, place("Cefalù"));
    let mut ms = vec![0.0];
    ms.extend(c.splits.iter().map(|p| p.m));
    ms.push(c.length());
    for w in ms.windows(2) {
        let gap = w[1] - w[0];
        assert!(
            (1400.0..=3000.0).contains(&gap),
            "a gap of {:.2} km at km {:.2}",
            gap / 1000.0,
            w[0] / 1000.0
        );
    }
    // (22.6 km along the route and the climb's 0.55 km.)
    assert!((22_500.0..24_000.0).contains(&c.length()), "{}", c.length());
    // The same scene, the same version and identity.
    let again = resolved(&r);
    assert_eq!(again.version, c.version);
    assert_eq!(again.scene, c.scene);
    // The finish moved by a rebake: another version.
    let mut moved = c.finish.clone();
    moved.s -= 300.0;
    let v = road_course::version_of(&r.scene, &c.start, &c.lead, &c.splits, &moved);
    assert_ne!(v, c.version);
}

/// Observations along the route's westbound lane from station `from` to `to` at `v`
/// [m/s], one every `dt` [s], from time `t0`.
fn drive(r: &RoadScene, from: f64, to: f64, v: f64, dt: f64, t0: f64) -> Vec<Obs> {
    let t = &r.terrain;
    let dir = if to < from { -1.0 } else { 1.0 };
    let n = ((to - from).abs() / (v * dt)).ceil() as usize;
    (0..=n)
        .map(|i| {
            let s = from + dir * (i as f64) * v * dt;
            let (p, yaw, _) = t.road_point(0, s.clamp(0.0, 29_000.0), dir * 1.8);
            let f = if dir < 0.0 {
                [-yaw.cos(), yaw.sin()]
            } else {
                [yaw.cos(), -yaw.sin()]
            };
            Obs {
                t: t0 + i as f64 * dt,
                pos: p,
                nose: [p[0] + 1.7 * f[0], p[1] + 1.7 * f[1]],
                fwd: f,
                speed: v,
            }
        })
        .collect()
}

/// Observations along a path of points (x, z) at `v` [m/s], one every `dt` [s], from
/// time `t0`.
fn along_path(pts: &[[f64; 2]], v: f64, dt: f64, t0: f64) -> Vec<Obs> {
    let mut out = Vec::new();
    let mut t = t0;
    let mut carry = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 1e-6 {
            continue;
        }
        let f = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let mut u = carry;
        while u < l {
            let p = [a[0] + f[0] * u, a[1] + f[1] * u];
            out.push(Obs {
                t,
                pos: p,
                nose: [p[0] + 1.7 * f[0], p[1] + 1.7 * f[1]],
                fwd: f,
                speed: v,
            });
            t += dt;
            u += v * dt;
        }
        carry = u - l;
    }
    out
}

/// The climb: from the start box's middle over the line and up the streets to the
/// route's centre line, at `v` [m/s] from time `t0`.
fn climb(c: &Resolved, v: f64, dt: f64, t0: f64) -> Vec<Obs> {
    along_path(&c.lead.path, v, dt, t0)
}

/// The lead's path between `a` and `b` along the course [m] (negative before the line),
/// either way.
fn lead_part(c: &Resolved, a: f64, b: f64) -> Vec<[f64; 2]> {
    let at = |m: f64| {
        let mut u = m + c.lead.at_line;
        for w in c.lead.path.windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            if u <= l || l == 0.0 {
                let f = if l > 0.0 {
                    (u / l).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return [
                    w[0][0] + (w[1][0] - w[0][0]) * f,
                    w[0][1] + (w[1][1] - w[0][1]) * f,
                ];
            }
            u -= l;
        }
        *c.lead.path.last().unwrap()
    };
    let n = ((b - a).abs().ceil() as usize).max(1);
    (0..=n)
        .map(|i| at(a + (b - a) * i as f64 / n as f64))
        .collect()
}

fn feed(run: &mut Run, c: &Course, obs: &[Obs]) -> Vec<Event> {
    obs.iter().flat_map(|o| run.update(c, *o, &[])).collect()
}

/// Down the whole road at 25 m/s, armed: the clock starts at the start line, every split
/// is passed once in order at its distance's time, the finish ends the run with no split
/// missed.
#[test]
fn a_drive_down_the_route_times_every_split_and_the_finish() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c, &r.terrain);
    assert!(course.one_way);
    assert_eq!(course.place, Place::Coast);
    let mut run = Run::armed(&course, Entrant::default());
    let v = 25.0;
    let up = climb(&c, v, 0.05, 0.0);
    let t1 = up.last().unwrap().t + 0.05;
    let mut obs = up;
    obs.extend(drive(&r, c.lead.join, c.finish.s - 200.0, v, 0.05, t1));
    let ev = feed(&mut run, &course, &obs);
    let started = ev.iter().filter(|e| **e == Event::Started).count();
    assert_eq!(started, 1);
    let passed: Vec<(usize, f64)> = ev
        .iter()
        .filter_map(|e| match e {
            Event::Passed { step, time } => Some((*step, *time)),
            _ => None,
        })
        .collect();
    assert_eq!(passed.len(), c.splits.len() + 1, "{passed:?}");
    for (k, (step, time)) in passed.iter().enumerate() {
        assert_eq!(*step, k);
        let m = c.splits.get(k).unwrap_or(&c.finish).m;
        // The lane is 1.8 m off the centre line: its length differs from the chainage
        // by under 0.5 % on these bends (the climb follows the streets' centre lines, a
        // corner cut at each street's end: a few metres).
        assert!(
            (time - m / v).abs() < 0.005 * m / v + 0.5,
            "split {k}: {time:.2} s for {m:.0} m"
        );
    }
    let fin: Vec<_> = ev
        .iter()
        .filter_map(|e| match e {
            Event::Finished { time, skipped, .. } => Some((*time, *skipped)),
            _ => None,
        })
        .collect();
    assert_eq!(fin.len(), 1);
    assert_eq!(fin[0].1, 0, "no split missed");
    assert_eq!(run.phase, Phase::Done);
    assert!((fin[0].0 - passed.last().unwrap().1).abs() < 1e-9);
}

/// The other way: from Cefalù east past the start, no run starts; a split's line crossed
/// backwards counts for nothing; a jump over lines (a teleport the run was not told of)
/// counts for nothing, and the splits jumped over make the run no time.
#[test]
fn lines_count_only_forwards_and_never_across_a_jump() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c, &r.terrain);
    // Eastbound over the whole course.
    let mut run = Run::new(&course);
    let ev = feed(
        &mut run,
        &course,
        &drive(&r, c.finish.s - 100.0, c.lead.join + 100.0, 30.0, 0.05, 0.0),
    );
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(run.phase, Phase::Idle);
    // Down the climb, from the route to the forecourt, over the start line backwards.
    let mut down = c.lead.path.clone();
    down.reverse();
    let ev = feed(&mut run, &course, &along_path(&down, 10.0, 0.05, 1000.0));
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(run.phase, Phase::Idle);
    // Started, past the first split, then back east over it and west again.
    let mut run = Run::armed(&course, Entrant::default());
    let s1 = c.splits[0].s;
    let up = climb(&c, 20.0, 0.05, 0.0);
    let mut t = up.last().unwrap().t + 0.05;
    let mut ev = feed(&mut run, &course, &up);
    let mut go = |run: &mut Run, a: f64, b: f64| {
        let obs = drive(&r, a, b, 20.0, 0.05, t);
        t = obs.last().unwrap().t + 0.05;
        feed(run, &course, &obs)
    };
    ev.extend(go(&mut run, c.lead.join, s1 - 30.0));
    assert!(ev.contains(&Event::Started));
    assert_eq!(run.step, 1);
    let ev = go(&mut run, s1 - 30.0, s1 + 30.0);
    assert!(ev.is_empty(), "backwards over a split: {ev:?}");
    let ev = go(&mut run, s1 + 30.0, s1 - 30.0);
    assert!(
        ev.is_empty(),
        "over it again forwards: already passed: {ev:?}"
    );
    assert_eq!(run.step, 1);
    // Backwards over the next split's line from its far side (the car put there).
    let s2 = c.splits[1].s;
    // (Its first observation puts the car there: a jump, nothing counted.)
    let far = drive(&r, s2 - 40.0, s2 + 40.0, 20.0, 0.05, t);
    let ev = feed(&mut run, &course, &far);
    assert!(ev.is_empty(), "backwards over the next split: {ev:?}");
    assert_eq!(run.step, 1);
    t = far.last().unwrap().t + 0.05;
    // A jump from before split 2 to past split 5 in one observation: nothing.
    let before = drive(&r, s2 + 40.0, s2 + 39.0, 20.0, 0.05, t);
    feed(&mut run, &course, &before);
    let after = drive(
        &r,
        c.splits[4].s - 50.0,
        c.splits[4].s - 60.0,
        20.0,
        0.05,
        before.last().unwrap().t + 0.05,
    );
    let ev = feed(&mut run, &course, &after);
    assert!(ev.is_empty(), "across a jump: {ev:?}");
    assert_eq!(run.step, 1);
    // On to the finish from there: splits 2 to 5 never crossed, no time.
    let rest = drive(
        &r,
        c.splits[4].s - 60.0,
        c.finish.s - 100.0,
        30.0,
        0.05,
        after.last().unwrap().t + 0.05,
    );
    let ev = feed(&mut run, &course, &rest);
    let fin = ev.iter().find_map(|e| match e {
        Event::Finished { skipped, .. } => Some(*skipped),
        _ => None,
    });
    assert_eq!(fin, Some(4), "{ev:?}");
    assert_eq!(run.phase, Phase::Done);
    // Driven back over the start line and on over it again: no new run without a start.
    let t = rest.last().unwrap().t + 0.05;
    let back = along_path(&lead_part(&c, 30.0, -10.0), 10.0, 0.05, t);
    feed(&mut run, &course, &back);
    let again = along_path(
        &lead_part(&c, -10.0, 30.0),
        10.0,
        0.05,
        back.last().unwrap().t + 0.05,
    );
    let ev = feed(&mut run, &course, &again);
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(run.phase, Phase::Done);
}

/// The start box: 6 m by 6 m on the forecourt in front of the restaurant, every point of
/// it on plain asphalt that is no street's (`terrain::Surface::Asphalt`, no owner road) and
/// in no building, turned to face the start line, wholly before it (its far side 12 m
/// before it, as the loop's); the car's home (the restart key, `--at lampare`) its middle,
/// facing the line; its START board off every road; and the scene's own start there too.
#[test]
fn the_start_box_is_on_the_forecourt_before_the_line() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let course = road_course::course(&c, t);
    let b = course.start_box;
    assert!((b[1] - b[0] - road_course::BOX_SIDE).abs() < 1e-9);
    assert!((b[3] - b[2] - road_course::BOX_SIDE).abs() < 1e-9);
    let (home, yaw, _) = road_course::home(t, &c);
    assert!(course.in_start_box(home), "the home in the box");
    assert_eq!(course.home, (home, yaw));
    assert!((course.box_yaw - yaw).abs() < 1e-9, "turned as the home");
    // The line's middle on the street ahead of the home, within a degree.
    let [la, lb] = road_course::start_line(t, &c);
    let mid = road_course::sample_on(t, c.lead.roads[0], c.start.s).p;
    let to = (-(mid[1] - home[1])).atan2(mid[0] - home[0]);
    let turn = (to - yaw).rem_euclid(std::f64::consts::TAU);
    assert!(
        turn.min(std::f64::consts::TAU - turn) < 1f64.to_radians(),
        "{turn}"
    );
    // Every point of the box (a hair inside): on plain asphalt, no street's, in no
    // building, before the line.
    let m = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
    let (sn, cs) = course.box_yaw.sin_cos();
    let h = 0.5 * road_course::BOX_SIDE - 1e-6;
    // (The distance from the line.)
    let ahead = |p: [f64; 2]| {
        let (dx, dz) = (lb[0] - la[0], lb[1] - la[1]);
        ((dx * (p[1] - la[1]) - dz * (p[0] - la[0])) / dx.hypot(dz)).abs()
    };
    let mut near = f64::MAX;
    for i in 0..=12 {
        for j in 0..=12 {
            let (u, v) = (
                -h + 2.0 * h * i as f64 / 12.0,
                -h + 2.0 * h * j as f64 / 12.0,
            );
            let p = [m[0] + u * cs + v * sn, m[1] - u * sn + v * cs];
            assert!(course.in_start_box(p), "{u} {v}");
            assert_eq!(
                t.surface(p[0], p[1]).0,
                m7_scene::terrain::Surface::Asphalt,
                "plain asphalt at {p:?}"
            );
            assert_eq!(t.owner_road(p[0], p[1]), None, "no street's: {p:?}");
            assert!(
                !r.scene
                    .buildings
                    .iter()
                    .any(|bd| road_course::near_line(&bd.pts, true, p, 0.0)),
                "in a building: {p:?}"
            );
            near = near.min(ahead(p));
        }
    }
    assert!(
        (near - (c.lead.at_line - 0.5 * road_course::BOX_SIDE)).abs() < 0.5
            && (11.0..13.5).contains(&near),
        "the far side {near:.2} m from the line"
    );
    // A point 3.2 m from the middle along the box is out.
    assert!(!course.in_start_box([m[0] + 3.2 * cs, m[1] - 3.2 * sn]));
    // The drawn box is the course's, and its START board found a spot off every road,
    // clear of the houses.
    let drawn = crate::course_view::start_box(&r.scene, t, &c);
    assert!((drawn.mid[0] - m[0]).hypot(drawn.mid[2] - m[1]) < 1e-9);
    let (q, _) = drawn.board.expect("a clear spot for the START board");
    assert_eq!(t.owner_road(q[0], q[2]), None, "the board off every road");
    println!(
        "START board {:.1} m from the box's middle",
        (q[0] - m[0]).hypot(q[2] - m[1])
    );
    // The scene's own start (no `--at`): in the box, facing the line.
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    let p = sim.car.chassis_pose().translation;
    assert!(
        (p.x - home[0]).hypot(p.z - home[1]) < 0.1,
        "the scene's start at the box: {:.1}, {:.1}",
        p.x,
        p.z
    );
    assert_eq!(sim.layout.spawn, (home, yaw));
}

/// The climb from the start line to the route: every street of `RESTAURANT_START.ways`
/// found, in order, the path through them with no step between two points of it longer
/// than a street's end to the next street's (a junction's width, 8 m at most) and no
/// slope steeper than 25 % on the scene's surface, ending on the route's centre line.
/// (The lower Via Turrisi, one-way, and Via Turrisi's upper piece are driven the way
/// they run.)
#[test]
fn the_climb_joins_the_route() {
    use m7_physics::Terrain;
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    assert_eq!(c.lead.roads.len(), road_course::RESTAURANT_START.ways.len());
    for (k, (&ri, id)) in c
        .lead
        .roads
        .iter()
        .zip(road_course::RESTAURANT_START.ways)
        .enumerate()
    {
        assert!(r.scene.roads[ri].osm.contains(id), "street {k}");
    }
    assert_eq!(c.lead.dir, 1.0, "the loop the way it runs");
    // Every one-way street driven the way it runs: its stations growing (a one-way
    // ribbon's stations grow with the traffic, `m7-scene`'s
    // `one_way_ribbons_run_with_the_traffic`).
    assert_eq!(c.lead.legs.len(), c.lead.roads.len());
    for &(ri, entry, exit) in &c.lead.legs {
        let road = &r.scene.roads[ri];
        println!(
            "  {} ({}): {entry:.0} to {exit:.0}{}",
            road.name,
            ri,
            if road.oneway { ", one-way" } else { "" }
        );
        if road.oneway {
            assert!(
                exit > entry,
                "{} ({ri}) driven against its one-way: {entry:.0} to {exit:.0}",
                road.name
            );
        }
    }
    let mut steep: f64 = 0.0;
    for w in c.lead.path[1..].windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        assert!(l < 8.0, "a gap of {l:.1} m at {:?}", w[0]);
        // (Over each metre or so of it: the drivable surface's heights.)
        let n = (l / 0.5).ceil().max(1.0) as usize;
        for i in 0..n {
            let at = |f: f64| {
                [
                    w[0][0] + (w[1][0] - w[0][0]) * f,
                    w[0][1] + (w[1][1] - w[0][1]) * f,
                ]
            };
            let (p, q) = (at(i as f64 / n as f64), at((i + 1) as f64 / n as f64));
            let dl = (q[0] - p[0]).hypot(q[1] - p[1]);
            if dl > 0.05 {
                let g = (t.height(q[0], q[1]) - t.height(p[0], p[1])) / dl;
                steep = steep.max(g.abs());
                assert!(g.abs() < 0.25, "a slope of {:.0} % at {p:?}", 100.0 * g);
            }
        }
    }
    let end = *c.lead.path.last().unwrap();
    let (s, d, _) = t.nearest_on(0, end[0], end[1]).unwrap();
    assert!(d.abs() < 0.1 && (s - c.lead.join).abs() < 1.5, "{s} {d}");
    println!(
        "the climb: {:.0} m, steepest {:.0} %",
        c.lead.len,
        100.0 * steep
    );
}

/// No car gets from the start box round the start line's ends: over the ground near the
/// line (within `NEAR` of its middle, and the way from the box to it), a car's middle
/// kept `HALF` from every house and wall reaches no point of the line's street just past
/// the line without crossing it. (Farther off, the loop's first leg leads up against its
/// traffic, over the paved ground behind the house between the legs, to its second leg
/// past the line: a run started that way never crosses the line, so it is never timed,
/// and it is no longer armed 200 m from the box.)
#[test]
fn the_line_spans_the_way_out_of_the_box() {
    // (Estimate: half the narrowest car's width, the city car's 1.5 m, less a little.)
    const HALF: f64 = 0.7;
    // (A choice: the ground round the line, short of the paved way behind the house.)
    const NEAR: f64 = 10.0;
    const CELL: f64 = 0.25;
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let [la, lb] = road_course::start_line(t, &c);
    let mid = [0.5 * (la[0] + lb[0]), 0.5 * (la[1] + lb[1])];
    let (m, _) = road_course::box_middle(t, &c);
    let dist_seg = |q: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let f = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
        (a[0] + f * dx - q[0]).hypot(a[1] + f * dz - q[1])
    };
    let inside =
        |q: [f64; 2]| (q[0] - mid[0]).hypot(q[1] - mid[1]) < NEAR || dist_seg(q, m, mid) < 4.0;
    let walls: Vec<&Vec<[f64; 2]>> = r
        .scene
        .walls
        .iter()
        .filter(|w| w.kind != m7_scene::format::wall::KERB)
        .map(|w| &w.pts)
        .collect();
    let x0 = m[0].min(mid[0]) - NEAR - 1.0;
    let z0 = m[1].min(mid[1]) - NEAR - 1.0;
    let nx = ((m[0].max(mid[0]) + NEAR + 1.0 - x0) / CELL) as i64;
    let nz = ((m[1].max(mid[1]) + NEAR + 1.0 - z0) / CELL) as i64;
    let at = |i: i64, j: i64| [x0 + CELL * i as f64, z0 + CELL * j as f64];
    let free = |q: [f64; 2]| {
        inside(q)
            && dist_seg(q, la, lb) > 0.5 * CELL
            && !r
                .scene
                .buildings
                .iter()
                .any(|b| road_course::near_line(&b.pts, true, q, HALF))
            && !walls
                .iter()
                .any(|w| road_course::near_line(w, false, q, HALF))
    };
    let start = (((m[0] - x0) / CELL) as i64, ((m[1] - z0) / CELL) as i64);
    assert!(free(at(start.0, start.1)), "the box's middle is clear");
    let mut seen = std::collections::HashSet::from([start]);
    let mut todo = vec![start];
    let road = c.lead.roads[0];
    let mut past = Vec::new();
    while let Some((i, j)) = todo.pop() {
        let q = at(i, j);
        if t.owner_road(q[0], q[1]) == Some(road) {
            if let Some((s, _, _)) = t.nearest_on(road, q[0], q[1]) {
                if s > c.start.s + 1.0 && s < c.start.s + 8.0 {
                    past.push(q);
                }
            }
        }
        for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let k = (i + di, j + dj);
            if k.0 >= 0
                && k.1 >= 0
                && k.0 < nx
                && k.1 < nz
                && !seen.contains(&k)
                && free(at(k.0, k.1))
            {
                seen.insert(k);
                todo.push(k);
            }
        }
    }
    println!(
        "from the box: {} cells reached near the line, {} of them on the street just past it",
        seen.len(),
        past.len()
    );
    assert!(seen.len() > 1000, "the flood went nowhere");
    assert!(
        past.is_empty(),
        "round the line's ends onto the street past it, at {:?}",
        &past[..past.len().min(5)]
    );
}

/// The gates stand clear of the houses: at the start and at the finish, the line from
/// post to post keeps a post's half side from every building's footprint, and each post
/// stands off the asphalt (against a house on the verge at the nearest) and within
/// `POST_OUT` and `POST_SEARCH` of the asphalt and its verge at the farthest.
#[test]
fn the_gates_stand_clear_of_buildings() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let half = road_course::POST_HALF;
    for (what, road, s) in [
        ("start", c.lead.roads[0], c.start.s),
        ("finish", 0, c.finish.s),
    ] {
        let [a, b] = road_course::gate_ends(&r.scene, t, road, s);
        for i in 0..=200 {
            let f = i as f64 / 200.0;
            let q = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
            if let Some(k) = r
                .scene
                .buildings
                .iter()
                .position(|bd| road_course::near_line(&bd.pts, true, q, half))
            {
                let bd = &r.scene.buildings[k];
                panic!(
                    "the {what} gate at {q:?} in building {k} (roof kind {}, {:.1} m high, {:?})",
                    bd.roof, bd.height, bd.pts
                );
            }
        }
        let smp = road_course::sample_on(t, road, s);
        for (k, d) in road_course::post_offsets(&r.scene, t, road, s)
            .into_iter()
            .enumerate()
        {
            let base = smp.hw[k] + smp.verge + road_course::POST_OUT;
            let edge = smp.hw[k] + half + road_course::POST_GAP;
            assert!(
                (edge - 1e-9..=base + road_course::POST_SEARCH).contains(&d.abs()),
                "the {what} gate's post {k} at {d:.2} m"
            );
            println!(
                "{what} gate's post {k}: {:.2} m from the centre line, {:.2} m past the asphalt",
                d.abs(),
                d.abs() - smp.hw[k]
            );
        }
        println!(
            "{what} gate: posts {:.1} m apart",
            (b[0] - a[0]).hypot(b[1] - a[1])
        );
    }
}

/// The run from the start box, as on the loop: standing still in the box it is ready,
/// the start opens "Who's driving?" for the coast road, its answer arms the run after
/// the cones' second, and the clock starts at the line. Without a start, driving over
/// the line times nothing, and the panel shows nothing far from the box.
#[test]
fn a_run_starts_from_the_box_and_none_without_a_start() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let back = -c.lead.at_line;
    // No start: over the line and on, nothing timed.
    let mut g = Road::idle(&r);
    assert!(g.shown().contains("D-pad down to start"), "{}", g.shown());
    assert!(g.shown().contains("start line at Lampare"), "{}", g.shown());
    g.climb(&c, back, 300.0, 20.0);
    assert_ne!(g.phase(), Some(Phase::Running));
    assert!(g.shown().is_empty(), "300 m on: {}", g.shown());
    // Far from the box (the old panel showed from 1.5 km): nothing.
    g.go(c.station(-500.0), c.station(-400.0), 20.0, -1.8);
    assert!(
        g.shown().is_empty(),
        "on the route east of the climb: {}",
        g.shown()
    );
    // In the box, stopped: ready; the start asks for the coast road.
    let mut g = Road::idle(&r);
    g.stand(&c);
    assert_eq!(g.phase(), Some(Phase::Ready));
    assert_eq!(course_run::start_pressed(&g.runs), Some(Place::Coast));
    assert!(course_run::answer(&mut g.runs, Some("Mia".to_string())));
    assert_eq!(g.runs.driver, "Mia", "the records' name");
    for _ in 0..30 {
        g.stand(&c);
    }
    assert_eq!(g.phase(), Some(Phase::Armed));
    assert!(g.shown().contains("Mia: go when ready"), "{}", g.shown());
    // Off over the line at 10 m/s: the clock from the line.
    let t_line = g.t + c.lead.at_line / 10.0;
    g.climb(&c, back, 20.0, 10.0);
    let run = &g.runs.run.as_ref().unwrap().1;
    assert_eq!(run.phase, Phase::Running);
    assert!((run.t0 - t_line).abs() < 0.2, "{} vs {t_line}", run.t0);
}

/// An armed run driven away from the box instead of over the line lapses once the car is
/// `ARMED_REACH` from the box: no gold-light-off "armed" readout across the scene, and
/// coming back over the line later times nothing. Within the reach it stays armed.
#[test]
fn an_armed_run_driven_away_lapses() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let mut g = Road::armed(&r);
    assert_eq!(g.phase(), Some(Phase::Armed));
    // Away from the line, straight back from the box (the harness puts the car where it
    // is told, through walls and over the sea): armed while near, then idle.
    let (m, yaw) = road_course::box_middle(&r.terrain, &c);
    let away = |d: f64| [m[0] - d * yaw.cos(), m[1] + d * yaw.sin()];
    g.go_path(&[away(0.0), away(150.0)], 15.0);
    assert_eq!(g.phase(), Some(Phase::Armed), "150 m back");
    g.go_path(&[away(150.0), away(600.0)], 15.0);
    assert_eq!(g.phase(), Some(Phase::Idle), "600 m back");
    assert!(g.shown().is_empty(), "600 m back: {}", g.shown());
    // Turned round, back to the box and over the line: nothing timed.
    g.go_path(&[away(600.0), away(0.0)], 20.0);
    g.climb(&c, -c.lead.at_line, 100.0, 20.0);
    assert_ne!(g.phase(), Some(Phase::Running));
}

/// The game's side on the road: `--at lampare` and the restart key put the car in the
/// start box, its middle, before the start line; the run waits there; a teleport ends a run under
/// way, and the panel says so; off the scene's course (the lot) there is no coast run.
#[test]
fn the_restart_key_and_a_teleport_on_the_road() {
    let Some(_) = road() else { return };
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    assert!(sim.start_names().iter().any(|n| n == "Lampare"));
    sim.place("lampare").expect("--at lampare");
    let mut r = Runs::for_tests();
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    let c = r.coast.clone().expect("the coast course");
    let (k, run) = r.run.as_ref().expect("a run waiting");
    assert_eq!(r.courses[*k].place, Place::Coast);
    assert_eq!(run.phase, Phase::Idle, "the first look");
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    let run = &r.run.as_ref().unwrap().1;
    assert_eq!(run.phase, Phase::Ready, "stopped in the start box");
    let at = |sim: &Sim| {
        let p = sim.car.chassis_pose().translation;
        let road = sim.road.as_ref().unwrap();
        c.locate(&road.terrain, [p.x, p.z]).unwrap()
    };
    let at_xz = |sim: &Sim| {
        let p = sim.car.chassis_pose().translation;
        [p.x, p.z]
    };
    let (m, d) = at(&sim);
    assert!((m + c.lead.at_line).abs() < 1.0, "{m}");
    assert!(d < 0.5, "on the climb's path, at its start: {d}");
    let shown = course_run::readout_text(&r).expect("the panel in the box");
    assert!(shown.contains("start line at Lampare"), "{shown}");
    assert!(shown.contains("D-pad down to start"), "{shown}");
    // Pretend it is under way, then the restart key: a fresh run at the start.
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.teleport([0.0, 0.0], 0.0);
    sim.tick(&Default::default());
    step(&mut r, &mut sim, true);
    assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
    assert!((at(&sim).0 + c.lead.at_line).abs() < 1.0);
    // A run that was started, under way, then the restart key: back in the box, armed
    // again under the same entrant (as on the loop).
    course_run::arm_here(&mut r, &mut sim);
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.tick(&Default::default());
    step(&mut r, &mut sim, true);
    assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Armed);
    assert!(r.courses[0].in_start_box(at_xz(&sim)));
    // Under way, then a teleport along the road: the run starts again from nothing.
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    r.run.as_mut().unwrap().1.phase = Phase::Running;
    sim.place("milianni").unwrap();
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
    // Mid-course, the run ended: the panel says so (`course_run::ENDED_NOTE_S`).
    let shown = course_run::readout_text(&r).unwrap_or_default();
    assert!(shown.contains("RUN ENDED: car moved"), "{shown}");
    // Back to the lot: the lot's courses, no coast run.
    sim.set_scene(SceneId::Lot).unwrap();
    sim.tick(&Default::default());
    step(&mut r, &mut sim, false);
    assert!(r.coast.is_none());
    assert!(r.courses.iter().all(|c| c.place != Place::Coast));
}

#[test]
fn the_fair_run_rules() {
    assert_eq!(coast_verdict(0, false, true, 1300.0, 1302.0), None);
    // More than 3 s of real time lost in all, though under 2 %.
    assert!(coast_verdict(0, false, true, 1300.0, 1305.0)
        .unwrap()
        .contains("SLOWED"));
    assert_eq!(
        coast_verdict(0, false, true, 1300.0, 0.0),
        None,
        "no real time counted"
    );
    assert!(coast_verdict(2, false, true, 1300.0, 1300.0)
        .unwrap()
        .contains("2 SPLITS MISSED"));
    assert!(coast_verdict(0, true, true, 1300.0, 1300.0)
        .unwrap()
        .contains("AUTODRIVE"));
    assert!(coast_verdict(0, false, false, 1300.0, 1300.0)
        .unwrap()
        .contains("SETUP"));
    // The clock at 90 % of real time (frames slower than the catch-up limit).
    assert!(coast_verdict(0, false, true, 1170.0, 1300.0)
        .unwrap()
        .contains("SLOWED"));
}

/// The finish at 110 km/h: observed every physics tick (3 cm apart) and every 0.2 s (a
/// slow frame; the timer is fed once a frame, after the frame's physics): the finish is
/// met once either way, at the same time within the step.
#[test]
fn the_finish_line_at_speed_per_tick_and_per_slow_frame() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let course = road_course::course(&c, &r.terrain);
    let v = 110.0 / 3.6;
    let mut times = Vec::new();
    for dt in [crate::sim::DT, 0.2] {
        let mut run = Run::new(&course);
        // Running, every split passed: put at the last split's far side.
        run.phase = Phase::Running;
        run.step = c.splits.len();
        let ev = feed(
            &mut run,
            &course,
            &drive(&r, c.finish.s + 60.0, c.finish.s - 60.0, v, dt, 0.0),
        );
        let fin: Vec<f64> = ev
            .iter()
            .filter_map(|e| match e {
                Event::Finished { time, .. } => Some(*time),
                _ => None,
            })
            .collect();
        assert_eq!(fin.len(), 1, "dt {dt}: {ev:?}");
        assert_eq!(run.phase, Phase::Done);
        times.push(fin[0]);
    }
    // 60 m at 30.6 m/s, the line crossed inside the step either way.
    assert!((times[0] - 60.0 / v).abs() < 0.05, "{times:?}");
    assert!((times[0] - times[1]).abs() < 0.01, "{times:?}");
}

/// The game's timer along the road (`course_run::step`), the car put along a path of
/// (station, lateral offset) points `dt` apart in sim time.
struct Road<'a> {
    sim: Sim,
    runs: Runs,
    r: &'a RoadScene,
    t: f64,
}

impl<'a> Road<'a> {
    /// At the start box (`--at lampare`), no start pressed.
    fn idle(r: &'a RoadScene) -> Road<'a> {
        let mut sim = Sim::new();
        sim.set_scene(SceneId::TusaCefalu).unwrap();
        sim.place("lampare").unwrap();
        let mut runs = Runs::for_tests();
        sim.tick(&Default::default());
        step(&mut runs, &mut sim, false);
        let t = sim.ticks as f64 * crate::sim::DT;
        Road { sim, runs, r, t }
    }

    /// At the start box, the run armed (as a start answered, `course_run::arm_here`).
    fn armed(r: &'a RoadScene) -> Road<'a> {
        let mut g = Road::idle(r);
        course_run::arm_here(&mut g.runs, &mut g.sim);
        g
    }

    /// The car at station `s`, `d` off the centre line, heading `dir` along the station.
    fn put(&mut self, s: f64, d: f64, dir: f64) {
        let (p, yaw, y) = self.r.terrain.road_point(0, s, d);
        let yaw = if dir < 0.0 {
            yaw + std::f64::consts::PI
        } else {
            yaw
        };
        let rot = m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
            &m7_physics::nalgebra::Vector3::y_axis(),
            yaw,
        );
        self.sim
            .car
            .set_pose(m7_physics::nalgebra::Vector3::new(p[0], y, p[1]), rot);
        self.t += 0.05;
        self.sim.ticks = (self.t / crate::sim::DT).round() as u64;
        step(&mut self.runs, &mut self.sim, false);
    }

    /// From station `a` to `b` at `v` [m/s], `d` off the centre line (-1.8: the westbound
    /// lane).
    fn go(&mut self, a: f64, b: f64, v: f64, d: f64) {
        let dir = if b < a { -1.0 } else { 1.0 };
        let n = ((b - a).abs() / (v * 0.05)).ceil() as usize;
        for i in 0..=n {
            self.put(a + (b - a) * i as f64 / n as f64, d, dir);
        }
    }

    /// The car at (x, z) on the scene's surface, heading along `f` (x, z).
    fn put_xy(&mut self, p: [f64; 2], f: [f64; 2]) {
        use m7_physics::Terrain;
        let y = self.r.terrain.height(p[0], p[1]);
        let rot = m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
            &m7_physics::nalgebra::Vector3::y_axis(),
            (-f[1]).atan2(f[0]),
        );
        self.sim
            .car
            .set_pose(m7_physics::nalgebra::Vector3::new(p[0], y, p[1]), rot);
        self.t += 0.05;
        self.sim.ticks = (self.t / crate::sim::DT).round() as u64;
        step(&mut self.runs, &mut self.sim, false);
    }

    /// Stopped in the start box, at its middle, facing the line.
    fn stand(&mut self, c: &Resolved) {
        let (m, yaw) = road_course::box_middle(&self.r.terrain, c);
        self.put_xy(m, [yaw.cos(), -yaw.sin()]);
    }

    /// Along a path of points (x, z) at `v` [m/s].
    fn go_path(&mut self, pts: &[[f64; 2]], v: f64) {
        for o in along_path(pts, v, 0.05, 0.0) {
            self.put_xy(o.pos, o.fwd);
        }
    }

    /// Along the climb from `a` to `b` along the course [m] (negative in the box), at `v`.
    fn climb(&mut self, c: &Resolved, a: f64, b: f64, v: f64) {
        self.go_path(&lead_part(c, a, b), v);
    }

    /// From the box up the climb and along the route's westbound lane to `m` along the
    /// course, at `v`.
    fn run_to(&mut self, c: &Resolved, m: f64, v: f64) {
        self.climb(c, -c.lead.at_line, c.lead.len, v);
        self.go(c.lead.join, c.station(m), v, -1.8);
    }

    fn phase(&self) -> Option<Phase> {
        self.runs.run.as_ref().map(|r| r.1.phase)
    }

    fn shown(&self) -> String {
        course_run::readout_text(&self.runs).unwrap_or_default()
    }
}

/// The owner's drive (the drive recorder of the run that "did not find the finish line"):
/// every split timed, then 1.1 km before the finish the car left the route on a side road
/// that runs straight on where the route bends, up to 146 m from the route, stopped,
/// turned and came back 30 s later. The run used to end without a word after 10 s off the
/// route, and the finish line was then crossed with no run going. Now the run goes on,
/// the panel says the car is off the route, and the finish is timed.
#[test]
fn a_wrong_turn_near_the_finish_keeps_the_run() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let dir = c.dir;
    let st = |m: f64| c.station(m);
    // (Where the owner turned off: 1.07 km before the finish.)
    let off_at = c.length() - 1_070.0;
    let mut g = Road::armed(&r);
    g.run_to(&c, off_at, 40.0);
    assert_eq!(g.phase(), Some(Phase::Running));
    assert_eq!(g.runs.run.as_ref().unwrap().1.step, c.splits.len());
    assert!(g.shown().contains("FINISH 1.1 km"), "{}", g.shown());
    // Out to 146 m from the route over 8 s, 25 s there, back in 8 s.
    let s0 = st(off_at);
    for k in 0..=160 {
        g.put(s0, -1.8 - 144.0 * k as f64 / 160.0, dir);
    }
    assert!(g.shown().contains("OFF THE ROUTE"), "{}", g.shown());
    for _ in 0..500 {
        g.put(s0, -146.0, -dir);
    }
    assert_eq!(g.phase(), Some(Phase::Running), "35 s off the route");
    for k in 0..=160 {
        g.put(s0, -146.0 + 144.2 * k as f64 / 160.0, -dir);
    }
    assert!(!g.shown().contains("OFF THE ROUTE"), "{}", g.shown());
    g.go(s0, c.finish.s + dir * 50.0, 30.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    assert!(g.shown().contains("FINISH"), "{}", g.shown());
}

/// Across the start line, back over it and across again: the clock keeps the first
/// crossing. A stop and a turn short of the finish, 150 m back east over the last split's
/// line and west again: nothing counts twice, the finish is timed.
#[test]
fn rolling_back_over_lines_and_turning_round_before_the_finish() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let st = |m: f64| c.station(m);
    let mut g = Road::armed(&r);
    g.climb(&c, -c.lead.at_line, 10.0, 10.0);
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    assert_eq!(g.phase(), Some(Phase::Running));
    g.climb(&c, 10.0, -10.0, 3.0);
    g.climb(&c, -10.0, c.lead.len, 10.0);
    assert_eq!(g.runs.run.as_ref().unwrap().1.t0, t0, "the first crossing");
    let last = c.splits.last().unwrap().m;
    g.go(c.lead.join, st(last + 100.0), 45.0, -1.8);
    assert_eq!(g.runs.run.as_ref().unwrap().1.step, c.splits.len());
    // Turned round: 150 m east (over the last split's line backwards), then west again.
    g.go(st(last + 100.0), st(last - 50.0), 12.0, 1.8);
    g.go(st(last - 50.0), st(c.length() + 40.0), 30.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    let n = g
        .runs
        .run
        .as_ref()
        .unwrap()
        .1
        .result
        .expect("a finish time");
    assert!(n.0 > 0.0);
}

/// The reset key in the middle of the run: the car put down in its lane, stopped; the
/// clock goes on and the finish is timed. A teleport, the back-to-start key or a new car
/// ends a run under way, and the panel says so and how to start again.
#[test]
fn a_reset_keeps_the_clock_and_a_teleport_ends_the_run_with_a_word() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let st = |m: f64| c.station(m);
    let mut g = Road::armed(&r);
    g.run_to(&c, 5_000.0, 40.0);
    let t0 = g.runs.run.as_ref().unwrap().1.t0;
    g.put(st(5_000.0), -7.0, -c.dir); // spun round, off the lane
    g.sim.reset_in_place();
    // (The reset's own pose, one tick on.)
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert_eq!(g.phase(), Some(Phase::Running), "{}", g.shown());
    assert_eq!(g.runs.run.as_ref().unwrap().1.t0, t0);
    let a = g.runs.along.unwrap();
    assert!((a - 5_000.0).abs() < course_run::RESET_ALONG, "{a}");
    g.put(st(5_000.0), -1.8, c.dir);
    assert_eq!(g.phase(), Some(Phase::Running), "{}", g.shown());
    g.go(st(5_000.0), st(c.length() + 30.0), 45.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    // A new run, then the car moved along the road: ended, and said.
    let mut g = Road::armed(&r);
    g.run_to(&c, 2_000.0, 40.0);
    assert_eq!(g.phase(), Some(Phase::Running));
    g.sim.place("milianni").unwrap();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert_eq!(g.phase(), Some(Phase::Idle));
    let shown = g.shown();
    assert!(shown.contains("RUN ENDED: car moved"), "{shown}");
    assert!(shown.contains("D-pad up: back to the start box"), "{shown}");
    // The back-to-start key under way.
    let mut g = Road::armed(&r);
    g.run_to(&c, 800.0, 30.0);
    g.sim.reset_to_start();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(
        g.shown().contains("RUN ENDED: car put back at the start"),
        "{}",
        g.shown()
    );
    // A new car under way, as the player changes it (O, the drawer, the touch menu): in
    // place. The car stays where it stood, the run ends with a word, the hints come in.
    let mut g = Road::armed(&r);
    g.run_to(&c, 800.0, 30.0);
    assert!(!g.sim.hint_cones.is_empty(), "the hints are out under way");
    let before = g.sim.car.chassis_pose().translation;
    g.sim.change_car_in_place(crate::cars::CarKind::CityCar);
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    let t = g.sim.car.chassis_pose().translation;
    assert!(
        (t.x - before.x).hypot(t.z - before.z) < 0.05,
        "in place: moved {:.2} m",
        (t.x - before.x).hypot(t.z - before.z)
    );
    assert_ne!(g.phase(), Some(Phase::Running));
    let shown = g.shown();
    assert!(shown.contains("RUN ENDED: car changed"), "{shown}");
    assert!(shown.contains("D-pad up: back to the start box"), "{shown}");
    assert!(g.sim.hint_cones.is_empty(), "the hints taken in");
    // The same through the tools' path (`set_car`, which also goes back to the start).
    let mut g = Road::armed(&r);
    g.run_to(&c, 800.0, 30.0);
    g.sim.set_car(crate::cars::CarKind::CityCar);
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(
        g.shown().contains("RUN ENDED: car changed"),
        "{}",
        g.shown()
    );
    assert!(g.sim.hint_cones.is_empty(), "the hints taken in");
    // Nothing ends a run that is not going: no word.
    let mut g = Road::armed(&r);
    g.sim.place("milianni").unwrap();
    g.t += 0.05;
    g.sim.ticks = (g.t / crate::sim::DT).round() as u64;
    step(&mut g.runs, &mut g.sim, false);
    assert!(g.shown().is_empty(), "{}", g.shown());
}

/// The resets the coast run goes on across: only resets in place, no new car or scene.
#[test]
fn which_moves_are_resets_in_place() {
    assert!(course_run::coast_reset(1, 1, false));
    assert!(!course_run::coast_reset(0, 0, false));
    assert!(!course_run::coast_reset(2, 1, false), "a teleport besides");
    assert!(!course_run::coast_reset(1, 1, true), "a new car");
}

/// A drive recorder file (`telemetry.csv`, `M7_TRACE`) through the game's timer: what the
/// run did and when, each line counted, how far off the route the car went (a tool for a
/// run that "did not find" a line; prints, asserts nothing).
#[test]
#[ignore]
fn replay_a_drive_recording() {
    let Some(_) = road() else { return };
    let Ok(path) = std::env::var("M7_TRACE") else {
        eprintln!("M7_TRACE not set: nothing to replay");
        return;
    };
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let ix = |k: &str| head.iter().position(|h| *h == k).unwrap();
    let (it, ixx, iy, iz) = (ix("t"), ix("x"), ix("y"), ix("z"));
    let mut yaw = 0.0;
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    let mut r = Runs::for_tests();
    let mut last: Option<[f64; 2]> = None;
    let mut shown_last = String::new();
    for l in lines {
        let f: Vec<&str> = l.split(',').collect();
        let Some(g) = (|| -> Option<[f64; 4]> {
            let g = |i: usize| f.get(i)?.parse::<f64>().ok();
            Some([g(it)?, g(ixx)?, g(iy)?, g(iz)?])
        })() else {
            continue;
        };
        let [t, x, y, z] = g;
        // (The recorder's velocity is in the car's axes: the heading from the path.)
        if let Some(p) = last.filter(|p| (p[0] - x).hypot(p[1] - z) > 0.05) {
            yaw = (-(z - p[1])).atan2(x - p[0]);
        }
        if last.is_some_and(|p| (p[0] - x).hypot(p[1] - z) > 5.0) {
            // (The recorder does not say which key moved the car: taken as a reset.)
            sim.resets += 1;
            sim.resets_in_place += 1;
            println!("t {t:8.2}  the car moved {:.0} m at once", {
                let p = last.unwrap();
                (p[0] - x).hypot(p[1] - z)
            });
        }
        last = Some([x, z]);
        let rot = m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
            &m7_physics::nalgebra::Vector3::y_axis(),
            yaw,
        );
        sim.car
            .set_pose(m7_physics::nalgebra::Vector3::new(x, y, z), rot);
        sim.ticks = (t / crate::sim::DT).round() as u64;
        step(&mut r, &mut sim, false);
        // The panel's lines but the running clock, printed when they change other than
        // in their figures.
        let shown = course_run::readout_text(&r)
            .map(|s| s.lines().skip(1).collect::<Vec<_>>().join(" | "))
            .unwrap_or_default();
        let key: String = shown.chars().filter(|c| !c.is_ascii_digit()).collect();
        if key != shown_last {
            println!(
                "t {t:8.2}  km {:6.2}  {shown}",
                r.along.unwrap_or(0.0) / 1000.0
            );
            shown_last = key;
        }
    }
}

/// The route hints: the side roads meeting the route between the start and the finish
/// are found from the scene's roads, each with a row of cones across it, none of them on
/// the route's own formation; the street the owner took by mistake 1.1 km before the
/// finish (Via Giovanni Meli, straight on where the route bends) is among them.
#[test]
fn route_hints_close_the_side_roads() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let t = &r.terrain;
    let cones: usize = c.mouths.iter().map(|m| m.cones.len()).sum();
    println!(
        "{} side roads meet the route, {} cones, {} ends beside the route",
        c.mouths.len(),
        cones,
        c.beside
    );
    for m in &c.mouths {
        println!(
            "  km {:6.2}  {:2} cones  {} ({})",
            m.m / 1000.0,
            m.cones.len(),
            m.name,
            m.road
        );
    }
    assert!(c.mouths.len() > 20, "{}", c.mouths.len());
    for m in &c.mouths {
        assert!((0.0..=c.length()).contains(&m.m));
        for p in &m.cones {
            let (s, d, _) = t.nearest_on(0, p[0], p[1]).unwrap();
            let smp = &t.samples(0)[s.round() as usize];
            let k = (d > 0.0) as usize;
            assert!(
                d.abs() > smp.hw[k] + smp.verge + smp.kerb[k],
                "{} at km {:.2}: a cone on the route",
                m.name,
                m.m / 1000.0
            );
        }
        // Across: neighbours at most the gap apart, or the gap's middle closed by a cone
        // of another row (one left out there as a twin of it).
        let all: Vec<[f64; 2]> = c.mouths.iter().flat_map(|m| m.cones.clone()).collect();
        for w in m.cones.windows(2) {
            let gap = (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]);
            let mid = [0.5 * (w[0][0] + w[1][0]), 0.5 * (w[0][1] + w[1][1])];
            let closed = all
                .iter()
                .any(|o| (o[0] - mid[0]).hypot(o[1] - mid[1]) < road_course::CONE_GAP);
            assert!(
                gap <= road_course::CONE_GAP + 1e-6 || closed,
                "{} at km {:.2}: a gap of {gap:.1} m",
                m.name,
                m.m / 1000.0
            );
        }
    }
    assert!(
        c.mouths
            .iter()
            // (0.92 to 1.22 km before the finish.)
            .any(|m| m.name == "Via Giovanni Meli"
                && (c.length() - 1_220.0..c.length() - 920.0).contains(&m.m)),
        "the wrong turn near the finish"
    );
}

/// The hint cones are out only while a run's clock is going: put out at the start line,
/// taken in at the finish, and taken in when a run ends on the way.
#[test]
fn hint_cones_only_while_the_clock_goes() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let n: usize = c.mouths.iter().map(|m| m.cones.len()).sum();
    let st = |m: f64| c.station(m);
    let mut g = Road::armed(&r);
    assert!(g.sim.hint_cones.is_empty());
    g.climb(&c, -c.lead.at_line, 50.0, 20.0);
    assert_eq!(g.sim.hint_cones.len(), n);
    g.climb(&c, 50.0, c.lead.len, 45.0);
    g.go(c.lead.join, st(c.length() + 30.0), 45.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done));
    assert!(g.sim.hint_cones.is_empty(), "taken in at the finish");
    let mut g = Road::armed(&r);
    g.climb(&c, -c.lead.at_line, 50.0, 20.0);
    assert_eq!(g.sim.hint_cones.len(), n);
    g.sim.place("milianni").unwrap();
    g.put(st(4_700.0), -1.8, c.dir);
    assert!(g.sim.hint_cones.is_empty(), "taken in when the run ends");
}

/// A hint cone is a real cone on the road too: the car, rolling at 40 km/h out of the
/// start box into one standing 12 m ahead at the ground's own height (the forecourt, some
/// 3 m above the sea), knocks it away, and it is not held by the lot's walls kilometres
/// off.
#[test]
fn a_hint_cone_on_the_road_is_hit() {
    if road().is_none() {
        return;
    }
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).unwrap();
    sim.place("lampare").unwrap();
    for _ in 0..300 {
        sim.tick(&Default::default());
    }
    sim.car.set_motion(
        m7_physics::nalgebra::Vector3::new(40.0 / 3.6, 0.0, 0.0),
        m7_physics::nalgebra::Vector3::zeros(),
    );
    // 12 m straight ahead of the car, in its lane.
    let pose = sim.car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let p = [
        pose.translation.x + 12.0 * f.x,
        pose.translation.z + 12.0 * f.z,
    ];
    sim.put_out_hint_cones(&[p]);
    let y0 = sim.hint_cones[0].x.y;
    let ground = sim
        .road
        .as_ref()
        .unwrap()
        .terrain
        .height_at_bare(p[0], p[1]);
    assert!(
        ground > 2.0 && (y0 - ground).abs() < 0.5,
        "a cone on the scene's ground ({ground:.2}), above the lot's: {y0}"
    );
    let mut closest = f64::MAX;
    for _ in 0..4000 {
        sim.tick(&Default::default());
        let q = sim.car.chassis_pose().translation;
        let k = &sim.hint_cones[0].x;
        closest = closest.min((q.x - k.x).hypot(q.z - k.z));
    }
    let cone = &sim.hint_cones[0];
    eprintln!("closest {closest:.2} m, the cone knocked to {:?}", cone.x);
    assert!(cone.hit, "the car met the cone");
    let moved = (cone.x.x - p[0]).hypot(cone.x.z - p[1]);
    assert!(
        (0.5..200.0).contains(&moved),
        "knocked {moved:.1} m, not to the lot's edge"
    );
}

/// Going round a split on the coast road costs no penalty seconds (the coast road has
/// none: a split missed makes the run no record, `coast_verdict`): the clock goes on
/// without a 10 s jump when the next split's line is crossed first, and after the
/// finish the readout's clock is the FINISH line's time.
#[test]
fn going_round_a_split_adds_no_seconds_to_the_coast_clock() {
    let Some(r) = road() else { return };
    let c = resolved(&r);
    let dir = c.dir;
    let st = |m: f64| c.station(m);
    let (m1, m2) = (c.splits[0].m, c.splits[1].m);
    let mut g = Road::armed(&r);
    g.run_to(&c, m1 - 100.0, 40.0);
    // Out to 40 m beside the road, past the first split's line, and back.
    for k in 0..=40 {
        g.put(st(m1 - 100.0), -1.8 - 38.2 * k as f64 / 40.0, dir);
    }
    g.go(st(m1 - 100.0), st(m1 + 100.0), 40.0, -40.0);
    for k in 0..=40 {
        g.put(st(m1 + 100.0), -40.0 + 38.2 * k as f64 / 40.0, dir);
    }
    g.go(st(m1 + 100.0), st(m2 + 50.0), 40.0, -1.8);
    {
        let run = &g.runs.run.as_ref().unwrap().1;
        assert_eq!((run.phase, run.step), (Phase::Running, 2), "{}", g.shown());
        assert_eq!(run.total(), run.clock(), "no penalty seconds");
    }
    g.go(st(m2 + 50.0), st(c.finish.m + 30.0), 40.0, -1.8);
    assert_eq!(g.phase(), Some(Phase::Done), "{}", g.shown());
    let shown = g.shown();
    let clock = crate::courses::clock_text(g.runs.run.as_ref().unwrap().1.clock());
    assert!(shown.lines().next().unwrap().contains(&clock), "{shown}");
    assert!(shown.contains(&format!("FINISH {clock}")), "{shown}");
    assert!(shown.contains("1 SPLIT MISSED"), "{shown}");
}
