//! The ground is closed along its cuts: on made scenes to the bit, and on the baked ones
//! (`$M7_SCENES`) counted by what lies on what. The ignored ones are the slow and the
//! measuring ones; they print one line per figure, each beginning with its name.

use super::close::runs_on;
use super::moved_tests::scene_with;
use super::*;
use crate::format::{wall, Grid, Line3, Patch, Road, RoadKind, RoadSample, Scene, Structure};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::AtomicUsize;
use std::sync::Mutex;

// ---------------------------------------------------------------------------------------
// Made scenes

/// The made scenes' ground: heights `h` every 2 m, 320 m each way.
fn ground_of(h: impl Fn(f64, f64) -> f64) -> Scene {
    let n = 321;
    let at = |j: usize| j as f64 * CELL - 320.0;
    let y = (0..n * n).map(|j| h(at(j % n), at(j / n)) as f32).collect();
    Scene {
        grid: Grid::dense(-320.0, -320.0, CELL, n, n, y),
        ..scene_with(&[])
    }
}

/// A level road 7 m wide with a 1 m verge, a section every metre from `a` to `b` (one of the
/// two axes).
fn road(a: [f64; 2], b: [f64; 2], y: f64) -> Road {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let samples = (0..=l as usize)
        .map(|i| RoadSample {
            s: i as f64,
            p: [a[0] + i as f64 * d[0], a[1] + i as f64 * d[1]],
            n: [-d[1], d[0]],
            y,
            hw: [3.5, 3.5],
            verge: 1.0,
            crown: 0.025,
            ..Default::default()
        })
        .collect();
    Road {
        name: "test".into(),
        kind: RoadKind::Main,
        osm: vec![],
        lanes: 2,
        oneway: false,
        samples,
    }
}

/// A slope with a strip at one height laid over its low half and under its high half, across
/// a piece's border; a raised junction on the strip; and a road on banks, on another border.
fn slope() -> Scene {
    let mut s = ground_of(|x, z| 0.2 * x + 0.05 * z);
    s.minor = vec![Line3 {
        pts: vec![[-90.0, 0.0, -9.3], [0.0, 0.0, 7.2], [90.0, 0.0, 23.7]],
    }];
    let (nx, nz) = (17, 21);
    s.patches = vec![Patch {
        x0: 40.0,
        z0: 6.0,
        cell: 0.5,
        nx,
        nz,
        h: vec![1.2; nx * nz],
        sdf: vec![-1.0; nx * nz],
        blend: 2.0,
        kerb: vec![],
    }];
    s.roads = vec![road([-160.0, -200.0], [-160.0, 200.0], -20.0)];
    s
}

/// A level road into a bore under 20 m of ground (stations 102 to 160) and onto a deck over a
/// valley 15 m deep (200 to 230).
fn bore_and_deck() -> Scene {
    let mut s = ground_of(|x, _| {
        if (102.0..=160.0).contains(&x) {
            20.0
        } else if (200.0..=230.0).contains(&x) {
            -15.0
        } else {
            0.0
        }
    });
    s.roads = vec![road([0.0, 10.0], [250.0, 10.0], 0.0)];
    let over = |kind, s, height| Structure {
        kind,
        road: 0,
        s,
        half: [4.5, 4.5],
        height,
        piers: vec![],
        name: String::new(),
    };
    s.structures = vec![
        over(StructKind::Tunnel, [102.0, 160.0], 5.0),
        over(StructKind::Bridge, [200.0, 230.0], 1.0),
    ];
    s
}

type Side = [[u64; 3]; 2];

/// The ground's faces of the pieces `keys`, in the world.
fn ground_faces(t: &SceneTerrain, keys: &[(i32, i32)]) -> Vec<[[f64; 3]; 3]> {
    let of = |&k: &(i32, i32)| {
        let p = t.piece(k).unwrap();
        let on = p.tris.iter().filter(|q| q.own && !q.stands);
        on.map(move |q| {
            q.p.map(|v| [v[0] as f64 + p.x0, v[1] as f64, v[2] as f64 + p.z0].map(|c| c + 0.0))
        })
    };
    keys.iter().flat_map(of).collect()
}

fn side(q: &[[f64; 3]; 3], e: usize) -> Side {
    let [a, b] = [q[e], q[(e + 1) % 3]].map(|v| v.map(f64::to_bits));
    [a.min(b), a.max(b)]
}

/// The sides one face alone has, but those on the rim of the pieces from `lo` to `hi`.
fn alone(faces: &[[[f64; 3]; 3]], lo: [f64; 2], hi: [f64; 2]) -> Vec<[[f64; 3]; 2]> {
    let mut held: HashMap<Side, usize> = HashMap::new();
    for q in faces {
        (0..3).for_each(|e| *held.entry(side(q, e)).or_default() += 1);
    }
    let mut out: Vec<_> = held
        .into_iter()
        .filter(|h| h.1 == 1)
        .map(|h| h.0.map(|v| v.map(f64::from_bits)))
        .filter(|[a, b]| {
            let on = |i: usize, w: f64| a[2 * i] == w && b[2 * i] == w;
            !(0..2).any(|i| on(i, lo[i]) || on(i, hi[i]))
        })
        .collect();
    out.sort_by(|a, b| a[0][0].total_cmp(&b[0][0]));
    out
}

const AROUND: [(i32, i32); 4] = [(-1, -1), (0, -1), (-1, 0), (0, 0)];

/// Every side of every face of the ground is another face's too, to the bit, or lies on the
/// rim: over and under the slope, across the pieces' borders. And the faces cover the ground
/// once.
#[test]
fn every_side_is_shared() {
    let t = SceneTerrain::new(&slope());
    let faces = ground_faces(&t, &AROUND);
    let open = alone(&faces, [-PIECE; 2], [PIECE; 2]);
    assert!(
        open.is_empty(),
        "{} sides of one face alone, {:?}",
        open.len(),
        &open[..open.len().min(6)]
    );
    let size: f64 = faces
        .iter()
        .map(|q| area(&q.map(|v| [v[0], v[2]])).abs())
        .sum();
    let want = 4.0 * PIECE * PIECE;
    assert!((size - want).abs() < 0.5, "{size} m^2 of {want}");
}

/// The strip keeps its height, over the slope and under it; a face that has left the plane it
/// was made on has the plane of its corners.
#[test]
fn what_is_felt_is_what_is_drawn() {
    let t = SceneTerrain::new(&slope());
    for (x, z) in [(-60.0, -3.8), (0.0, 7.2), (60.0, 18.2)] {
        let y = t.top(x, z);
        assert!(y.abs() < 1e-3, "the strip is {y} m up at ({x}, {z})");
    }
    for key in AROUND {
        for q in t.piece(key).unwrap().tris.iter().filter(|q| !q.stands) {
            let flat = area(&q.p.map(|v| [v[0] as f64, v[2] as f64])).abs();
            if q.plane[0].is_nan() || flat < SLIVER {
                continue;
            }
            for v in q.p {
                let h = q.plane[0] * v[0] + q.plane[1] * v[2] + q.plane[2];
                // (what an `f32` of a plane 2 m off at a slope of 40 can tell)
                let steep = 1.0 + q.plane[0].abs() + q.plane[1].abs();
                assert!((h - v[1]).abs() < 2e-3 * steep, "{q:?}: {h} at {v:?}");
            }
        }
    }
}

/// The middle of each lane place near a structure's end, on both sides of it: the ground's
/// faces there between 5 cm and a car's height over the road (1.5 m, a car's; assumed).
fn over_the_lane(t: &SceneTerrain, name: &str) -> (usize, Vec<String>) {
    let (mut ends, mut out) = (0, Vec::new());
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        let (first, last) = (ss[0].s, ss[ss.len() - 1].s);
        for g in t.gaps(ri) {
            for end in g.s {
                ends += 1;
                let mut met: Vec<(f64, f64, f64)> = Vec::new();
                for j in -12..12 {
                    let s = end + (j as f64 + 0.5) * 0.25;
                    if s <= first || s >= last {
                        continue;
                    }
                    let (seg, u) = t.seg_at(ri, s);
                    let hw = t.lateral(ri, seg, u).hw;
                    let n = ((hw[0] + hw[1]) / 0.25) as usize;
                    for d in (0..n).map(|k| 0.125 + k as f64 * 0.25 - hw[0]) {
                        let p = t.point(ri, seg, u, d);
                        let y = t.design_y(ri, s, d);
                        t.over(p[0], p[1], |q, h| {
                            let up = h as f64 - y;
                            if !q.stands && up > 0.05 && up < 1.5 {
                                met.push((s - end, d, up));
                            }
                        });
                    }
                }
                if let Some(worst) = met.iter().max_by(|a, b| a.2.total_cmp(&b.2)) {
                    let (seg, u) = t.seg_at(ri, end);
                    let p = t.point(ri, seg, u, 0.0);
                    out.push(format!(
                        "{name}: {:?} of road {ri}, end at s {end:.1} ({:.1}, {:.1}): {} places, worst {:.2} m up {:.2} m past the end, {:.2} m off the middle",
                        g.kind, p[0], p[1], met.len(), worst.2, worst.0, worst.1
                    ));
                }
            }
        }
    }
    (ends, out)
}

/// No ground stands in the lane at the mouth of a bore or the end of a deck, and the only
/// sides left open there are those that begin or end on the line where the road runs on.
#[test]
fn a_road_runs_on_into_a_bore_and_onto_a_deck() {
    let t = SceneTerrain::new(&bore_and_deck());
    let (ends, met) = over_the_lane(&t, "made");
    assert_eq!(ends, 4);
    assert!(met.is_empty(), "{met:#?}");
    let lines = runs_on(&ground(&t, [0.0, PIECE, 0.0, PIECE]));
    // (six strips of the road's section at each end)
    assert_eq!(lines.len(), 4 * 6, "{lines:?}");
    let open = alone(&ground_faces(&t, &[(0, 0)]), [0.0; 2], [PIECE; 2]);
    let far: Vec<_> = open
        .iter()
        .filter(|s| !s.iter().any(|v| on_a_line(&lines, [v[0], v[2]])))
        .collect();
    assert!(
        far.is_empty(),
        "{} open sides elsewhere: {:?}",
        far.len(),
        &far[..far.len().min(6)]
    );
    assert!(!open.is_empty(), "the mouth is closed");
}

/// Whether `q` is on one of the lines where a surface runs on.
fn on_a_line(lines: &[[[f64; 3]; 2]], q: [f64; 2]) -> bool {
    lines.iter().any(|[a, b]| {
        let d = [b[0] - a[0], b[2] - a[2]];
        let e = [q[0] - a[0], q[1] - a[2]];
        let u = ((d[0] * e[0] + d[1] * e[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
        (e[0] - u * d[0]).hypot(e[1] - u * d[1]) < 2.0 * EDGE_MERGE
    })
}

// ---------------------------------------------------------------------------------------
// The baked scenes

const SCENES: [&str; 2] = ["busa", "tusa-cefalu"];

fn baked(name: &str) -> (Scene, SceneTerrain) {
    let dir = std::env::var("M7_SCENES").expect("M7_SCENES");
    let file = std::path::Path::new(&dir).join(format!("{name}.m7scene"));
    let s = Scene::load(&file).unwrap();
    let t = SceneTerrain::new(&s);
    (s, t)
}

fn keys(t: &SceneTerrain) -> Vec<(i32, i32)> {
    let w = t.world();
    (0..w.nx as i32)
        .flat_map(|i| (0..w.nz as i32).map(move |k| (w.kx0 + i, w.kz0 + k)))
        .collect()
}

/// `f` of every item, four at a time; the results in the items' order.
fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((j, i)) = {
                    let j = next.fetch_add(1, Ordering::Relaxed);
                    items.get(j).map(|i| (j, i))
                } {
                    let r = f(i);
                    done.lock().unwrap().push((j, r));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// How far a road's own section is from the standing floor it runs on into, at every end of
/// every bridge and tunnel; and every such end has its line to the bit, but where the road
/// itself ends there.
#[test]
#[ignore = "needs the baked scenes (M7_SCENES)"]
fn roads_meet_their_floors_to_the_bit() {
    let mut lost = Vec::new();
    for name in SCENES {
        let (_, t) = baked(name);
        let (mut worst, mut ends, mut last) = (0.0f64, 0, 0);
        for ri in 0..t.road_count() {
            let ss = t.samples(ri);
            let stands = |i: usize| t.structure_at(ri, 0.5 * (ss[i].s + ss[i + 1].s)).is_some();
            for i in 0..ss.len() - 1 {
                if stands(i) && (i == 0 || i + 2 == ss.len()) {
                    last += 1;
                }
                if i + 2 >= ss.len() || stands(i) == stands(i + 1) {
                    continue;
                }
                ends += 1;
                let (a, b) = (section(&t, ri, i, 1.0).0, section(&t, ri, i + 1, 0.0).0);
                for (a, b) in a.iter().zip(&b).take(a.len() - 1).skip(1) {
                    for c in 0..3 {
                        worst = worst.max((a[c] - b[c]).abs());
                    }
                }
                let p = ss[i + 1].p;
                let c = p.map(|v| (v / CELL).floor() * CELL);
                let lines = runs_on(&ground(&t, [c[0], c[0] + CELL, c[1], c[1] + CELL]));
                if !on_a_line(&lines, p) {
                    lost.push(format!("{name}: road {ri} s {:.1} {p:?}", ss[i + 1].s));
                }
            }
        }
        println!("MEET {name}: {ends} ends of a bridge or tunnel within a road, its two sections at most {worst:e} m apart as each segment has them; {last} at a road's own end");
    }
    assert!(
        lost.is_empty(),
        "{} ends without a line: {lost:#?}",
        lost.len()
    );
}

/// No ground stands in the lane at any end of a bridge or tunnel; every one that fails named.
#[test]
#[ignore = "needs the baked scenes (M7_SCENES)"]
fn no_ground_over_a_lane_at_a_portal_or_an_abutment() {
    let mut all = Vec::new();
    for name in SCENES {
        let (ends, met) = over_the_lane(&baked(name).1, name);
        println!(
            "LANE {name}: {ends} ends, {} with ground in the lane",
            met.len()
        );
        met.iter().for_each(|m| println!("LANE {m}"));
        all.extend(met);
    }
    assert!(all.is_empty(), "{} ends with ground in the lane", all.len());
}

/// What a made triangle is, by the source it came from.
const KINDS: [&str; 6] = [
    "open ground",
    "bank",
    "road",
    "junction",
    "rail bed",
    "minor road",
];

/// The ground's made triangles over `bb`, in `ground`'s order, and what each is.
fn sources(t: &SceneTerrain, bb: [f64; 4]) -> (Vec<Src>, Vec<usize>) {
    type Add = fn(&SceneTerrain, [f64; 4], &mut Vec<Src>);
    let (mut src, mut kinds) = (Vec::new(), Vec::new());
    for (step, add) in [add_grid as Add, add_roads, add_patches, add_railway]
        .into_iter()
        .enumerate()
    {
        add(t, bb, &mut src);
        for s in &src[kinds.len()..] {
            kinds.push(match (step, s.rank) {
                (0, _) => 0,
                (1, 1) => 1,
                (1, _) => 2,
                (2, _) => 3,
                _ if s.surface == Surface::Ground(Cover::Ballast) => 4,
                _ => 5,
            });
        }
    }
    (src, kinds)
}

/// Why a stretch of a side is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Why {
    /// A higher rank cut a lower one: what must not be.
    Cut,
    /// The surface that cuts runs on there.
    RunsOn,
    /// Two of one rank.
    SameRank,
    /// Beside a corner where two of the higher rank stand at two heights.
    BesideSameRank,
    /// No ground on the other side.
    Nothing,
}

struct Open {
    why: Why,
    upper: usize,
    lower: usize,
    at: [f64; 3],
    step: f64,
    len: f64,
}

/// A step smaller than this is none [m] (what the count is judged by).
const OPEN: f64 = 0.02;

/// The open stretches of piece `key`: the sides no other face has, sampled each 25 cm, with a
/// face lower by `OPEN` or more on the other side. The strip of 2 cm along the piece's border
/// is left out (the made scenes hold the borders to the bit).
fn open(t: &SceneTerrain, key: (i32, i32)) -> Vec<Open> {
    let (x0, z0) = (key.0 as f64 * PIECE, key.1 as f64 * PIECE);
    let (mut src, kinds) = sources(t, [x0, x0 + PIECE, z0, z0 + PIECE]);
    let lines = runs_on(&src);
    if src.iter().all(|s| s.rank == 0 || s.rank == STANDS) {
        return Vec::new();
    }
    for (j, s) in src.iter_mut().enumerate() {
        s.body = j as u32;
    }
    let edges = [
        t.edge(key, false),
        t.edge((key.0, key.1 + 1), false),
        t.edge(key, true),
        t.edge((key.0 + 1, key.1), true),
    ];
    let p = index(x0, z0, &src, edges);
    let ground = |q: &&Tri| q.own && !q.stands;
    let sides = |q: &Tri| {
        let v = q.p.map(|v| v.map(|c| c as f64 + 0.0));
        [0, 1, 2].map(|e| side(&v, e))
    };
    let mut held: HashMap<Side, usize> = HashMap::new();
    for s in p.tris.iter().filter(ground).flat_map(sides) {
        *held.entry(s).or_default() += 1;
    }
    let cell = |x: f32, z: f32| {
        let c = |v: f32| ((v / CELL as f32).max(0.0) as usize).min(N - 1);
        p.cell(c(x), c(z)).filter(ground)
    };
    let rank = |q: &Tri| src[q.body as usize].rank;
    let mut out = Vec::new();
    for q in p
        .tris
        .iter()
        .filter(ground)
        .filter(|q| !q.plane[0].is_nan())
    {
        let turn = area(&q.p.map(|v| [v[0] as f64, v[2] as f64])).signum() as f32;
        for (e, s) in sides(q).into_iter().enumerate() {
            let (a, b) = (q.p[e], q.p[(e + 1) % 3]);
            let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
            let l = dx.hypot(dz);
            if held[&s] > 1 || l < 1e-3 {
                continue;
            }
            let out_of = [turn * dz / l, -turn * dx / l];
            let m = (l / 0.25).ceil() as usize;
            for u in (0..m).map(|j| (j as f32 + 0.5) / m as f32) {
                let (x, z) = (a[0] + u * dx, a[2] + u * dz);
                let rim = |v: f32| v < 0.02 || v > PIECE as f32 - 0.02;
                if rim(x) || rim(z) {
                    continue;
                }
                let h = |f: &Tri| (f.plane[0] * x + f.plane[1] * z + f.plane[2]) as f64;
                // (what is 2 mm out, at its height on the side itself)
                let (ox, oz) = (x + 0.002 * out_of[0], z + 0.002 * out_of[1]);
                let next = cell(ox, oz)
                    .filter(|f| !f.plane[0].is_nan() && f.holds(ox, oz))
                    .max_by(|f, g| h(f).total_cmp(&h(g)));
                let step = next.map_or(f64::NAN, |f| h(q) - h(f));
                if step < OPEN {
                    continue;
                }
                let end = |v: [f32; 3]| on_a_line(&lines, [v[0] as f64 + x0, v[2] as f64 + z0]);
                // (at either end, the corners there of the higher of the two ranks)
                let torn = |f: &Tri, v: [f32; 3]| {
                    let top = rank(q).max(rank(f));
                    let y: Vec<f32> = cell(v[0], v[2])
                        .filter(|g| rank(g) == top)
                        .flat_map(|g| g.p)
                        .filter(|w| (w[0] - v[0]).hypot(w[2] - v[2]) < 2e-3)
                        .map(|w| w[1])
                        .collect();
                    y.iter().any(|w| (w - y[0]).abs() > 0.01)
                };
                let why = match next {
                    None => Why::Nothing,
                    _ if end(a) || end(b) => Why::RunsOn,
                    Some(f) if rank(f) == rank(q) => Why::SameRank,
                    Some(f) if torn(f, a) || torn(f, b) => Why::BesideSameRank,
                    _ => Why::Cut,
                };
                out.push(Open {
                    why,
                    upper: kinds[q.body as usize],
                    lower: next.map_or(usize::MAX, |f| kinds[f.body as usize]),
                    at: [x0 + x as f64, h(q), z0 + z as f64],
                    step,
                    len: (l / m as f32) as f64,
                });
            }
        }
    }
    out
}

/// How many metres of the ground's sides are open, by why and by what lies over what, in
/// steps of 2 to 20 cm, to 1 m, to 2 m and over; and those of 2 m and more at a wall of the
/// scene that holds ground, or not (what will be a steep face once closed). None is left where
/// a higher rank cut a lower one.
#[test]
#[ignore = "a count over the baked scenes (M7_SCENES)"]
fn open_sides_of_the_baked_scenes() {
    let mut left = Vec::new();
    for name in SCENES {
        let (s, t) = baked(name);
        let holds = [wall::RETAINING, wall::HEADWALL, wall::RAIL, wall::TERRACE];
        let walls: Vec<_> = s.walls.iter().filter(|w| holds.contains(&w.kind)).collect();
        // (a wall within 2 m, one cell: where the slope beside the cut is)
        let walled = |at: [f64; 3]| {
            let near = |w: &&crate::format::Wall| {
                w.pts.windows(2).any(|p| {
                    let ([a, b], q) = ([p[0], p[1]], [at[0], at[2]]);
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let e = [q[0] - a[0], q[1] - a[1]];
                    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-18);
                    let u = ((d[0] * e[0] + d[1] * e[1]) / l2).clamp(0.0, 1.0);
                    (e[0] - u * d[0]).hypot(e[1] - u * d[1]) < CELL
                })
            };
            walls.iter().any(near)
        };
        let all: Vec<Open> = each(&keys(&t), |&k| open(&t, k))
            .into_iter()
            .flatten()
            .collect();
        let bin = |s: f64| [0.2, 1.0, 2.0].iter().filter(|&&b| s >= b).count();
        let mut sums: BTreeMap<(Why, usize, usize), [f64; 4]> = BTreeMap::new();
        let mut whys: BTreeMap<Why, [f64; 4]> = BTreeMap::new();
        let mut high = [0.0; 2];
        for o in &all {
            sums.entry((o.why, o.upper, o.lower)).or_default()[bin(o.step)] += o.len;
            whys.entry(o.why).or_default()[bin(o.step)] += o.len;
            if o.why == Why::Cut && o.step >= 2.0 {
                high[walled(o.at) as usize] += o.len;
            }
        }
        println!("COUNT {name} | why | upper over lower | m of 2-20 cm | 20 cm-1 m | 1-2 m | 2 m and more");
        let row = |v: &[f64; 4]| v.map(|m| format!("{m:.1}")).join(" | ");
        for (w, v) in &whys {
            println!("COUNT {name} | {w:?} | all | {}", row(v));
        }
        for ((w, u, l), v) in &sums {
            let l = KINDS.get(*l).unwrap_or(&"nothing");
            println!("COUNT {name} | {w:?} | {} over {l} | {}", KINDS[*u], row(v));
        }
        println!("COUNT {name}: of the cuts' 2 m and more, {:.0} m at a wall that holds ground, {:.0} m on open slope", high[1], high[0]);
        let mut cut: Vec<&Open> = all.iter().filter(|o| o.why == Why::Cut).collect();
        cut.sort_by(|a, b| b.step.total_cmp(&a.step));
        for o in cut.iter().take(10) {
            println!(
                "COUNT {name}: {:.2} m at ({:.2}, {:.2}, {:.2}), {} over {}",
                o.step, o.at[0], o.at[1], o.at[2], KINDS[o.upper], KINDS[o.lower]
            );
        }
        if !cut.is_empty() {
            let m: f64 = cut.iter().map(|o| o.len).sum();
            left.push(format!("{name}: {m:.1} m"));
        }
    }
    assert!(
        left.is_empty(),
        "open where a higher rank cut a lower one: {left:?}"
    );
}

/// Where a car on the carriageway or its verge meets a wall of the ground: the ground's faces
/// too steep to be ground to a body that reach over the road's own width, 10 cm to 1.5 m over
/// it (a car's floor and its height; assumed), every half metre of every road. One line per
/// stretch: what the count before the change does not have is new.
#[test]
#[ignore = "a list over the baked scenes (M7_SCENES)"]
fn steep_faces_over_the_roads() {
    for name in SCENES {
        let (_, t) = baked(name);
        let roads: Vec<usize> = (0..t.road_count()).collect();
        let lines = each(&roads, |&ri| {
            let len = t.road_length(ri);
            let s0 = t.samples(ri)[0].s;
            let mut met: Vec<(f64, f64, f64, f64)> = Vec::new();
            for s in (0..(2.0 * len) as usize).map(|j| s0 + 0.5 * j as f64) {
                if t.in_structure(ri, s) {
                    continue;
                }
                let (seg, u) = t.seg_at(ri, s);
                let lat = t.lateral(ri, seg, u);
                let (l, r) = (-lat.formation(-1.0), lat.formation(1.0));
                let [c, a, b] = [0.0, l, r].map(|d| t.point(ri, seg, u, d));
                let w = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                let n = [(b[0] - a[0]) / w, (b[1] - a[1]) / w];
                let y = t.design_y(ri, s, 0.0);
                let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
                let (z0, z1) = (a[1].min(b[1]), a[1].max(b[1]));
                t.solids(x0, x1, z0, z1, |m| {
                    let q = m.corners();
                    let (e, f) = (
                        [0, 1, 2].map(|i| q[1][i] - q[0][i]),
                        [0, 1, 2].map(|i| q[2][i] - q[0][i]),
                    );
                    let up = e[2] * f[0] - e[0] * f[2];
                    let (g, h) = (e[1] * f[2] - e[2] * f[1], e[0] * f[1] - e[1] * f[0]);
                    let size = (up * up + g * g + h * h).sqrt();
                    let top = q[0][1].max(q[1][1]).max(q[2][1]);
                    let low = q[0][1].min(q[1][1]).min(q[2][1]);
                    let over = top > y + 0.1 && low < y + 1.5;
                    if m.tri.stands || !over || up.abs() >= FACE_STEEP * size {
                        return;
                    }
                    // (its corners, its sides' middles and its own)
                    let mid = |i: usize, j: usize| [0, 1, 2].map(|c| 0.5 * (q[i][c] + q[j][c]));
                    let own = [0, 1, 2].map(|c| (q[0][c] + q[1][c] + q[2][c]) / 3.0);
                    for v in [q[0], q[1], q[2], mid(0, 1), mid(1, 2), mid(2, 0), own] {
                        let k = [v[0] - c[0], v[2] - c[1]];
                        let (d, along) = (k[0] * n[0] + k[1] * n[1], k[0] * n[1] - k[1] * n[0]);
                        if along.abs() <= 0.25 && d > l + 0.01 && d < r - 0.01 && v[1] > y + 0.1 {
                            met.push((s, d, v[1] - y, top - low));
                        }
                    }
                });
            }
            let runs = met.chunk_by(|a, b| b.0 - a.0 <= 2.0).map(|run| {
                let w = run.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
                let p = t.road_point(ri, w.0, w.1).0;
                format!(
                    "STEEP {name} road {ri} s {:.1} to {:.1}: {:.2} m up, face {:.2} m high, {:.2} m off the middle at ({:.2}, {:.2})",
                    run[0].0, run[run.len() - 1].0, w.2, w.3, w.1, p[0], p[1]
                )
            });
            runs.collect::<Vec<_>>()
        });
        let lines: Vec<_> = lines.into_iter().flatten().collect();
        lines.iter().for_each(|l| println!("{l}"));
        println!("STEEP {name}: {} stretches", lines.len());
    }
}

/// How long a piece takes to build with its borders and how long a reading takes, along each
/// scene's main road: the least of 5 and of 7.
#[test]
#[ignore = "a measurement (M7_SCENES), on a quiet machine"]
fn closed_ground_cost() {
    use std::{hint::black_box, time::Instant};
    for name in SCENES {
        let (s, t) = baked(name);
        let len = t.road_length(0);
        let at: Vec<[f64; 2]> = (0..12)
            .map(|j| t.road_point(0, len * (j as f64 + 0.5) / 12.0, 0.0).0)
            .collect();
        let mut least = vec![f64::INFINITY; at.len()];
        let mut faces = 0;
        for _ in 0..5 {
            let t = SceneTerrain::new(&s);
            faces = 0;
            for (l, p) in least.iter_mut().zip(&at) {
                let t0 = Instant::now();
                faces += t.piece(key_of(p[0], p[1])).unwrap().tris.len();
                *l = l.min(t0.elapsed().as_secs_f64() * 1e3);
            }
        }
        let sum: f64 = least.iter().sum();
        println!(
            "BUILD {name}: {:.2} ms a piece ({} pieces, {faces} faces)",
            sum / at.len() as f64,
            at.len()
        );
        for (what, off) in [
            ("on the road", 0.0),
            ("at its edge", 4.0),
            ("beside it", 12.0),
        ] {
            let q: Vec<[f64; 2]> = (0..20_000)
                .map(|j| {
                    let along = len * (0.05 + 0.9 * (j as f64 * 0.618_034).fract());
                    let d = off + 2.0 * ((j as f64 * 0.754_878).fract() - 0.5);
                    t.road_point(0, along, d).0
                })
                .collect();
            let mut ns = f64::INFINITY;
            for _ in 0..7 {
                let t0 = Instant::now();
                for p in &q {
                    black_box(t.reading(black_box(p[0]), p[1], f64::INFINITY));
                }
                ns = ns.min(t0.elapsed().as_secs_f64() * 1e9 / q.len() as f64);
            }
            println!("READ {name}, {what}: {ns:.1} ns");
        }
    }
}
