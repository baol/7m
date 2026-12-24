//! Things stand on the ground as the game makes it. Everything the baker places reads its
//! spot and a first height while the scene is still being made; what is made after it (the
//! earth behind a later wall, a kerbed pavement, the railway's bed) can bury it or leave it
//! in the air. So, two steps:
//!
//! - [`Spots`], used while signs are placed: a sign's spot is clear of every wall and not in
//!   the earth behind one, where there is such a spot on its road;
//! - [`stand`], the bake's last step: the height of every rail, barrier, sign and tree is read
//!   again from the finished scene, as the game reads it (`SceneTerrain::level_height`), and a
//!   wall's foot in the air is brought down to it.

use super::index::SegIndex;
use super::line::P2;
use crate::format::{prop, wall, Line3, Scene, Wall};
use crate::terrain::SceneTerrain;

/// Room between a sign's post and a wall's face [m] (`features::no_exit_signs` keeps the
/// same).
const CLEAR: f64 = 0.2;
/// A verge this much under the earth a wall holds is behind the wall, not beside the road:
/// a sign or a rail there would stand on the wall's top [m] (a choice; less is a ramp of
/// earth the thing is lifted onto).
const BEHIND: f64 = 0.3;
/// A wall's foot higher than this over all the ground at it hangs in the air [m] (a choice,
/// well inside the 4 cm the standing test allows).
const HANGS: f64 = 0.01;
/// The shortest piece of guard rail left beside a wall [m] (a choice: two posts' bays).
const RAIL_LEFT: f64 = 8.0;

/// The walls that stand up out of the ground: all but pavement slabs and tunnels' bores.
struct Walls<'a> {
    walls: Vec<&'a Wall>,
    idx: SegIndex,
    reach: f64,
}

impl<'a> Walls<'a> {
    fn of(walls: &'a [Wall]) -> Walls<'a> {
        let walls: Vec<&Wall> = walls.iter().filter(|w| !matches!(w.kind, wall::KERB | wall::BORE) && w.pts.len() > 1).collect();
        let reach = walls.iter().map(|w| 0.5 * w.thick).fold(0.0, f64::max);
        Walls { idx: SegIndex::new(walls.iter().map(|w| w.pts.clone()).collect(), 16.0), walls, reach }
    }

    /// Whether a wall within `gap` of `p` has its foot and top for which `at` holds.
    fn any(&self, p: P2, gap: f64, at: impl Fn(&Wall, f64, f64) -> bool) -> bool {
        self.idx.near(p, self.reach + gap).iter().any(|n| {
            let w = self.walls[n.line];
            let on = |v: &[f64]| v[n.seg] + n.t * (v[n.seg + 1] - v[n.seg]);
            n.d <= 0.5 * w.thick + gap && at(w, on(&w.foot), on(&w.top))
        })
    }

    /// Whether a thing standing at `p` on level `y` would be in a wall, or within `gap` of
    /// its face (a wall wholly under that level, or on a deck over it, is not in the way).
    fn hit(&self, p: P2, y: f64, gap: f64) -> bool {
        self.any(p, gap, |_, foot, top| top > y + 0.1 && foot < y + 2.0)
    }
}

/// Where a sign may stand: beside its road, clear of the scene's walls.
pub struct Spots<'a> {
    t: &'a SceneTerrain,
    walls: Walls<'a>,
}

impl<'a> Spots<'a> {
    /// `t`: the terrain of a scene with these `walls`, every one of them made.
    pub fn new(t: &'a SceneTerrain, walls: &'a [Wall]) -> Spots<'a> {
        Spots { t, walls: Walls::of(walls) }
    }

    pub fn free(&self, p: P2) -> bool {
        let y = self.t.height_at_bare(p[0], p[1]);
        self.t.height_at(p[0], p[1]) - y <= BEHIND && !self.walls.hit(p, y, CLEAR)
    }
}

/// The ground the game makes at (x, z) for a thing now at `y`: asked again from the level
/// found, since ground just over a thing may lie under more.
fn level(t: &SceneTerrain, x: f64, z: f64, y: f64) -> f64 {
    let mut y = y;
    for _ in 0..4 {
        let g = t.level_height(x, z, y);
        if (g - y).abs() < 1e-6 {
            break;
        }
        y = g;
    }
    y
}

/// The feet of walls that hang in the air brought down to the ground: a wall that holds
/// ground grows down to the lowest ground at it, a free-standing one comes down whole and
/// keeps its height. A wall standing on another (a rail post on a boardwalk's planks) stays.
/// Returns how many points moved and the furthest.
fn walls_down(scene: &mut Scene) -> (usize, f64) {
    let t = SceneTerrain::new(scene);
    t.set_roughness(0.0);
    let all = Walls::of(&scene.walls);
    let mut moves: Vec<(usize, usize, f64, bool)> = Vec::new();
    for (i, w) in scene.walls.iter().enumerate().filter(|(_, w)| !matches!(w.kind, wall::BORE | wall::RAILING) && w.pts.len() > 1) {
        for (j, p) in w.pts.iter().enumerate() {
            let (a, b) = (w.pts[j.max(1) - 1], w.pts[j.max(1)]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let beside = 0.5 * w.thick + 0.15;
            let g = [-beside, 0.0, beside].map(|d| t.level_height(p[0] + d * nr[0], p[1] + d * nr[1], w.foot[j]));
            let (lo, hi) = g.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
            if w.foot[j] - hi <= HANGS || all.any(*p, 0.0, |o, _, top| !std::ptr::eq(o, w) && (top - w.foot[j]).abs() < BEHIND) {
                continue;
            }
            let grows = wall::holds_ground(w.kind) || matches!(w.kind, wall::HEADWALL | wall::TERRACE | wall::KERB);
            moves.push((i, j, if grows { lo } else { hi }, grows));
        }
    }
    let mut far: f64 = 0.0;
    for &(i, j, y, grows) in &moves {
        let w = &mut scene.walls[i];
        let d = w.foot[j] - y;
        far = far.max(d);
        w.foot[j] = y;
        if !grows {
            w.top[j] -= d;
        }
    }
    (moves.len(), far)
}

/// The runs of `pts` for whose points `free` holds.
fn runs(pts: &[[f64; 3]], free: impl Fn(&[f64; 3]) -> bool) -> Vec<Vec<[f64; 3]>> {
    pts.chunk_by(|a, b| free(a) == free(b)).filter(|r| free(&r[0]) && r.len() > 1).map(<[_]>::to_vec).collect()
}

fn length(pts: &[[f64; 3]]) -> f64 {
    pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).sum()
}

/// Every wall's foot, rail, barrier, prop and tree of the finished scene set on the ground
/// the game makes of it, the road's roughness left out. A guard rail stops where it would
/// run in a wall or in the earth behind one, an end barrier likewise. Returns the report.
pub fn stand(scene: &mut Scene) -> Vec<String> {
    let (feet, far) = walls_down(scene);
    let t = SceneTerrain::new(scene);
    t.set_roughness(0.0);
    let walls = Walls::of(&scene.walls);
    let free = |p: &[f64; 3]| t.level_height(p[0], p[2], p[1]) - t.level_height_bare(p[0], p[2], p[1]) <= BEHIND && !walls.hit([p[0], p[2]], p[1], 0.0);
    let total = |ls: &[Line3]| ls.iter().map(|l| length(&l.pts)).sum::<f64>();
    let before = [total(&scene.rails), total(&scene.barriers)];
    let rails: Vec<Line3> = scene.rails.iter().flat_map(|l| if l.pts.iter().all(free) { vec![l.pts.clone()] } else { runs(&l.pts, free).into_iter().filter(|r| length(r) >= RAIL_LEFT).collect() }).map(|pts| Line3 { pts }).collect();
    // (a barrier keeps its longest clear run: it closes the road up to the wall)
    let barriers: Vec<Line3> = scene.barriers.iter().map(|l| Line3 { pts: runs(&l.pts, free).into_iter().max_by(|a, b| length(a).total_cmp(&length(b))).unwrap_or_else(|| l.pts.clone()) }).collect();
    drop(walls);
    let mut moved: Vec<(&str, usize, f64)> = Vec::new();
    let mut set = |what: &'static str, ds: Vec<f64>| {
        let n = ds.iter().filter(|d| d.abs() > 0.04).count();
        moved.push((what, n, ds.iter().fold(0.0, |a: f64, d| if d.abs() > a.abs() { *d } else { a })));
    };
    let up = |p: &mut [f64; 3]| {
        let y = level(&t, p[0], p[2], p[1]);
        let d = y - p[1];
        p[1] = y;
        d
    };
    scene.rails = rails;
    scene.barriers = barriers;
    set("rail points", scene.rails.iter_mut().flat_map(|l| l.pts.iter_mut()).map(up).collect());
    set("barrier points", scene.barriers.iter_mut().flat_map(|l| l.pts.iter_mut()).map(up).collect());
    // (a boat afloat, `value` 4 and over, lies on the water)
    set("signs and other props", scene.props.iter_mut().filter(|p| p.kind != prop::BOAT || p.value < 4.0).map(|p| up(&mut p.p)).collect());
    set(
        "trees",
        scene
            .trees
            .iter_mut()
            .map(|q| {
                let mut p = q.p.map(f64::from);
                let d = up(&mut p);
                q.p[1] = p[1] as f32;
                d
            })
            .collect(),
    );
    let mut rep = vec![format!(
        "things set on the finished ground: {feet} points of walls' feet hanging in the air brought down (up to {far:.2} m); {:.0} m of guard rail and {:.0} m of end barrier in walls or the earth behind them left out",
        before[0] - total(&scene.rails),
        before[1] - total(&scene.barriers)
    )];
    rep.extend(moved.iter().map(|(what, n, d)| format!("  {what} moved by more than 4 cm: {n} (the furthest {d:+.2} m)")));
    drop(t);
    round_heights(scene);
    rep
}

/// Every height of a made thing (and a culvert's ends, which its height sets) to a hundredth
/// of a millimetre. A height read from the ground is measured from the corner of the ground
/// read, and its last digits (some 1e-12 m) change with that corner: a brick baked alone keeps
/// the bytes it has in the whole scene.
fn round_heights(s: &mut Scene) {
    // (+ 0.0: no negative zero, whose bytes are others)
    let r = |v: &mut f64| *v = (*v * 1e5).round() / 1e5 + 0.0;
    s.walls.iter_mut().flat_map(|w| w.foot.iter_mut().chain(&mut w.top)).for_each(r);
    s.buildings.iter_mut().flat_map(|b| [&mut b.foot, &mut b.floor, &mut b.height, &mut b.roof_h]).for_each(r);
    s.props.iter_mut().for_each(|p| r(&mut p.p[1]));
    for c in s.structures.iter_mut().filter(|c| c.kind == crate::format::StructKind::Culvert) {
        c.s.iter_mut().chain([&mut c.height]).for_each(r);
    }
    s.scenery.iter_mut().flat_map(|c| c.pts.iter_mut().map(|p| &mut p[1]).chain([&mut c.height])).for_each(r);
    let lines = s.rails.iter_mut().chain(&mut s.barriers).chain(&mut s.railway).chain(&mut s.minor);
    lines.flat_map(|l| l.pts.iter_mut()).for_each(|p| r(&mut p[1]));
}

#[cfg(test)]
mod tests {
    use super::super::features::tests::scene;
    use super::*;
    use crate::format::{Prop, Tree};

    /// The test scene with a wall 1.5 m high along the main road's south side from x = -60 to
    /// -20, the ground behind it up at its top.
    fn walled() -> Scene {
        let mut s = scene();
        let up: Vec<(usize, usize)> = (0..=100).flat_map(|k| (0..=100).map(move |i| (i, k))).filter(|&(i, k)| (-60.0..=-20.0).contains(&(-100.0 + 2.0 * i as f64)) && (6.0..=30.0).contains(&(-100.0 + 2.0 * k as f64))).collect();
        for (i, k) in up {
            s.grid.fine.set(i, k, 11.5);
        }
        let pts: Vec<P2> = (0..=20).map(|i| [-60.0 + 2.0 * i as f64, 4.2]).collect();
        s.walls.push(Wall { foot: vec![9.7; pts.len()], top: vec![11.5; pts.len()], pts, thick: 0.4, kind: wall::RETAINING });
        s
    }

    #[test]
    fn a_spot_in_a_wall_or_the_earth_behind_it_is_not_free() {
        let s = walled();
        let t = SceneTerrain::new(&s);
        let spots = Spots::new(&t, &s.walls);
        assert!(t.height_at(-40.0, 5.0) - t.height_at_bare(-40.0, 5.0) > BEHIND, "the scene has earth behind its wall");
        assert!(!spots.free([-40.0, 4.3]) && !spots.free([-40.0, 5.0]));
        assert!(spots.free([20.0, 4.3]) && spots.free([-40.0, -4.3]));
    }

    #[test]
    fn everything_stands_on_the_finished_ground() {
        let mut s = walled();
        let line = |z: f64| Line3 { pts: (0..=60).map(|i| [-80.0 + 2.0 * i as f64, 10.0, z]).collect() };
        // A rail through the earth behind the wall, one on the other side of the road.
        s.rails = vec![line(5.0), line(-3.9)];
        s.barriers = vec![Line3 { pts: (0..=9).map(|i| [-40.0, 10.0, -4.0 + i as f64]).collect() }];
        s.props = vec![Prop { kind: prop::STOP, p: [-40.0, 9.0, 5.0], yaw: 0.0, value: 0.0 }, Prop { kind: prop::BOAT, p: [50.0, 3.0, 50.0], yaw: 0.0, value: 5.0 }];
        s.trees = vec![Tree { p: [50.0, 12.0, 50.0], height: 4.0, kind: 0 }];
        // A free wall and one that holds ground, both a metre in the air.
        for (z, kind) in [(60.0, wall::FREE), (70.0, wall::RETAINING)] {
            s.walls.push(Wall { pts: vec![[40.0, z], [50.0, z]], foot: vec![11.0; 2], top: vec![12.0; 2], thick: 0.3, kind });
        }
        stand(&mut s);
        let t = SceneTerrain::new(&s);
        t.set_roughness(0.0);
        for p in s.rails.iter().chain(&s.barriers).flat_map(|l| &l.pts).chain([&s.props[0].p]) {
            assert!((p[1] - t.level_height(p[0], p[2], p[1])).abs() < 1e-3, "{p:?}");
        }
        assert_eq!(s.props[1].p[1], 3.0, "a boat afloat stays on the water");
        assert!((s.trees[0].p[1] - 10.0).abs() < 1e-3);
        // The last digits a height takes from where the ground read begins are not stored.
        let mut near = s.clone();
        near.walls[0].top[0] += 2e-12;
        near.rails[0].pts[0][1] -= 1e-12;
        round_heights(&mut near);
        assert!(near.to_bytes() == s.to_bytes());
        assert_eq!(s.rails.len(), 3, "the first rail in two pieces, before and after the wall");
        assert!(s.rails[..2].iter().flat_map(|l| &l.pts).all(|p| p[0] <= -60.0 || p[0] >= -20.0));
        assert_eq!(s.rails[2].pts.len(), 61);
        assert!(s.barriers[0].pts.len() > 4 && s.barriers[0].pts.iter().all(|p| p[2] < 4.1), "{:?}", s.barriers[0].pts);
        let (free, holds) = (&s.walls[1], &s.walls[2]);
        assert!((free.foot[0] - 10.0).abs() < 1e-3 && (free.top[0] - 11.0).abs() < 1e-3, "{free:?}");
        assert!((holds.foot[0] - 10.0).abs() < 1e-3 && holds.top[0] == 12.0, "{holds:?}");
        // A second pass has nothing left to do.
        let once = s.clone();
        stand(&mut s);
        assert_eq!(s.walls, once.walls);
        assert_eq!(s.rails.len(), once.rails.len());
    }
}
