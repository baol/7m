//! Guard-rail hits with every car: on flat ground (also with the rail standing lower than
//! the car's ground, as on a road falling towards its rail) and on the stretch of
//! tusa-cefalu where the owner went through a rail in the cup hatchback (s 21300-21960,
//! skipped when the scene is not baked). A side hit is taken by the body's side, never by
//! its floor resting on the beam, and the car stays on the road side of the rail.

use crate::cars::CarKind;
use crate::layout::{Layout, Obstacle, ObstacleGrid, ObstacleKind, Shape, RAIL_BEAM};
use crate::scene::SceneId;
use crate::shaping::RawInput;
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, Composite};
use std::sync::Arc;

const KINDS: [CarKind; 4] = [
    CarKind::Roadster,
    CarKind::Hatchback4x4,
    CarKind::CityCar,
    CarKind::CupHatchback,
];

fn none() -> RawInput {
    RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    }
}

/// The car of `kind` in neutral, on the sim's terrain.
fn car_of(sim: &mut Sim, kind: CarKind) {
    sim.set_car(kind);
    let mut p = sim.car.params().clone();
    p.start_gear = 0;
    sim.car = Car::new(p);
    sim.car.set_terrain(sim.terrain.clone());
}

/// What a hit did.
#[derive(Debug, Default)]
struct Hit {
    impact_kmh: f64,
    /// Lateral kinetic energy towards the rail at the first contact [kJ].
    lateral_kj: f64,
    /// Largest force on the body's floor (the body resting on the beam) [kN].
    floor_kn: f64,
    /// Largest distance of the CG past the rail line, and where it ends [m].
    cg_past: f64,
    end_past: f64,
    /// Speed away from the road side at the end [km/h] (positive: going on through).
    end_out_kmh: f64,
    final_kmh: f64,
    rail_m: f64,
    faults: u32,
}

/// Run until 0.6 s after the contact or `secs`; `past(x, z)` is the signed distance past
/// the rail line and `out` the unit ground direction away from the road.
fn run(sim: &mut Sim, secs: f64, past: impl Fn([f64; 2]) -> f64, out: [f64; 2]) -> Hit {
    let mut h = Hit {
        cg_past: f64::NEG_INFINITY,
        ..Default::default()
    };
    sim.stats = Default::default();
    let mass = sim.car.info().total_mass;
    let (mut first, mut last) = (None, 0);
    for i in 0..(secs / DT) as usize {
        sim.tick(&none());
        let v = sim.car.velocity();
        if sim.stats.active > 0 {
            if first.is_none() {
                first = Some(i);
                h.impact_kmh = v.norm() * 3.6;
                let vl = v.x * out[0] + v.z * out[1];
                h.lateral_kj = 0.5 * mass * vl * vl / 1e3;
            }
            if sim.stats.force > 500.0 {
                last = i;
            }
        }
        for c in sim.contacts_debug() {
            if c.piece == 0 && c.face == 5 {
                h.floor_kn = h.floor_kn.max(c.force.norm() / 1e3);
            }
        }
        let cg = sim.car.cg_position();
        h.cg_past = h.cg_past.max(past([cg.x, cg.z]));
        if sim.faults > 0 || (first.is_some() && i > last + 600) {
            break;
        }
    }
    let (cg, v) = (sim.car.cg_position(), sim.car.velocity());
    h.end_past = past([cg.x, cg.z]);
    h.end_out_kmh = (v.x * out[0] + v.z * out[1]) * 3.6;
    h.final_kmh = v.x.hypot(v.z) * 3.6;
    h.rail_m = sim.contact_state.max_rail_deflection();
    h.faults = sim.faults;
    assert!(first.is_some(), "never touched the rail");
    h
}

fn show(name: &str, h: &Hit) {
    eprintln!(
        "{name}: hit {:.0} km/h, lateral {:.0} kJ | floor on the beam {:.0} kN | CG past the rail line at most {:+.2} m, at the end {:+.2} m going out at {:+.1} km/h | final {:.0} km/h | rail {:.2} m",
        h.impact_kmh, h.lateral_kj, h.floor_kn, h.cg_past, h.end_past, h.end_out_kmh, h.final_kmh, h.rail_m
    );
}

/// A straight rail of 1 m pieces along X at z = 0 on flat ground, its base `base` m above
/// the car's ground; the car from z < 0 at `kmh`, heading `angle` degrees into it.
fn flat(kind: CarKind, kmh: f64, angle: f64, base: f64) -> Hit {
    let obstacles: Vec<Obstacle> = (0..300)
        .map(|k| Obstacle {
            shape: Shape::Segment {
                a: [-150.0 + k as f64, 0.0],
                b: [-149.0 + k as f64, 0.0],
                r: 0.12,
                y: [RAIL_BEAM[0] + base, RAIL_BEAM[1] + base],
            },
            kind: ObstacleKind::Rail,
        })
        .collect();
    let mut sim = Sim::new();
    sim.layout = Layout {
        grid: Some(ObstacleGrid::build(&obstacles)),
        obstacles,
        ..Default::default()
    };
    sim.terrain = Arc::new(Composite::new(0.0, &[]));
    sim.cones.clear();
    car_of(&mut sim, kind);
    let a = angle.to_radians();
    let (x0, x1, z0, z1, _) = kind.shape().pieces[0];
    let reach = [(x0, z0), (x0, z1), (x1, z0), (x1, z1)]
        .iter()
        .map(|&(x, z)| x * a.sin() + z * a.cos())
        .fold(f64::NEG_INFINITY, f64::max);
    sim.teleport([0.0, -(0.12 + reach + 0.3)], -a);
    sim.car
        .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
    run(&mut sim, 3.0, |p| p[1], [0.0, 1.0])
}

fn check(name: &str, h: &Hit) {
    show(name, h);
    assert_eq!(h.faults, 0, "{name}: physics fault");
    assert!(h.floor_kn == 0.0, "{name}: the body rode on the beam");
    assert!(
        h.cg_past < 0.5,
        "{name}: CG {:.2} m past the rail",
        h.cg_past
    );
    assert!(
        h.end_past < 0.0 && h.end_out_kmh < 2.0,
        "{name}: went through the rail"
    );
}

/// Every car at 100 and 130 km/h, 20 degrees, and at 25 degrees into a rail standing
/// 0.15 m lower than the car's ground (the low side of a road with 3-5 % crossfall seen
/// from the middle of the lane). The body's centre is then above the top of the beam for
/// the tall cars: the hit must still be taken by the body's side.
#[test]
fn rail_side_hits_every_car_and_a_lower_rail() {
    for kind in KINDS {
        for (kmh, angle, base) in [
            (100.0, 20.0, 0.0),
            (130.0, 20.0, 0.0),
            (100.0, 25.0, -0.15),
            (130.0, 25.0, -0.15),
        ] {
            let h = flat(kind, kmh, angle, base);
            check(
                &format!("{kind:?} {kmh} km/h {angle} deg, rail base {base:+.2} m"),
                &h,
            );
        }
    }
}

/// The cup hatchback into the rails of s 21300-21960 (all on the left of the road, west
/// of the 4.9 m lane edge, on a road with up to 6 % crossfall), heading west at 100 and
/// 130 km/h, 15-25 degrees to the rail: redirected along it each time.
#[test]
fn rail_owner_stretch_s21300_to_21960() {
    let mut sim = Sim::new();
    if let Err(e) = sim.set_scene(SceneId::TusaCefalu) {
        eprintln!("tusa-cefalu not baked: skipped ({e})");
        return;
    }
    let road = sim.road.clone().unwrap();
    let t = &road.terrain;
    let near_s = |p: &[f64; 3]| t.nearest_on(0, p[0], p[2]).map(|x| (x.0, x.1));
    for s_hit in [21350.0, 21430.0, 21720.0, 21800.0, 21900.0, 21940.0] {
        // The rail vertex nearest the station on the left of the road, its direction
        // (with s) and the normal towards the road.
        let (l, k) = road
            .scene
            .rails
            .iter()
            .flat_map(|l| (0..l.pts.len()).map(move |k| (l, k)))
            .filter(|(l, k)| near_s(&l.pts[*k]).is_some_and(|(_, d)| (-7.0..-3.0).contains(&d)))
            .min_by(|x, y| {
                let sx = near_s(&x.0.pts[x.1]).unwrap().0;
                let sy = near_s(&y.0.pts[y.1]).unwrap().0;
                (sx - s_hit).abs().total_cmp(&(sy - s_hit).abs())
            })
            .expect("a rail on the stretch");
        let (k0, k1) = (k.saturating_sub(1), (k + 1).min(l.pts.len() - 1));
        let p = [l.pts[k][0], l.pts[k][2]];
        let mut u = [l.pts[k1][0] - l.pts[k0][0], l.pts[k1][2] - l.pts[k0][2]];
        let ul = u[0].hypot(u[1]);
        u = [u[0] / ul, u[1] / ul];
        if near_s(&l.pts[k1]).unwrap().0 < near_s(&l.pts[k0]).unwrap().0 {
            u = [-u[0], -u[1]];
        }
        // Left of the road: the road is to the right of the rail's direction with s.
        let n = [-u[1], u[0]];
        for (kmh, angle) in [
            (100.0, 15.0),
            (100.0, 20.0),
            (100.0, 25.0),
            (130.0, 15.0),
            (130.0, 20.0),
        ] {
            car_of(&mut sim, CarKind::CupHatchback);
            let a = f64::to_radians(angle);
            let h = [
                -u[0] * a.cos() - n[0] * a.sin(),
                -u[1] * a.cos() - n[1] * a.sin(),
            ];
            let back = 2.6 / a.sin();
            sim.teleport(
                [p[0] - h[0] * back, p[1] - h[1] * back],
                (-h[1]).atan2(h[0]),
            );
            // Settle on the road first (the teleport drops the car from 0.12 m).
            for _ in 0..1500 {
                sim.tick(&none());
            }
            sim.contact_state = Default::default();
            sim.car
                .set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
            let r = run(
                &mut sim,
                4.0,
                |q| -((q[0] - p[0]) * n[0] + (q[1] - p[1]) * n[1]),
                [-n[0], -n[1]],
            );
            let name = format!("cup hatchback, s {s_hit} {kmh} km/h {angle} deg");
            show(&name, &r);
            assert_eq!(r.faults, 0, "{name}: physics fault");
            assert!(r.floor_kn == 0.0, "{name}: the body rode on the beam");
            // On the road side of the rail at the end (the rail curves: measured by the
            // road's own lateral offset d against that of the rail point nearest the car).
            let cg = sim.car.cg_position();
            let (_, d, _) = t.nearest_on(0, cg.x, cg.z).unwrap();
            let q = l
                .pts
                .iter()
                .min_by(|a, b| {
                    let da = (a[0] - cg.x).hypot(a[2] - cg.z);
                    let db = (b[0] - cg.x).hypot(b[2] - cg.z);
                    da.total_cmp(&db)
                })
                .unwrap();
            let d_rail = near_s(q).unwrap().1;
            assert!(
                d > d_rail,
                "{name}: ended at d {d:.2} m, past the rail (d {d_rail:.2} m)"
            );
        }
    }
}
