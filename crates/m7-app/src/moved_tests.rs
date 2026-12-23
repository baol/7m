//! A guard rail far from where it was built is met there, and what the moved faces cost: a
//! reading, a push, a step (`moved_faces_cost`, a measurement: it asserts nothing).

use crate::cars::CarKind;
use crate::shaping::RawInput;
use crate::sim::{Sim, DT};
use crate::test_ground;
use m7_physics::nalgebra::Vector3;
use m7_scene::one_world::Push;
use m7_scene::SceneTerrain;
use std::hint::black_box;
use std::time::Instant;

fn push(t: &SceneTerrain, to: &[Push]) {
    t.push(to);
}

fn coasting() -> RawInput {
    RawInput {
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    }
}

/// Rail `line` pushed to `peak` at node `k`, falling along it as the contact spreads a dent.
fn dent(t: &SceneTerrain, line: usize, k: usize, peak: f64) -> Vec<Push> {
    let l = &t.world().rails[line];
    (k.saturating_sub(60)..(k + 60).min(l.len()))
        .filter_map(|j| {
            let s = (l.pts[j][0] - l.pts[k][0]).hypot(l.pts[j][2] - l.pts[k][2]);
            let d = peak.abs() - crate::contact::RAIL_SLOPE * s;
            (d > 0.0).then_some(Push {
                line: line as u32,
                node: j,
                to: peak.signum() * d,
            })
        })
        .collect()
}

/// A rail pushed 3 m out of its line: the car passes where it stood and meets it where it is.
#[test]
fn a_rail_pushed_3_m_is_met_where_it_is() {
    let t = test_ground::rails(&[test_ground::line([-60.0, 20.0], [60.0, 20.0], 1.0, 0.0)]);
    let mut sim = Sim::new();
    test_ground::on_rails(&mut sim, &t, vec![]);
    sim.set_car(0, CarKind::default());
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    let l = &t.world().rails[0];
    push(&t, &dent(&t, 0, l.len() / 2, 3.0));
    // (its nose towards +z, 1 m short of where the rail stood)
    let nose = CarKind::default().shape().pieces[0].1;
    sim.teleport(0, [0.0, 19.0 - nose], -std::f64::consts::FRAC_PI_2);
    sim.cars[0]
        .car
        .set_motion(Vector3::new(5.0, 0.0, 0.0), Vector3::zeros());
    let mut first = None;
    for _ in 0..(3.0 / DT) as usize {
        sim.tick(&coasting());
        if sim.cars[0].stats.active > 0 {
            first = Some(sim.cars[0].car.chassis_pose().translation.z + nose);
            break;
        }
    }
    assert_eq!(sim.cars[0].faults, 0);
    let z = first.expect("it drove through the rail");
    assert!(
        (z - 22.88).abs() < 0.3,
        "met at z = {z:.2}, the rail's face is at 22.88"
    );
}

/// ns of a reading over the 2 m cell at `p`: the least of 7 rounds.
fn reading_ns(t: &SceneTerrain, p: [f64; 2], y: f64) -> f64 {
    let c = p.map(|v| (v / 2.0).floor() * 2.0);
    let at: Vec<[f64; 2]> = (0..1000)
        .map(|k| {
            let u = |g: f64| 2.0 * ((k as f64 * g).fract() * 0.98 + 0.01);
            [c[0] + u(0.618_034), c[1] + u(0.754_878)]
        })
        .collect();
    (0..7)
        .map(|_| {
            let t0 = Instant::now();
            for _ in 0..20 {
                for q in &at {
                    black_box(t.reading(black_box(q[0]), black_box(q[1]), black_box(y)));
                }
            }
            t0.elapsed().as_secs_f64() * 1e9 / (20 * at.len()) as f64
        })
        .fold(f64::INFINITY, f64::min)
}

/// Times in us: their mean, the 99th of a hundred, the longest.
fn spread(mut us: Vec<f64>) -> String {
    us.sort_by(f64::total_cmp);
    let n = us.len().max(1);
    format!(
        "{} of them: {:.0} us on average, 99 % under {:.0}, longest {:.0}",
        us.len(),
        us.iter().sum::<f64>() / n as f64,
        us.get(n * 99 / 100).copied().unwrap_or(0.0),
        us.last().copied().unwrap_or(0.0)
    )
}

/// The car of `kind` put at `p` facing (`h`), at rest for a second and a half.
fn settle(sim: &mut Sim, p: [f64; 2], h: [f64; 2], level: f64) {
    sim.teleport_level(0, p, (-h[1]).atan2(h[0]), level);
    for _ in 0..1500 {
        sim.tick(&coasting());
    }
    sim.cars[0].contact_state = Default::default();
}

/// What a rail costs at Busa's spot (road 2, s 2287, the bricks' lane): a reading, a push,
/// a tick standing beside it, and a crash into it at 130 km/h, 25 degrees.
#[test]
#[ignore = "a measurement (needs busa, M7_SCENES)"]
fn moved_faces_cost() {
    const AT: [f64; 2] = [102_161.504, -10_592.032];
    let mut sim = Sim::new();
    sim.set_scene(crate::scene::SceneId::Busa).expect("busa");
    let t = sim.road.clone().unwrap().terrain.clone();
    let rails = &t.world().rails;
    let (line, k) = (0..rails.len())
        .flat_map(|l| (0..rails[l].len()).map(move |k| (l, k)))
        .min_by(|a, b| {
            let d = |q: &(usize, usize)| {
                let p = rails[q.0].pts[q.1];
                (p[0] - AT[0]).hypot(p[2] - AT[1])
            };
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    let (p, nl) = (rails[line].pts[k], rails[line].nl[k]);
    // (away from the road: the side the car does not stand on)
    let side = -((AT[0] - p[0]) * nl[0] + (AT[1] - p[2]) * nl[1]).signum();

    println!(
        "COST a reading on the road {:.0} ns",
        reading_ns(
            &t,
            [AT[0] - side * 4.0 * nl[0], AT[1] - side * 4.0 * nl[1]],
            p[1] + 0.3
        )
    );
    let open = [p[0] + side * 30.0 * nl[0], p[2] + side * 30.0 * nl[1]];
    println!(
        "COST a reading 30 m past the rail ({:?}) {:.0} ns",
        t.surface_at(open[0], open[1], f64::INFINITY),
        reading_ns(&t, open, f64::INFINITY)
    );
    for peak in [0.0, 0.5, 1.0, 3.0] {
        if peak > 0.0 {
            push(&t, &dent(&t, line, k, side * peak));
        }
        for (what, d) in [("where it was built", 0.0), ("where it is", peak)] {
            let q = [p[0] + side * d * nl[0], p[2] + side * d * nl[1]];
            println!(
                "COST the rail pushed {peak} m: a reading in the cell {what} {:.0} ns",
                reading_ns(&t, q, p[1] + 1.2)
            );
        }
        t.world().straighten();
    }
    for deep in [1.0, 3.0] {
        let to: Vec<_> = (1..=500)
            .map(|n| dent(&t, line, k, side * deep * n as f64 / 500.0))
            .collect();
        let us = to
            .iter()
            .map(|p| {
                let t0 = Instant::now();
                push(&t, p);
                t0.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        println!(
            "COST pushes from 0 to {deep} m ({} nodes at the end), {}",
            to[499].len(),
            spread(us)
        );
        t.world().straighten();
    }

    // (what earlier dents cost a push: `n` of them, spread over the scene's rails, none
    // within 40 m of the one timed)
    let nodes: Vec<(usize, usize)> = (0..rails.len())
        .flat_map(|l| (0..rails[l].len()).map(move |k| (l, k)))
        .filter(|q| {
            let o = rails[q.0].pts[q.1];
            (o[0] - p[0]).hypot(o[2] - p[2]) > 40.0
        })
        .collect();
    for n in [0, 100, 2000] {
        for j in 0..n {
            let (l, k) = nodes[j * nodes.len() / n];
            push(&t, &dent(&t, l, k, 0.5));
        }
        let us = (1..=500)
            .map(|j| {
                let to = dent(&t, line, k, side * j as f64 / 500.0);
                let t0 = Instant::now();
                push(&t, &to);
                t0.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        println!(
            "COST pushes from 0 to 1 m with {n} old dents ({} pieces built), {}",
            t.world().built(),
            spread(us)
        );
        println!(
            "COST a reading there with {n} old dents: {:.0} ns",
            reading_ns(&t, [p[0], p[2]], p[1] + 1.2)
        );
        t.world().straighten();
    }

    let u = [-nl[1], nl[0]];
    for kind in [CarKind::Roadster, CarKind::Saloon] {
        sim.set_car(0, kind);
        // (in neutral: the settling and the coasting are the car's own)
        let mut params = sim.cars[0].car.params().clone();
        params.start_gear = 0;
        sim.cars[0].car = m7_physics::Car::new(params);
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        settle(&mut sim, AT, u, p[1]);
        let t0 = Instant::now();
        for _ in 0..1000 {
            sim.tick(&coasting());
        }
        let s = t0.elapsed().as_secs_f64();
        let cg = sim.cars[0].car.cg_position();
        println!(
            "COST {kind:?} standing beside it, at ({:.1}, {:.1}): {:.0} ticks a second",
            cg.x,
            cg.z,
            1000.0 / s
        );

        let a = 25f64.to_radians();
        let h = [0, 1].map(|i| u[i] * a.cos() + side * nl[i] * a.sin());
        let back = 2.6 / a.sin();
        settle(&mut sim, [p[0] - h[0] * back, p[2] - h[1] * back], h, p[1]);
        sim.cars[0]
            .car
            .set_motion(Vector3::new(130.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        let (mut all, mut bending) = (Vec::new(), Vec::new());
        let built = t.world().built();
        for _ in 0..1000 {
            let n = t.world().dents_made();
            let t0 = Instant::now();
            sim.tick(&coasting());
            let us = t0.elapsed().as_secs_f64() * 1e6;
            all.push(us);
            if t.world().dents_made() != n {
                bending.push(us);
            }
        }
        println!("COST {kind:?} into it at 130 km/h: the rail bent {:.2} m, {} faults; ticks of the first second, {}", test_ground::max_dent(&t), sim.cars[0].faults, spread(all));
        println!(
            "COST {kind:?} into it at 130 km/h: ticks that bend it, {}",
            spread(bending)
        );
        println!(
            "COST {kind:?}: {} pieces built within those ticks",
            t.world().built() - built
        );
        t.world().straighten();
    }
}
