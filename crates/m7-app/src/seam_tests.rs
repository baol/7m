//! The line where far meets near (`m7_scene::one_world::Edge`): the far mesh, the pieces on
//! both sides and the line itself hold the same points, to the bit, and the far mesh is
//! built without any piece. They need the baked scenes and are skipped without them.

use super::*;
use crate::scene::SceneId;

/// Where the seam is looked at: scene, name, the car's place.
const PLACES: [(SceneId, &str, [f64; 2]); 4] = [
    (
        SceneId::TusaCefalu,
        "the coast road's start",
        [-69076.6, -36206.2],
    ),
    (
        SceneId::TusaCefalu,
        "the Cefalù old town",
        [-88807.6, -39701.4],
    ),
    (SceneId::Busa, "Busa's start", [98361.1, -9166.6]),
    (SceneId::Busa, "Busa's village", [102274.6, -10544.4]),
];

/// The chunks loaded round a car standing at `at`.
fn holes_round(road: &RoadScene, at: [f64; 2]) -> BTreeSet<Key> {
    wanted_from(grid_box(road), at[0], at[1], LOAD, at)
        .into_iter()
        .collect()
}

/// The two ends (along, height) of every triangle side lying on the line `line` (constant
/// x where `along_z`), within [lo, hi] along it, as f32 (a skirt, upright along x or z, is
/// not ground).
fn sides_on(tris: &[[Vec3; 3]], along_z: bool, line: f32, lo: f32, hi: f32) -> Vec<[[f32; 2]; 2]> {
    let mut out = Vec::new();
    for t in tris {
        if t.iter().all(|p| p.x == t[0].x) || t.iter().all(|p| p.z == t[0].z) {
            continue;
        }
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            let (la, lb) = if along_z { (a.x, b.x) } else { (a.z, b.z) };
            let (sa, sb) = if along_z { (a.z, b.z) } else { (a.x, b.x) };
            if la == line && lb == line && sa.min(sb) >= lo && sa.max(sb) <= hi {
                out.push(if sa <= sb {
                    [[sa, a.y], [sb, b.y]]
                } else {
                    [[sb, b.y], [sa, a.y]]
                });
            }
        }
    }
    out
}

fn points(sides: &[[[f32; 2]; 2]]) -> BTreeSet<[u32; 2]> {
    // (+ 0.0: one zero)
    sides
        .iter()
        .flatten()
        .map(|p| p.map(|v| (v + 0.0).to_bits()))
        .collect()
}

/// The ground triangles a piece draws, measured from the scene's origin as its mesh is
/// (`road_view::scene_origin`).
fn ground_of(road: &RoadScene, key: Key) -> Vec<[Vec3; 3]> {
    let Some(p) = road.terrain.piece(key) else {
        return Vec::new();
    };
    let o = road_view::scene_origin(road);
    p.tris
        .iter()
        .filter(|q| q.own && !q.stands)
        .map(|q| {
            q.p.map(|c| {
                Vec3::new(
                    (c[0] as f64 + p.x0 - o[0]) as f32,
                    c[1],
                    (c[2] as f64 + p.z0 - o[1]) as f32,
                )
            })
        })
        .collect()
}

/// The solid ground triangles of piece `key` with a corner on the line `line` (constant x
/// where `along_z`) that stand up from it or have no width (a body on the road there would
/// catch on one).
fn needles_on(road: &RoadScene, key: Key, along_z: bool, line: f64) -> usize {
    let Some(p) = road.terrain.piece(key) else {
        return 0;
    };
    let on = |c: &[f32; 3]| {
        if along_z {
            c[0] as f64 + p.x0 == line
        } else {
            c[2] as f64 + p.z0 == line
        }
    };
    p.tris
        .iter()
        .filter(|q| {
            let [a, b, c] = q.p;
            let size = 0.5 * ((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0])).abs();
            q.solid && !q.stands && (q.plane[0].is_nan() || size < 5e-5) && q.p.iter().any(on)
        })
        .count()
}

/// The scene of a place, or `None` (said) where it is not baked.
fn scene_of(id: SceneId, name: &str) -> Option<Arc<RoadScene>> {
    let road = crate::scene::road(id).ok();
    if road.is_none() {
        eprintln!(
            "*** SKIPPED {name}: scene {} not found, nothing checked ***",
            id.key()
        );
    }
    road
}

/// The chunk the far mesh is built round for a car at `at`.
fn centre_at(at: [f64; 2]) -> [f64; 2] {
    let c = key_of(at[0], at[1]);
    [c.0 as f64 * CHUNK, c.1 as f64 * CHUNK]
}

/// Building far, its landmarks and viaducts with it, builds no near piece.
#[test]
fn far_builds_no_near_piece() {
    for (id, name, at) in PLACES {
        let Some(road) = scene_of(id, name) else {
            continue;
        };
        // (a ground of its own: nothing else asks it for a piece)
        let road = RoadScene {
            scene: road.scene.clone(),
            terrain: Arc::new(m7_scene::SceneTerrain::new(&road.scene)),
            path: road.path.clone(),
            modified: None,
            file: Default::default(),
        };
        let sh = road_view::shared(&road.terrain, &road.scene);
        let before = road.terrain.world().built();
        let holes = holes_round(&road, at);
        let t0 = std::time::Instant::now();
        let (_, tris) = far_mesh(&road, &sh, centre_at(at), &holes);
        eprintln!(
            "{name}: {} chunks cut out, {tris} triangles, {:.0} ms",
            holes.len(),
            t0.elapsed().as_secs_f64() * 1e3
        );
        assert_eq!(
            (before, road.terrain.world().built()),
            (0, 0),
            "{name}: near pieces built (before far, after it)"
        );
    }
}

/// Round the loaded chunks of every place, each border's points are the same in the line
/// itself, in the far mesh and in the pieces on both its sides.
#[test]
fn far_and_near_share_the_line() {
    let mut wrong = Vec::new();
    for (id, name, at) in PLACES {
        let Some(road) = scene_of(id, name) else {
            continue;
        };
        let sh = road_view::shared(&road.terrain, &road.scene);
        let holes = holes_round(&road, at);
        let centre = centre_at(at);
        let o = road_view::scene_origin(&road);
        let b = far_builder(&road, &sh, centre, &holes);
        let far: Vec<[Vec3; 3]> = b
            .pos
            .chunks(3)
            .map(|t| {
                std::array::from_fn(|i| {
                    Vec3::new(
                        t[i][0] + (centre[0] - o[0]) as f32,
                        t[i][1],
                        t[i][2] + (centre[1] - o[1]) as f32,
                    )
                })
            })
            .collect();
        let (mut edges, mut n, mut steps, mut needles) = (0, 0, 0, 0);
        for &(i, k) in &holes {
            let near = ground_of(&road, (i, k));
            // (the chunk over the border, the border's key and way, its place)
            for (over, key, along_z) in [
                ((i, k - 1), (i, k), false),
                ((i, k + 1), (i, k + 1), false),
                ((i - 1, k), (i, k), true),
                ((i + 1, k), (i + 1, k), true),
            ] {
                if holes.contains(&over) {
                    continue;
                }
                let (line, lo) = if along_z {
                    (key.0, key.1)
                } else {
                    (key.1, key.0)
                };
                let line_at = line as f64 * CHUNK;
                // (across and along the line, from the scene's origin)
                let (across, along) = if along_z { (o[0], o[1]) } else { (o[1], o[0]) };
                let (line, lo) = ((line_at - across) as f32, (lo as f64 * CHUNK - along) as f32);
                let from = |p: [f64; 2]| [(p[0] - along) as f32, p[1] as f32];
                let edge = &road.terrain.edge(key, along_z).expect("an edge").points;
                let want: BTreeSet<[u32; 2]> = edge
                    .iter()
                    .map(|p| from(*p).map(|v| (v + 0.0).to_bits()))
                    .collect();
                edges += 1;
                n += want.len();
                steps += edge.windows(2).filter(|w| w[0][0] == w[1][0]).count();
                let other = ground_of(&road, over);
                for k in [(i, k), over] {
                    needles += needles_on(&road, k, along_z, line_at);
                }
                for (who, tris) in [
                    ("far", &far),
                    ("near", &near),
                    ("the piece over it", &other),
                ] {
                    let sides = sides_on(tris, along_z, line, lo, lo + CHUNK as f32);
                    let has = points(&sides);
                    // (outside the world there is no piece)
                    if who == "the piece over it" && other.is_empty() {
                        continue;
                    }
                    // Every stretch of the line has a triangle's side on it.
                    let bits = |s: [[f32; 2]; 2]| s.map(|p| p.map(|v| (v + 0.0).to_bits()));
                    let held: BTreeSet<_> = sides.iter().map(|s| bits(*s)).collect();
                    let open: Vec<_> = edge
                        .windows(2)
                        .filter(|w| w[0][0] < w[1][0])
                        .map(|w| [w[0], w[1]].map(from))
                        .filter(|w| !held.contains(&bits(*w)))
                        .collect();
                    if !open.is_empty() {
                        let l: f32 = open.iter().map(|w| w[1][0] - w[0][0]).sum();
                        wrong.push(format!("{name}, border {key:?} along z {along_z}: {who} leaves {} stretches open, {l:.4} m (e.g. {:?})", open.len(), open[0]));
                    }
                    if has == want {
                        continue;
                    }
                    let (gone, more) =
                        (want.difference(&has).count(), has.difference(&want).count());
                    let some = want
                        .symmetric_difference(&has)
                        .next()
                        .unwrap()
                        .map(f32::from_bits);
                    wrong.push(format!("{name}, border {key:?} along {}: {who} lacks {gone} points and has {more} others (e.g. {some:?}) of {}", if along_z { "z" } else { "x" }, want.len()));
                }
            }
        }
        eprintln!(
            "{name}: {} chunks, {edges} borders, {n} points, {steps} steps in height",
            holes.len()
        );
        assert_eq!(
            needles, 0,
            "{name}: ground triangles standing up on a border"
        );
    }
    assert!(
        wrong.is_empty(),
        "{} differences:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
