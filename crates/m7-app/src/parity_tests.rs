//! A pack and the scene bricks cut from it give a player the same: one table of what the
//! game asks of a scene (`ASKED`), asked at the same points of both, over every road.

use crate::scene::SceneId;
use crate::sim::Sim;
use std::collections::BTreeMap;

/// Where the table is asked: a point, a height under a tyre there, and a heading.
struct At {
    p: [f64; 2],
    y: f64,
    yaw: f64,
}

/// An answer: words that must be equal, figures that must agree within 1 cm (or 0.01 rad).
type Answer = (String, Vec<f64>);

/// What the game asks of a scene, by what the player has of it.
const ASKED: &[(&str, fn(&Sim, &At) -> Answer)] = &[
    ("the ground's height", |s, a| {
        (
            String::new(),
            vec![s.terrain.height_near(a.p[0], a.p[1], a.y)],
        )
    }),
    ("the surface under a tyre (sound, marks, dust)", |s, a| {
        (
            format!("{:?}", crate::feel::at(s, a.p[0], a.p[1], a.y)),
            vec![],
        )
    }),
    ("R, back onto the road", |s, a| {
        match s.road_reset_point(a.p, a.yaw) {
            Some((q, yaw, level)) => (
                "on a road".into(),
                vec![q[0], q[1], yaw.cos(), yaw.sin(), level],
            ),
            None => ("where the car stands".into(), vec![]),
        }
    }),
];

fn alike(a: &Answer, b: &Answer) -> bool {
    a.0 == b.0 && a.1.len() == b.1.len() && a.1.iter().zip(&b.1).all(|(x, y)| (x - y).abs() <= 0.01)
}

/// Every road every 50 m: its middle, both lanes, both edges, and 1, 6 and 40 m off it.
fn points(sim: &Sim) -> Vec<At> {
    let t = &sim.road.as_ref().unwrap().terrain;
    let mut v = Vec::new();
    for ri in 0..t.road_count() {
        for q in t.samples(ri).iter().step_by(50) {
            for side in [0usize, 1] {
                let (sign, form) = ([-1.0, 1.0][side], q.hw[side] + q.kerb[side].max(q.verge));
                for d in [
                    0.0,
                    0.5 * q.hw[side],
                    q.hw[side] + 0.05,
                    form + 1.0,
                    form + 6.0,
                    form + 40.0,
                ] {
                    let (p, yaw, level) = t.road_point(ri, q.s, sign * d);
                    // (each side facing the way it is driven)
                    v.push(At {
                        p,
                        y: level + 0.3,
                        yaw: if side == 1 {
                            yaw
                        } else {
                            yaw + std::f64::consts::PI
                        },
                    });
                }
            }
        }
    }
    v
}

/// `M7_SCENES`: the pack; `M7_WORLD`: a folder of bricks cut from one of its scenes. Slow
/// (minutes): every brick is read, as a drive over every road would.
#[test]
#[ignore]
fn the_bricks_give_a_player_what_the_pack_gives() {
    let mut bricks = Sim::new();
    bricks
        .set_scene(SceneId::World)
        .expect("a folder of bricks ($M7_WORLD)");
    let w = bricks.world.clone().unwrap();
    let mut pack = Sim::new();
    let of = [SceneId::TusaCefalu, SceneId::Busa]
        .into_iter()
        .find(|&id| {
            pack.set_scene(id).is_ok()
                && pack.road.as_ref().unwrap().scene.world.frame == w.directory.world.frame
        });
    let of = of.expect("the scene these bricks were cut from ($M7_SCENES)");
    let mut at = points(&pack);
    // (neighbours together, as a car meets them)
    at.sort_by_key(|a| {
        w.frame
            .cell(a.p[0], a.p[1], m7_scene::world::TILE_LEVEL)
            .id()
    });
    let mut wrong: BTreeMap<&str, (usize, Vec<String>)> = BTreeMap::new();
    for a in &at {
        let t0 = std::time::Instant::now();
        while !w.ready_within(a.p, crate::globe_jump::ROAD_REACH) {
            w.pump(a.p, &mut bricks.layout);
            assert!(
                t0.elapsed().as_secs() < 120,
                "the ground round {:?} was not read",
                a.p
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        for (what, ask) in ASKED {
            let (want, have) = (ask(&pack, a), ask(&bricks, a));
            if !alike(&want, &have) {
                let e = wrong.entry(what).or_default();
                e.0 += 1;
                e.1.push(format!(
                    "({:.2}, {:.2}) y {:.2}: pack {want:?}, bricks {have:?}",
                    a.p[0], a.p[1], a.y
                ));
            }
        }
    }
    println!("{}: {} points", of.key(), at.len());
    for (what, _) in ASKED {
        let (n, list) = wrong.get(what).cloned().unwrap_or_default();
        println!("  {what}: {n} differ");
        // (spread over the scene, not the first ones alone)
        for l in list.iter().step_by((list.len() / 12).max(1)) {
            println!("    {l}");
        }
    }
    assert!(at.len() > 1000);
    assert!(
        wrong.is_empty(),
        "{:?}",
        wrong.iter().map(|(k, v)| (*k, v.0)).collect::<Vec<_>>()
    );
}
