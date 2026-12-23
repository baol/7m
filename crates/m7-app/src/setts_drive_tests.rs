//! The cars on the setts: what a stone street does to the wheel loads and to the steering
//! rack, beside asphalt, with the game's simulation on the baked coast road scene (skipped
//! without it).

use crate::cars::CarKind;
use crate::controls::shaping::RawInput;
use crate::scene::{self, SceneId};
use crate::sim::Sim;
use m7_physics::nalgebra::Vector3;
use m7_scene::SceneTerrain;
use std::sync::Arc;

/// The run-in before the measured stretch and the stretch [m]; the speed [km/h].
const RUN_IN: f64 = 40.0;
const STRETCH: f64 = 100.0;
const KMH: f64 = 30.0;

/// The straightest `RUN_IN + STRETCH + 20` m of road outside junctions, bridges and
/// tunnels, laid in stone or not: (road, first station, the sum of its heading changes
/// [rad]). `main_road`: on road 0 only.
fn straightest(t: &SceneTerrain, stone: bool, main_road: bool) -> Option<(usize, f64, f64)> {
    use m7_scene::format::surf;
    let need = (RUN_IN + STRETCH + 20.0) as usize;
    let mut best: Option<(usize, f64, f64)> = None;
    for ri in 0..if main_road { 1 } else { t.road_count() } {
        let ss = t.samples(ri);
        if ss.len() < need + 60 {
            continue;
        }
        // (clear of the road's ends and their barriers)
        let mut i = 30;
        while i + need + 30 < ss.len() {
            let run = &ss[i..i + need];
            let fits = run.iter().all(|q| {
                (q.surf == surf::STONE) == stone
                    && (stone || q.surf == surf::ASPHALT)
                    && t.patch_sdf(q.p[0], q.p[1]).is_none()
                    && !t.gaps(ri).iter().any(|g| q.s >= g.s[0] - 5.0 && q.s <= g.s[1] + 5.0)
            });
            if fits {
                let turn: f64 = run
                    .windows(2)
                    .map(|w| {
                        let d = t.road_point(ri, w[1].s, 0.0).1 - t.road_point(ri, w[0].s, 0.0).1;
                        ((d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).abs()
                    })
                    .sum();
                if best.is_none_or(|b| turn < b.2) {
                    best = Some((ri, run[0].s, turn));
                }
            }
            i += 10;
        }
    }
    best
}

/// What a drive measured over the stretch: the standard deviations of the front left
/// wheel's load [N] and of the rack torque at the steering column [N m], the mean speed
/// [km/h], the largest distance from the centre line [m].
#[derive(Debug, Clone, Copy)]
struct Felt {
    load_sd: f64,
    rack_sd: f64,
    kmh: f64,
    off: f64,
}

/// `kind` driven along the centre line of road `ri` from station `s0` at `KMH` (pure
/// pursuit, as `--autodrive`): the run-in, then the stretch measured at every physics tick.
fn drive(t: &Arc<SceneTerrain>, kind: CarKind, ri: usize, s0: f64) -> Felt {
    let mut sim = Sim::new();
    if kind == CarKind::Roadster {
        // (its road setup, as the village drives)
        sim.cars[0].car = m7_physics::Car::new(crate::road_eval::road_setup());
    } else {
        sim.set_car(0, kind);
    }
    sim.terrain = t.clone();
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    let (a, _, _) = t.road_point(ri, s0, 0.0);
    let (b, _, _) = t.road_point(ri, s0 + 2.0, 0.0);
    sim.teleport_level(0, a, -(b[1] - a[1]).atan2(b[0] - a[0]), t.design_y(ri, s0, 0.0));
    let hold = RawInput { brake: 1.0, direct_pedals: true, direct_steer: true, ..Default::default() };
    for _ in 0..400 {
        sim.tick(&hold);
    }
    let faults0 = sim.cars[0].faults;
    let (mut load, mut rack, mut speed) = (Vec::new(), Vec::new(), Vec::new());
    let (mut off, mut last_shift) = (0.0f64, 0u64);
    for tick in 0u64..60_000 {
        let tl = *sim.cars[0].car.telemetry();
        let cg = sim.cars[0].car.cg_position();
        let f = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
        let (s, _, _) = t.nearest_on(ri, cg.x, cg.z).expect("the car is by its road");
        if s >= s0 + RUN_IN + STRETCH {
            break;
        }
        let v = tl.speed;
        let look = (0.9 * v).max(7.0);
        let (tp, _, _) = t.road_point(ri, s + look, 0.0);
        let fl = f.x.hypot(f.z).max(1e-9);
        let fh = [f.x / fl, f.z / fl];
        let rel = [tp[0] - cg.x, tp[1] - cg.z];
        let alpha = (rel[0] * -fh[1] + rel[1] * fh[0]).atan2(rel[0] * fh[0] + rel[1] * fh[1]);
        let delta = (2.0 * sim.cars[0].car.params().wheelbase * alpha.sin() / look).atan();
        let full = match sim.cars[0].kind.def().autodrive_full_lock {
            Some(f) => f(sim.cars[0].car.params()),
            None => sim.cars[0].car.info().full_lock_deg.abs().to_radians(),
        };
        let e = KMH / 3.6 - v;
        let raw = RawInput {
            steer: (delta / full).clamp(-1.0, 1.0),
            throttle: (0.2 + 0.25 * e).clamp(0.0, 1.0),
            brake: (-0.25 * e - 0.2).clamp(0.0, 1.0),
            direct_pedals: true,
            direct_steer: true,
            ..Default::default()
        };
        if tick >= last_shift + 1000 || tick == 0 {
            let up_rpm = 5500f64.min(sim.cars[0].car.params().engine.limiter_rpm - 500.0);
            let top = sim.cars[0].car.params().driveline.ratios.len() as i32;
            let shift = if tl.gear <= 0 || (tl.rpm > up_rpm && tl.gear < top) {
                Some(true)
            } else if tl.rpm < 1800.0 && tl.gear > 1 {
                Some(false)
            } else {
                None
            };
            if let Some(up) = shift {
                sim.cars[0].queue_shift(up);
                last_shift = tick;
            }
        }
        sim.tick(&raw);
        if s >= s0 + RUN_IN {
            load.push(tl.wheels[0].fz);
            rack.push(tl.rack_torque);
            speed.push(v);
            let (p, _, _) = t.road_point(ri, s, 0.0);
            off = off.max((cg.x - p[0]).hypot(cg.z - p[1]));
        }
    }
    assert_eq!(sim.cars[0].faults, faults0, "{kind:?}: a physics fault on road {ri}");
    assert!(load.len() > 5_000, "{kind:?} on road {ri}: {} ticks measured", load.len());
    let sd = |x: &[f64]| {
        let m = x.iter().sum::<f64>() / x.len() as f64;
        (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    };
    Felt { load_sd: sd(&load), rack_sd: sd(&rack), kmh: 3.6 * speed.iter().sum::<f64>() / speed.len() as f64, off }
}

/// The roadster and the city car at 30 km/h over 100 m of a stone street and of the main
/// road's asphalt: on the setts the wheel load and the rack torque vary more. The figures
/// are printed (`-- --nocapture`) and stand in `docs/design.md`; the bands are regression
/// bands round them.
#[test]
fn setts_load_and_rack_variation() {
    let Ok(road) = scene::road(SceneId::TusaCefalu) else {
        eprintln!("*** SKIPPED setts_load_and_rack_variation: tusa-cefalu scene not baked ***");
        return;
    };
    // (a terrain of this test's own: its roughness is nobody else's to switch)
    let t = Arc::new(SceneTerrain::new(&road.scene));
    let stone = straightest(&t, true, false).expect("a stone street 160 m long between junctions");
    let asphalt = straightest(&t, false, true).expect("160 m of the main road's asphalt");
    println!(
        "stone: {} from s {:.0} (turning {:.2} rad in all); asphalt: {} from s {:.0} ({:.2} rad)",
        road.scene.roads[stone.0].name, stone.1, stone.2, road.scene.roads[asphalt.0].name, asphalt.1, asphalt.2
    );
    for kind in [CarKind::Roadster, CarKind::CityCar] {
        let (on_stone, on_asphalt) = (drive(&t, kind, stone.0, stone.1), drive(&t, kind, asphalt.0, asphalt.1));
        println!(
            "{kind:?} at {KMH} km/h over {STRETCH} m: wheel load sd {:.0} N on setts, {:.0} N on asphalt; rack torque sd {:.2} N m on setts, {:.2} N m on asphalt (speeds {:.1} and {:.1} km/h, off the centre line by at most {:.2} and {:.2} m)",
            on_stone.load_sd, on_asphalt.load_sd, on_stone.rack_sd, on_asphalt.rack_sd, on_stone.kmh, on_asphalt.kmh, on_stone.off, on_asphalt.off
        );
        for f in [on_stone, on_asphalt] {
            assert!((f.kmh - KMH).abs() < 3.0 && f.off < 1.0, "{kind:?}: {f:?}");
        }
        assert!(on_stone.load_sd > on_asphalt.load_sd, "{kind:?}: {on_stone:?} {on_asphalt:?}");
        assert!(on_stone.rack_sd > on_asphalt.rack_sd, "{kind:?}: {on_stone:?} {on_asphalt:?}");
        // Regression bands, a third either side of what was measured on scene pack 6
        // (2026-12-22; Via Carlo Ortolani di Bordonaro from s 30, the SS113 from s 14070):
        // roadster 222 N and 0.44 N m on setts, 64 N and 0.14 N m on asphalt; city car
        // 126 N and 0.10 N m on setts, 53 N and 0.04 N m on asphalt.
        let want = match kind {
            CarKind::Roadster => [222.0, 0.44, 64.0, 0.14],
            _ => [126.0, 0.10, 53.0, 0.04],
        };
        for (got, want) in [on_stone.load_sd, on_stone.rack_sd, on_asphalt.load_sd, on_asphalt.rack_sd].into_iter().zip(want) {
            assert!(got > want / 1.5 && got < want * 1.5, "{kind:?}: {got} against {want} ({on_stone:?} {on_asphalt:?})");
        }
    }
}
