//! The faces that have moved: felt and met where they are, on both sides of a piece's
//! border, with the answers of the way before (`Old`: every face that bends moved
//! with its nodes at each reading, kept here to compare with).

use super::moved::Block;
use super::*;
use crate::format::{CoverGrid, Grid, Line3, RoughSpec, Scene};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Flat paved ground at height 0, 1.2 km each way, and guard rails along `lines`.
fn ground_with(lines: &[Vec<[f64; 3]>]) -> SceneTerrain {
    SceneTerrain::new(&scene_with(lines))
}

pub(super) fn scene_with(lines: &[Vec<[f64; 3]>]) -> Scene {
    const HALF: f64 = 1200.0;
    const STEP: f64 = 8.0;
    let n = (2.0 * HALF / STEP) as usize + 1;
    Scene {
        name: "rails".into(),
        title: String::new(),
        attribution: vec![],
        notes: vec![],
        zone: 33,
        origin_utm: [0.0; 2],
        origin_latlon: [0.0; 2],
        start: [0.0; 3],
        sea_level: -100.0,
        drawing: 0,
        waters: vec![],
        water: Default::default(),
        grid: Grid::dense(-HALF, -HALF, STEP, n, n, vec![0.0; n * n]),
        cover: CoverGrid::dense(-HALF, -HALF, STEP, n, n, vec![Cover::Paved as u8; n * n]),
        roads: vec![],
        rails: lines.iter().map(|l| Line3 { pts: l.clone() }).collect(),
        barriers: vec![],
        railway: vec![],
        minor: vec![],
        trees: vec![],
        structures: vec![],
        patches: vec![],
        islands: vec![],
        paint: vec![],
        buildings: vec![],
        walls: vec![],
        props: vec![],
        scenery: vec![],
        bridge_groups: vec![],
        places: vec![],
        panorama: Default::default(),
        rough: RoughSpec {
            seed: 1,
            gd0: 0.0,
            patches_per_km: 0.0,
        },
        world: Default::default(),
    }
}

/// A straight line along x at `z`, a point every metre.
fn along_x(x0: f64, x1: f64, z: f64) -> Vec<[f64; 3]> {
    let n = (x1 - x0).round() as usize;
    (0..=n)
        .map(|k| [x0 + (x1 - x0) * k as f64 / n as f64, 0.0, z])
        .collect()
}

/// Line `line` pushed to `peak` at node `k`, falling by 0.2 m a metre either side (the
/// contact's spread).
fn dent(t: &SceneTerrain, line: u32, k: usize, peak: f64) -> Vec<Push> {
    let l = &t.world().rails[line as usize];
    (0..l.len())
        .filter_map(|j| {
            let s = (l.pts[j][0] - l.pts[k][0]).hypot(l.pts[j][2] - l.pts[k][2]);
            let d = peak.abs() - 0.2 * s;
            (d > 0.0 && k.abs_diff(j) < 60).then_some(Push {
                line,
                node: j,
                to: peak.signum() * d,
            })
        })
        .collect()
}

/// The node of line 0 nearest x = `x`.
fn node_at(t: &SceneTerrain, x: f64) -> usize {
    let l = &t.world().rails[0];
    (0..l.len())
        .min_by(|&a, &b| (l.pts[a][0] - x).abs().total_cmp(&(l.pts[b][0] - x).abs()))
        .unwrap()
}

/// The way before the list of moved faces: every face near a piece in its frame, moved with its
/// nodes as they stand now. Those faces, by piece (`None`: outside the world), until the next
/// push.
struct Old<'a> {
    t: &'a SceneTerrain,
    bent: BTreeMap<(i32, i32), Vec<([[f64; 3]; 3], Tri)>>,
}

impl<'a> Old<'a> {
    fn new(t: &'a SceneTerrain) -> Old<'a> {
        let bent = BTreeMap::new();
        Old { t, bent }
    }

    /// The faces that bend of piece `key`, where they are now: their corners in the world,
    /// and as the piece holds them.
    fn bent(&mut self, key: (i32, i32)) -> &[([[f64; 3]; 3], Tri)] {
        let t = self.t;
        self.bent.entry(key).or_insert_with(|| {
            let o = [key.0 as f64 * PIECE, key.1 as f64 * PIECE];
            // (it listed them 1.5 m around: further than they are pushed here)
            made_near(t, key, 2.0)
                .iter()
                .map(|s| {
                    let b = s.bend.unwrap();
                    let l = &t.world().rails[b.line as usize];
                    let s = make(o, s.p, s, plane_of(&s.p), false);
                    let mut q =
                        s.p.map(|v| [v[0] as f64 + o[0], v[1] as f64, v[2] as f64 + o[1]]);
                    for i in 0..3 {
                        let k = b.node[i] as usize;
                        q[i][0] += l.nl[k][0] * l.dent(k);
                        q[i][2] += l.nl[k][1] * l.dent(k);
                    }
                    let c = q.map(|v| [v[0] - o[0], v[1], v[2] - o[1]]);
                    let now = Tri {
                        p: c.map(|v| v.map(|c| c as f32)),
                        plane: plane_of(&c).map(|v| v as f32),
                        ..s
                    };
                    (q, now)
                })
                .collect()
        })
    }

    fn reading(&mut self, x: f64, z: f64, y: f64) -> Option<(f64, Surface)> {
        let key = key_of(x, z);
        let p = self.t.piece(key)?;
        let (i, k) = (((x - p.x0) / CELL) as usize, ((z - p.z0) / CELL) as usize);
        let (lx, lz) = ((x - p.x0) as f32, (z - p.z0) as f32);
        let (mut below, mut above, mut lowest) = (None, None, None);
        let still = p.cell(i, k).filter(|t| t.bend.is_none());
        for t in still.chain(self.bent(key).iter().map(|b| &b.1)) {
            if !t.solid || t.plane[0].is_nan() || !t.holds(lx, lz) {
                continue;
            }
            let h = t.plane[0] * lx + t.plane[1] * lz + t.plane[2];
            if !t.down && lowest.is_none_or(|b: (f32, Surface)| h < b.0) {
                lowest = Some((h, t.surface));
            }
            if h <= y as f32 {
                if !t.down && below.is_none_or(|b: (f32, Surface)| h > b.0) {
                    below = Some((h, t.surface));
                }
            } else if above.is_none_or(|b: (f32, bool, Surface)| h < b.0) {
                above = Some((h, t.down, t.surface));
            }
        }
        match above {
            Some((h, false, s)) => Some((h, s)),
            _ => below.or(lowest),
        }
        .map(|(h, s)| (h as f64, s))
    }

    /// The corners of the faces that bend over `b` ([x0, x1, z0, z1]), as bits, in order: of
    /// each piece under it, its own copies over its part of `b`.
    fn corners(&mut self, b: [f64; 4]) -> Vec<Corners> {
        let (lo, hi) = (key_of(b[0], b[2]), key_of(b[1], b[3]));
        let mut all = Vec::new();
        for key in (lo.0..=hi.0).flat_map(|i| (lo.1..=hi.1).map(move |k| (i, k))) {
            // (nothing is met outside the world)
            if self.t.piece(key).is_some() {
                let part = part_of(b, [key.0 as f64 * PIECE, key.1 as f64 * PIECE]);
                let faces = self.bent(key).iter().map(|f| f.0);
                all.extend(faces.filter(|q| over(q, part)));
            }
        }
        in_order(all.into_iter())
    }
}

type Corners = [[u64; 3]; 3];

fn in_order(q: impl Iterator<Item = [[f64; 3]; 3]>) -> Vec<Corners> {
    let mut q: Vec<Corners> = q.map(|q| q.map(|v| v.map(f64::to_bits))).collect();
    q.sort_unstable();
    q.dedup();
    q
}

/// Whether corners `q` meet the box `b` in the plan.
fn over(q: &[[f64; 3]; 3], b: [f64; 4]) -> bool {
    overlaps(bbox(&q.map(|v| [v[0], v[2]])), b)
}

/// The part of the box `b` over the piece with corner `o`, 0.1 mm short of its borders: a face
/// that ends on one is in either piece as its corners round there.
fn part_of(b: [f64; 4], o: [f64; 2]) -> [f64; 4] {
    const IN: f64 = 1e-4;
    [
        b[0].max(o[0] + IN),
        b[1].min(o[0] + PIECE - IN),
        b[2].max(o[1] + IN),
        b[3].min(o[1] + PIECE - IN),
    ]
}

/// The corners of the faces that bend `solids` gives over `b`, as bits, in order: of each
/// piece, the ones over its part of `b`.
fn corners_met(t: &SceneTerrain, b: [f64; 4]) -> Vec<Corners> {
    let mut all = Vec::new();
    t.solids(b[0], b[1], b[2], b[3], |m| {
        if m.tri.bend.is_some() && over(&m.corners(), part_of(b, m.o)) {
            all.push(m.corners());
        }
    });
    in_order(all.into_iter())
}

/// The faces of every line's nodes within 4 m of piece `key` that come within `g` of it, node
/// by node.
fn made_near(t: &SceneTerrain, key: (i32, i32), g: f64) -> Vec<Src> {
    let at = [key.0 as f64 * PIECE, key.1 as f64 * PIECE];
    let bb = |g: f64| [at[0] - g, at[0] + PIECE + g, at[1] - g, at[1] + PIECE + g];
    let mut all = Vec::new();
    for (li, l) in t.world().rails.iter().enumerate() {
        for k in 0..l.len() {
            let (q, b) = (l.pts[k], bb(4.0 + g));
            if q[0] >= b[0] && q[0] <= b[1] && q[2] >= b[2] && q[2] <= b[3] {
                all.extend(faces_of(li as u32, l, k..=k));
            }
        }
    }
    let b = bb(g);
    all.retain(|s| {
        let c = bbox(&s.p.map(|v| [v[0], v[2]]));
        c[1] >= b[0] && c[0] <= b[1] && c[3] >= b[2] && c[2] <= b[3]
    });
    all
}

/// The faces of piece `key` that bend are the ones its lines' nodes make, one node at a time
/// (`faces_of`): the same to the bit once rounded, none missing and none besides. How many.
fn all_made(t: &SceneTerrain, key: (i32, i32)) -> usize {
    let Some(p) = t.piece(key) else { return 0 };
    let o = [p.x0, p.z0];
    let name = |f: &Tri| {
        let b = f.bend.unwrap();
        let bits = |v: [f32; 3]| v.map(f32::to_bits);
        (b.line, b.node, f.p.map(bits), bits(f.plane), f.down, f.body)
    };
    let (mut held, mut made): (Vec<_>, Vec<_>) = (
        p.tris
            .iter()
            .filter(|f| f.bend.is_some())
            .map(name)
            .collect(),
        made_near(t, key, 0.0)
            .iter()
            .map(|s| name(&make(o, s.p, s, plane_of(&s.p), false)))
            .collect(),
    );
    held.sort_unstable();
    made.sort_unstable();
    assert!(
        held == made,
        "{key:?}: {} held, {} made",
        held.len(),
        made.len()
    );
    held.len()
}

/// The same numbers every run, in [0, 1).
struct Rolls(u64);

impl Rolls {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Readings round node `around` of line `line` as it stands now, and the faces a body meets
/// there (the upright ones too, which no reading lands on), against the old way, to the bit;
/// how many of the readings landed on the rail.
fn compare(t: &SceneTerrain, r: &mut Rolls, line: usize, around: usize, n: usize) -> usize {
    let l = &t.world().rails[line];
    let (mut old, mut on_it) = (Old::new(t), 0);
    for _ in 0..n {
        let k = (around as f64 + 30.0 * (r.next() - 0.5)).clamp(0.0, l.len() as f64 - 1.0) as usize;
        let d = l.dent(k) + if r.next() < 0.7 { 0.4 } else { 4.0 } * (r.next() - 0.5);
        let x = l.pts[k][0] + l.nl[k][0] * d + r.next() - 0.5;
        let z = l.pts[k][2] + l.nl[k][1] * d + r.next() - 0.5;
        let y = l.pts[k][1] + [-1.0, 0.1, 0.3, 0.6, 1.0, 5.0][(r.next() * 6.0) as usize];
        let bits = |a: Option<(f64, Surface)>| a.map(|a| (a.0.to_bits(), a.1));
        let (new, was) = (t.reading(x, z, y), old.reading(x, z, y));
        assert_eq!(
            bits(new),
            bits(was),
            "at ({x}, {z}), {y} m up: {new:?}, {was:?}"
        );
        // (a box of 1 m by 1 m, over a border too)
        let b = [x - 0.5, x + 0.5, z - 0.5, z + 0.5];
        assert_eq!(corners_met(t, b), old.corners(b), "met over {b:?}");
        on_it += new.is_some_and(|a| a.0 > l.pts[k][1] + 0.7) as usize;
    }
    on_it
}

/// Whether a solid face that bends is met at (x, z) now.
fn met(t: &SceneTerrain, x: f64, z: f64) -> bool {
    let mut any = false;
    t.solids(x - 0.3, x + 0.3, z - 0.3, z + 0.3, |m| {
        let b = bbox(&m.corners().map(|v| [v[0], v[2]]));
        any |= m.tri.bend.is_some()
            && b[0] <= x + 0.3
            && b[1] >= x - 0.3
            && b[2] <= z + 0.3
            && b[3] >= z - 0.3;
    });
    any
}

const TOP: f64 = RAIL_BEAM[1];

/// A rail's top is read at (x, z), standing on the ground's 0.
fn felt(t: &SceneTerrain, x: f64, z: f64) -> bool {
    let h = t.reading(x, z, 2.0).unwrap().0;
    assert!(h == 0.0 || (h - TOP).abs() < 0.06, "{h} at ({x}, {z})");
    h > 0.0
}

/// A node pushed 3 m, twice as far as a face was listed from where it was built: the rail is
/// felt and met there, and no longer where it stood.
#[test]
fn a_node_pushed_3_m_is_felt_and_met() {
    let t = ground_with(&[along_x(20.0, 80.0, 20.0)]);
    let k = node_at(&t, 50.0);
    assert!(felt(&t, 50.0, 20.0) && met(&t, 50.0, 20.0));
    t.push(&dent(&t, 0, k, 3.0));
    assert!(felt(&t, 50.0, 23.0), "not felt 3 m out");
    assert!(met(&t, 50.0, 23.0), "not met 3 m out");
    assert!(!felt(&t, 50.0, 20.0) && !met(&t, 50.0, 20.0), "still there");
    // (the ends stand as built)
    assert!(felt(&t, 21.0, 20.0) && met(&t, 21.0, 20.0));
}

/// A rail 2 m short of a piece's border pushed onto the border and past it: found from
/// either side.
#[test]
fn a_face_pushed_over_a_border_is_found_from_both_sides() {
    // (the border of the pieces (0, -1) and (0, 0) is z = 0)
    let t = ground_with(&[along_x(20.0, 80.0, -2.0)]);
    let k = node_at(&t, 50.0);
    t.push(&dent(&t, 0, k, 2.0));
    for z in [-0.06, -0.001, 0.0, 0.001, 0.06] {
        assert!(felt(&t, 50.0, z), "on the border, read at z = {z}");
    }
    assert!(met(&t, 50.0, -0.31) && met(&t, 50.0, 0.31));
    t.push(&dent(&t, 0, k, 5.0));
    assert!(
        felt(&t, 50.0, 3.0) && met(&t, 50.0, 3.0),
        "3 m past the border"
    );
    assert!(!felt(&t, 50.0, 0.0) && !felt(&t, 50.0, -2.0), "still there");
    // (and across a corner of four pieces, along and across)
    let t = ground_with(&[along_x(-30.0, 30.0, -1.0)]);
    t.push(&dent(&t, 0, node_at(&t, 0.0), 1.0));
    for x in [-0.2, 0.2] {
        for z in [-0.05, 0.05] {
            assert!(felt(&t, x, z), "({x}, {z}) by the corner");
        }
    }
}

/// A push over a border before the piece there is built, and one after: the same readings and
/// the same faces met, to the bit, and the push builds nothing.
#[test]
fn a_piece_built_after_a_push_is_the_same() {
    let lines = [
        along_x(20.0, 80.0, -2.0),
        (0..=60).map(|k| [100.0, 0.0, k as f64 - 40.0]).collect(),
    ];
    let (late, early) = (ground_with(&lines), ground_with(&lines));
    let keys = [(0, -1), (0, 0)];
    for key in keys {
        early.piece(key);
    }
    late.piece(keys[0]);
    for t in [&late, &early] {
        let built = t.world().built();
        t.push(&dent(t, 0, node_at(t, 50.0), 4.0));
        t.push(&dent(t, 1, 80, 3.0));
        assert_eq!(t.world().built(), built);
    }
    let mut r = Rolls(3);
    for _ in 0..20_000 {
        let (x, z) = (10.0 + 100.0 * r.next(), 24.0 * (r.next() - 0.5));
        let y = 1.5 * r.next();
        let bits = |t: &SceneTerrain| t.reading(x, z, y).map(|a| (a.0.to_bits(), a.1));
        assert_eq!(bits(&late), bits(&early), "at ({x}, {z}), {y} m up");
    }
    let faces = |t: &SceneTerrain| {
        let mut all = Vec::new();
        t.solids(10.0, 110.0, -12.0, 25.0, |m| {
            all.push((
                m.o.map(f64::to_bits),
                m.corners().map(|v| v.map(f64::to_bits)),
            ));
        });
        all
    };
    // (in the same order too)
    assert!(faces(&late) == faces(&early));
}

/// A line that leaves the world: its faces move as elsewhere, from either side of the end, and
/// nothing is read or met out there.
#[test]
fn a_line_that_leaves_the_world() {
    let t = ground_with(&[]);
    let end = (0..).find(|&k| t.piece((0, k)).is_none()).unwrap() as f64 * PIECE;
    let line = (0..=60)
        .map(|k| [50.0, 0.0, end - 30.0 + k as f64])
        .collect();
    let t = ground_with(&[line]);
    let w = t.world();
    assert!(t.piece((0, key_of(0.0, end).1)).is_none(), "the world grew");
    let k = (0..w.rails[0].len())
        .min_by(|&a, &b| {
            let d = |k: usize| (w.rails[0].pts[k][2] - end).abs();
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    // (its left normal is -x)
    t.push(&dent(&t, 0, k, 3.0));
    assert!(felt(&t, 47.05, end - 0.2) && met(&t, 47.05, end - 0.35));
    assert!(!felt(&t, 50.0, end - 0.2) && !met(&t, 50.0, end - 0.35));
    assert_eq!(t.reading(47.0, end + 0.2, 2.0), None);
    let mut out = 0;
    t.solids(40.0, 60.0, end + 0.1, end + 20.0, |_| out += 1);
    assert_eq!(out, 0);
    // (only the nodes out there pushed: those inside stay)
    w.straighten();
    let far = dent(&t, 0, k, 3.0).into_iter().filter(|p| p.node > k);
    t.push(&far.collect::<Vec<_>>());
    assert!(felt(&t, 50.0, end - 0.7) && !felt(&t, 47.0, end - 0.7));
}

/// Each moved face is drawn once, with the piece it stands over now.
#[test]
fn every_bending_face_is_drawn_once() {
    let t = ground_with(&[along_x(-60.0, 60.0, -2.0)]);
    let keys = [(-1, -1), (0, -1), (-1, 0), (0, 0)];
    let count = || {
        keys.map(|k| {
            t.piece(k);
            let mut n = 0;
            t.world().bending(k, |_| n += 1);
            n
        })
    };
    let before = count();
    t.push(&dent(&t, 0, node_at(&t, 20.0), 4.0));
    let after = count();
    assert_eq!(before.iter().sum::<i32>(), after.iter().sum::<i32>());
    assert_eq!((before[2], before[3]), (0, 0));
    assert!(after[3] > 0 && after[2] == 0, "{after:?}");
}

/// A rail at the world's end, pushed out of the world: nothing there is read, nothing fails,
/// and the rail comes back.
#[test]
fn a_rail_pushed_past_the_end_of_the_world() {
    let t = ground_with(&[]);
    // (the last piece's far side)
    let end = (0..).find(|&k| t.piece((0, k)).is_none()).unwrap() as f64 * PIECE;
    let t = ground_with(&[along_x(20.0, 80.0, end - 1.0)]);
    let k = node_at(&t, 50.0);
    let at = |z: f64| t.reading(50.0, z, 2.0).map(|r| r.0);
    let first = at(end - 1.0);
    for peak in [1.0, 3.0, 300.0] {
        t.push(&dent(&t, 0, k, peak));
        assert_eq!(at(end + 0.5), None);
        t.solids(40.0, 60.0, end - 5.0, end + 5.0, |_| ());
        assert!(t.height_near_y(50.0, end + 2.0, 2.0).is_finite());
    }
    t.world().straighten();
    assert_eq!(at(end - 1.0), first);
}

/// Up to 1.0 m of push every reading is the old way's to the bit, however the rail got there;
/// straight again, every reading is the first one's.
#[test]
fn readings_are_the_old_ones_to_the_bit() {
    // (a bend across the borders x = 0 and z = 0, and a straight one along a border)
    let bend = (0..=60)
        .map(|k| {
            let a = k as f64 * 0.025;
            [
                40.0 * a.sin() - 20.0,
                0.02 * k as f64,
                40.0 * a.cos() - 27.0,
            ]
        })
        .collect();
    let t = ground_with(&[bend, along_x(-40.0, 40.0, 255.5)]);
    let keys = (-1..=1).flat_map(|i| (-1..=1).map(move |k| (i, k)));
    let faces: usize = keys.map(|key| all_made(&t, key)).sum();
    assert!(faces > 2000, "{faces} faces that bend");
    let mut r = Rolls(7);
    let first: Vec<_> = (0..4000)
        .map(|_| {
            let l = &t.world().rails[(r.next() * 2.0) as usize];
            let p = l.pts[(r.next() * l.len() as f64) as usize];
            let q = [
                p[0] + r.next() - 0.5,
                p[2] + r.next() - 0.5,
                p[1] + 2.0 * r.next(),
            ];
            (q, t.reading(q[0], q[1], q[2]))
        })
        .collect();
    let mut on_it = 0;
    for step in 0..60 {
        let line = step % 2;
        let len = t.world().rails[line].len() as f64;
        let k = (r.next() * len) as usize;
        let peak = (r.next() * 2.0 - 1.0).clamp(-1.0, 1.0);
        if step % 3 != 2 {
            t.push(&dent(&t, line as u32, k, peak));
        } else {
            // (single nodes, some put back to where they were built)
            let to = if step % 6 == 2 { 0.0 } else { peak };
            t.push(&[Push {
                line: line as u32,
                node: k,
                to,
            }]);
        }
        on_it += compare(&t, &mut r, line, k, 1500);
    }
    assert!(
        on_it > 5000,
        "{on_it} readings on a rail: too few to say much"
    );
    t.world().straighten();
    for (q, a) in first {
        assert_eq!(t.reading(q[0], q[1], q[2]), a, "at {q:?}");
    }
}

/// Pushes made on one thread are read whole by another: the rail stands in one of the places
/// it was pushed to, never in two and never in none, no older than the count read before it,
/// and in the last place once the last push is made.
#[test]
fn another_thread_reads_a_push_whole() {
    let t = ground_with(&[along_x(20.0, 80.0, 20.0)]);
    let k = node_at(&t, 50.0);
    const PLACES: [f64; 3] = [0.5, 1.5, 2.5];
    const PUSHES: usize = 3000;
    let start = t.world().dents_made();
    t.push(&dent(&t, 0, k, PLACES[0]));
    // (its count since `start`, and the place it was found in after)
    let look = || {
        let made = (t.world().dents_made() - start) as usize;
        let mut at = [false; 3];
        // (one visit of the list: every place in the same `solids`)
        t.solids(49.9, 50.1, 19.0, 24.0, |m| {
            let q = m.corners();
            for (a, p) in at.iter_mut().zip(PLACES) {
                *a |= m.tri.bend.is_some_and(|b| b.node.contains(&(k as u32)))
                    && q.iter()
                        .any(|v| (v[2] - 20.0 - p).abs() < 0.13 && (v[0] - 50.0).abs() < 0.01);
            }
        });
        assert_eq!(at.iter().filter(|a| **a).count(), 1, "{at:?}");
        (made, at.iter().position(|a| *a).unwrap())
    };
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        let reader = s.spawn(|| {
            loop {
                let last = done.load(Ordering::Acquire);
                let (made, at) = look();
                // (the list may be one push ahead of the count, or more if the pushes went on)
                let after = (t.world().dents_made() - start) as usize;
                assert!(
                    (made..=after + 1).any(|n| (n - 1) % 3 == at),
                    "place {at} between the pushes {made} and {after}"
                );
                if last {
                    return (made, at);
                }
            }
        });
        for n in 1..PUSHES {
            t.push(&dent(&t, 0, k, PLACES[n % 3]));
        }
        done.store(true, Ordering::Release);
        let last = reader.join().unwrap();
        assert_eq!(last, (PUSHES, (PUSHES - 1) % 3), "after the last push");
    });
}

/// A node without a normal (a line that turns back on itself, a point listed three times)
/// stays where it is however far it is pushed, and its faces are still felt and met.
#[test]
fn a_node_without_a_normal_keeps_its_faces() {
    let mut l = along_x(20.0, 40.0, 20.0);
    l.extend([[40.0, 0.0, 20.0]; 2]);
    l.extend(along_x(41.0, 60.0, 20.0));
    l.extend(along_x(20.0, 60.0, 20.0).into_iter().rev().skip(1).take(20));
    let t = ground_with(&[l]);
    let r = &t.world().rails[0];
    let bare: Vec<usize> = (0..r.len()).filter(|&k| r.nl[k] == [0.0; 2]).collect();
    // (the point listed three times, and the turn at x = 60)
    assert_eq!(bare.len(), 2, "{bare:?}");
    let faces = || {
        let mut at = Vec::new();
        t.solids(19.0, 61.0, 19.0, 21.0, |m| {
            at.push(m.corners().map(|v| v.map(f64::to_bits)));
        });
        // (a face is met once per cell)
        at.sort_unstable();
        at.dedup();
        at
    };
    let read = || [39.9, 40.1, 59.7, 59.85].map(|x| t.reading(x, 20.0, 2.0));
    let (first, before) = (faces(), read());
    assert!(felt(&t, 59.85, 20.0) && felt(&t, 40.1, 20.0));
    for to in [1.0, -0.5] {
        let to: Vec<Push> = bare
            .iter()
            .map(|&node| Push { line: 0, node, to })
            .collect();
        t.push(&to);
        assert_eq!(read(), before);
        assert_eq!(faces(), first);
    }
}

/// A push renews what it touches and keeps the rest: every sheet and block it does not touch
/// is the one of the list before, and put back, all of its own is gone.
#[test]
fn a_push_renews_only_what_it_touches() {
    let t = ground_with(&[along_x(-1000.0, 1000.0, 20.0)]);
    for x in (-990..=990).step_by(20) {
        t.push(&dent(&t, 0, node_at(&t, x as f64), 0.5));
    }
    let blocks = || {
        let m = t.world().hand.held().expect("a list");
        let all: BTreeMap<_, _> = m
            .pieces
            .iter()
            .flat_map(|(key, sheet)| {
                let at = |(n, b): (usize, &Option<Arc<Block>>)| Some(((*key, n), b.clone()?));
                sheet.iter().enumerate().filter_map(at).collect::<Vec<_>>()
            })
            .collect();
        all
    };
    let before = blocks();
    let single = Push {
        line: 0,
        node: node_at(&t, 5.0),
        to: 0.7,
    };
    t.push(&[single]);
    let after = blocks();
    let new = after
        .iter()
        .filter(|(k, b)| before.get(k).is_none_or(|a| !Arc::ptr_eq(a, b)))
        .count();
    assert!(
        (1..=4).contains(&new),
        "{new} of {} blocks new",
        after.len()
    );
    assert!(before.len() > 100);
    for k in 0..t.world().rails[0].len() {
        t.push(&[Push {
            line: 0,
            node: k,
            to: 0.0,
        }]);
    }
    assert!(
        t.world().hand.held().is_none(),
        "nothing is dented any more"
    );
}

/// The same comparison on a baked scene's rails: `$M7_SCENES/busa.m7scene`.
#[test]
#[ignore = "needs a baked scene (M7_SCENES)"]
fn readings_are_the_old_ones_on_a_baked_scene() {
    let dir = std::env::var("M7_SCENES").expect("M7_SCENES");
    let s = Scene::load(&std::path::Path::new(&dir).join("busa.m7scene")).unwrap();
    let t = SceneTerrain::new(&s);
    let (mut r, mut on_it) = (Rolls(11), 0);
    for _ in 0..40 {
        let line = (r.next() * t.world().rails.len() as f64) as usize;
        let k = (r.next() * t.world().rails[line].len() as f64) as usize;
        let p = t.world().rails[line].pts[k];
        all_made(&t, key_of(p[0], p[2]));
        on_it += compare(&t, &mut r, line, k, 100);
        t.push(&dent(&t, line as u32, k, r.next() * 2.0 - 1.0));
        on_it += compare(&t, &mut r, line, k, 100);
    }
    println!("8000 readings beside rails of busa, {on_it} on a rail: the old ones to the bit");
}

/// How long the faces of one node take to make, and a push of a dent with them.
#[test]
#[ignore = "a measurement"]
fn faces_of_a_node_cost() {
    use std::{hint::black_box, time::Instant};
    let t = ground_with(&[along_x(-400.0, 400.0, 20.0)]);
    let l = &t.world().rails[0];
    let t0 = Instant::now();
    for k in 0..l.len() {
        black_box(faces_of(0, l, k..=k));
    }
    let us = t0.elapsed().as_secs_f64() * 1e6;
    println!("COST the faces of a node: {:.2} us", us / l.len() as f64);
    for deep in [0.5, 1.0, 3.0] {
        let to = dent(&t, 0, node_at(&t, 0.0), deep);
        let t0 = Instant::now();
        for _ in 0..200 {
            t.push(&to);
        }
        let us = t0.elapsed().as_secs_f64() * 1e6 / 200.0;
        println!("COST a push {deep} m deep, {} nodes: {us:.0} us", to.len());
        t.world().straighten();
    }
}
