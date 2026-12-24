//! A pack and the scene bricks cut from it give a player the same: one table of what the
//! game asks of a scene (`ASKED`), asked at the same points of both, over every road.

use crate::scene::SceneId;
use crate::layout::Shape;
use crate::sim::Sim;
use crate::world_store::bits;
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
/// (The car stands at the point, on its road's level, facing the heading.)
const ASKED: &[(&str, fn(&mut Sim, &At) -> Answer)] = &[
    // (in units of 1 cm, so to 0.1 mm: a sett's joint is a few millimetres deep; at the
    // point and at places a sett or less from it)
    ("the ground's height", |s, a| {
        let at = |k: f64| s.terrain.height_near(a.p[0] + 0.013 * k, a.p[1] + 0.017 * k, a.y);
        (String::new(), (0..5).map(|k| 100.0 * at(k as f64)).collect())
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
    ("the street and kilometre readout", |s, _| {
        (s.route_readout(0).unwrap_or("none".into()), vec![])
    }),
    ("the drive log's road, station and offset", |s, _| {
        match s.road_position(0) {
            Some((id, station, d)) => (format!("road {id}"), vec![station, d]),
            None => ("none".into(), vec![]),
        }
    }),
    ("--where's off-road check", |s, a| {
        let r = crate::incidents::Row { x: a.p[0], z: a.p[1], road: Some(0), ..Default::default() };
        (format!("{:?}", crate::incidents::off_road(s.roads().unwrap(), &r, 0.7)), vec![])
    }),
    ("autodrive", |s, _| {
        let r = crate::input::autodrive(s);
        (String::new(), vec![r.steer, r.throttle, r.brake])
    }),
];

/// Where `--at` puts the car, once its ground is read.
fn put(s: &mut Sim, at: &str) -> Answer {
    let said = s.place(0, at);
    let t0 = std::time::Instant::now();
    while s.world_place.is_some() && t0.elapsed().as_secs() < 60 {
        s.advance(0.0, &Default::default());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let pose = s.cars[0].car.chassis_pose();
    let (p, f) = (pose.translation, pose.rotation * m7_physics::nalgebra::Vector3::x());
    // (the name alone: bricks that list their places name no station with it)
    let said = said.map(|l| l.replace(", once the ground there is read", "").split(" (").next().unwrap_or_default().to_string());
    (format!("{said:?}"), vec![p.x, p.y, p.z, f.x, f.z])
}

/// The car driven into an obstacle's middle at 12 m/s, square on, from the side whose
/// ground is nearer its foot, for a second: where it ends, how hard it was hit, its crush.
fn hit(s: &mut Sim, o: &crate::layout::Obstacle, terrain: &dyn m7_physics::Terrain) -> Answer {
    let (a, b, foot) = match o.shape {
        Shape::Segment { a, b, y, .. } => (a, b, y[0]),
        Shape::Aabb { c, half } => ([c[0] - half[0], c[1]], [c[0] + half[0], c[1]], f64::NAN),
        Shape::Circle { c, .. } => (c, c, f64::NAN),
    };
    let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = if l > 0.0 { [-(b[1] - a[1]) / l, (b[0] - a[0]) / l] } else { [1.0, 0.0] };
    let from = |k: f64| {
        let p = [mid[0] + 5.0 * k * n[0], mid[1] + 5.0 * k * n[1]];
        let y = terrain.height_near(p[0], p[1], if foot.is_nan() { f64::INFINITY } else { foot + 1.0 });
        (p, y, k)
    };
    let off = |q: &([f64; 2], f64, f64)| if foot.is_nan() { 0.0 } else { (q.1 - foot).abs() };
    let (p, y, k) = [from(1.0), from(-1.0)].into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
    s.teleport_level(0, p, (k * n[1]).atan2(-k * n[0]), y + 0.3);
    s.changes.clear();
    s.cars[0].car.set_motion(m7_physics::nalgebra::Vector3::new(12.0, 0.0, 0.0), Default::default());
    let mut peak: f64 = 0.0;
    for _ in 0..(1.0 / crate::sim::DT) as usize {
        s.tick(&Default::default());
        peak = peak.max(s.cars[0].stats.force);
    }
    let q = s.cars[0].car.cg_position();
    let what = if peak > 0.0 { "hit" } else { "passed by" };
    // (the force in units of 10 kN: a hit is some hundreds of kN)
    (what.into(), vec![q.x, q.y, q.z, peak * 1e-4, s.cars[0].contact_state.max_crush()])
}

const SOLIDS: &str = "the solids: rails, barriers, walls, houses, parked cars";
const HITS: &str = "a car driven into them";
const PLACED: &str = "--at by name and station";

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
    let whole = pack.road.clone().unwrap();
    if w.directory.roads.is_empty() {
        println!("bricks cut before headers held the routes' outline: from headers written now");
        let mut own = crate::world_store::World::open(&w.root, None).unwrap();
        let heads = crate::world_bricks::headers_put_together(&whole, &w.frame);
        (own.directory.roads, own.directory.world.roads) = (heads.roads, heads.world.roads);
        let own = std::sync::Arc::new(own);
        bricks.terrain = own.terrain.clone();
        bricks.layout = own.layout();
        bricks.world = Some(own);
        for c in &mut bricks.cars {
            c.car.set_terrain(bricks.terrain.clone());
        }
    }
    let w = bricks.world.clone().unwrap();
    let mut at = points(&pack);
    // (neighbours together, as a car meets them)
    at.sort_by_key(|a| {
        w.frame
            .cell(a.p[0], a.p[1], m7_scene::world::TILE_LEVEL)
            .id()
    });
    let mut wrong: BTreeMap<&str, (usize, Vec<String>)> = BTreeMap::new();
    for a in &at {
        assert!(w.read_round(a.p, &mut bricks.layout), "the ground round {:?} was not read", a.p);
        for s in [&mut pack, &mut bricks] {
            s.teleport_level(0, a.p, a.yaw, a.y);
        }
        for (what, ask) in ASKED {
            let (want, have) = (ask(&mut pack, a), ask(&mut bricks, a));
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
    // (every place of the pack is on its route, as it was before places were matched)
    let roads = pack.roads().unwrap();
    let off: Vec<_> = roads.places().iter().filter(|p| roads.route_of(p).is_none()).map(|p| &p.name).collect();
    assert!(off.is_empty(), "places on no route: {off:?}");
    // What a car can hit: each of the pack's is in the bricks to the bit, and no other; and
    // the same hit does the same.
    let frame = w.frame;
    let middle = |o: &crate::layout::Obstacle| match o.shape {
        Shape::Segment { a, b, .. } => [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])],
        Shape::Aabb { c, .. } | Shape::Circle { c, .. } => c,
    };
    let mut solids = pack.layout.obstacles.clone();
    solids.sort_by_key(|o| {
        let m = middle(o);
        (frame.cell(m[0], m[1], m7_scene::world::TILE_LEVEL).id(), bits(o))
    });
    let (mut tried, mut hits) = (BTreeMap::<String, [usize; 3]>::new(), 0);
    let mut have = std::collections::HashSet::new();
    let (mut seen, mut pairs) = (0, 0);
    for o in &solids {
        assert!(w.read_round(middle(o), &mut bricks.layout));
        have.extend(bricks.layout.obstacles[seen..].iter().map(bits));
        seen = bricks.layout.obstacles.len();
        let t = tried.entry(format!("{:?}", o.kind)).or_default();
        t[0] += 1;
        if !have.contains(&bits(o)) {
            let e = wrong.entry(SOLIDS).or_default();
            e.0 += 1;
            e.1.push(format!("{o:?}: not in the bricks"));
            continue;
        }
        if t[0] % 97 != 1 || t[1] >= 60 {
            continue;
        }
        t[1] += 1;
        pairs += 1;
        let ground = whole.terrain.clone();
        let (want, have) = (hit(&mut pack, o, &*ground), hit(&mut bricks, o, &*ground));
        t[2] += usize::from(want.0 == "hit");
        hits += usize::from(want.0 == "hit");
        if !alike(&want, &have) {
            let e = wrong.entry(HITS).or_default();
            e.0 += 1;
            e.1.push(format!("{o:?}: pack {want:?}, bricks {have:?}"));
        }
    }
    let packs: std::collections::HashSet<_> = solids.iter().map(bits).collect();
    let more = bricks.layout.obstacles.iter().filter(|o| !packs.contains(&bits(o)));
    for o in more {
        let e = wrong.entry(SOLIDS).or_default();
        e.0 += 1;
        e.1.push(format!("{o:?}: only in the bricks"));
    }
    println!("solids by kind [all, driven into, hit]: {tried:?}");
    assert!(2 * hits > pairs, "{hits} of {pairs} runs hit anything");
    // `--at` by name and by station.
    let named = whole.scene.places.iter().map(|p| p.name.clone());
    let stations = (0..40).map(|k| format!("{}", 1000 * k + 37));
    let names: Vec<String> = named.chain(stations).collect();
    for n in &names {
        let (want, have) = (put(&mut pack, n), put(&mut bricks, n));
        if !alike(&want, &have) {
            let e = wrong.entry(PLACED).or_default();
            e.0 += 1;
            e.1.push(format!("{n}: pack {want:?}, bricks {have:?}"));
        }
    }
    println!("{}: {} points, {} places and stations", of.key(), at.len(), names.len());
    for what in ASKED.iter().map(|a| a.0).chain([PLACED, SOLIDS, HITS]) {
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
