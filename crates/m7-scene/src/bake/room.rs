//! Room for a car between the houses of an area that asks for it (`spec::Area::room`): an
//! old town whose lanes the map draws between house outlines closer together than a car is
//! wide (the owner's choice: "a bit of space so that a car can drive through when
//! necessary").
//!
//! The driven streets (`network::is_street`, or a link-class road; the caller leaves out
//! those mapped as tunnels or covered, which pass under their house as mapped) are cut to the
//! area, and round every segment of them lies a strip `clear` metres to either side with
//! round ends: the street builder's own clearance between a façade and the narrowest
//! carriageway (`street::MIN_HALF` + `street::VERGE` + `street::FACADE_GAP`).
//!
//! - **Buildings**: every footprint the strips reach loses what lies in them, by polygon
//!   subtraction (Greiner-Hormann, `difference`): a façade too near moves back, a house
//!   corner at a junction is rounded on the strip's radius, a street through a footprint (a
//!   passage the map does not tag as one) splits it, and a concave footprint may fall into
//!   several pieces, each a footprint of its own (same way id and tags: the same house
//!   either side). Nothing is added to a footprint. What is left under 3 m2 is no building. A
//!   strip wholly inside a footprint (a street mapped inside a house without reaching its
//!   walls) would make a hole, which a footprint cannot have: the footprint is kept as it is
//!   and counted (`enclosed`).
//! - **Barrier lines** (walls, gates, fences: OSM `barrier`, kerbs apart) lose what lies in
//!   the strips inside the area: a gate across a lane is left open.
//!
//! Changes stay inside the area and the strips' reach beyond its edge: a street is cut to
//! the area where its points, taken every `STREET_STEP`, leave it, so a footprint changes at
//! most `clear` + `STREET_STEP` outside the area's outline. This departs from the map on
//! purpose; the bake reports how many footprints and how much floor it took.

use super::input::Way;
use super::line::P2;

/// What `make_room` did.
#[derive(Debug, Default, PartialEq)]
pub struct Room {
    /// Footprints changed and kept (in one piece or more).
    pub trimmed: usize,
    /// Of those, the ones left in two pieces or more.
    pub split: usize,
    /// Footprints with nothing of 3 m2 or more left.
    pub removed: usize,
    /// Footprints with a strip wholly inside them, kept as they were.
    pub enclosed: usize,
    /// Footprints the subtraction could not take (degenerate after every try), kept as they
    /// were.
    pub failed: usize,
    /// Footprint area taken [m2].
    pub area: f64,
    /// The footprints split, by way id, with the middle of their outline.
    pub splits: Vec<(u64, P2)>,
    /// Barrier lines cut where they lie in the strips, and the length taken from them [m].
    pub barriers: usize,
    pub barrier_m: f64,
}

/// Step along a street while it is cut to the area [m] (a chosen figure): the street is
/// taken every `STREET_STEP` and the area's edge found by halving between two points either
/// side of it; a part of the area (or of the outside) narrower than this along the street,
/// between two points on the same side, is not seen.
const STREET_STEP: f64 = 0.5;
/// Step along a barrier line while its part in the strips is found [m]. A kept point is at
/// least `clear` from every street; between two kept points 5 cm apart the line comes no
/// nearer than `clear` less the sagitta of a 5 cm chord of the strip's round end (0.2 mm at
/// 1.45 m).
const BARRIER_STEP: f64 = 0.05;
/// Sides of a strip's round end (a half circle): drawn outside the circle (its vertices at
/// `clear / cos(PI / (2 * ARC))`), so a footprint is never left nearer than `clear`; at 6
/// sides a rounded corner stands up to 3.5 % of `clear` (5 cm) farther out than the circle.
const ARC: usize = 6;
/// What the subtraction leaves is cleaned (`clean`): a point within `CLEAN` of the line
/// through its neighbours goes [m] (what the micrometre moves leave)...
const CLEAN: f64 = 1e-4;
/// ...and a point within `MERGE` of the one kept before it [m]: the footprint loader's own
/// merge (`features::closed_ring`), done here so that the loader changes nothing more.
const MERGE: f64 = 0.05;
/// The strips are drawn this much wider than `clear` [m]: a point dropped by the merge moves
/// the outline by less than `MERGE`, the cleaning by less than `CLEAN`, so no wall is left
/// nearer than `clear` (`MERGE` and a millimetre over it).
pub const MARGIN: f64 = MERGE + 1e-3;
/// Smallest footprint kept [m2] (`features::building_shape` takes nothing smaller).
const MIN_AREA: f64 = 3.0;
/// Below this a parameter along an edge or a distance counts as zero in the subtraction
/// [m]: an intersection there is a touching, not a crossing, and the strip is moved by a
/// micrometre to make it one (`difference`).
const EPS: f64 = 1e-9;

fn ring_area(r: &[P2]) -> f64 {
    let n = r.len();
    0.5 * (0..n).map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1]).sum::<f64>()
}

fn closest(a: P2, b: P2, p: P2) -> P2 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    [a[0] + t * d[0], a[1] + t * d[1]]
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Point in ring (even-odd).
fn inside(r: &[P2], p: P2) -> bool {
    let mut c = false;
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            c = !c;
        }
    }
    c
}

/// The strip round segment a-b: `clear` to either side, round ends drawn outside their
/// circle (`ARC`), counter-clockwise.
fn strip(a: P2, b: P2, clear: f64) -> Vec<P2> {
    let l = dist(a, b).max(1e-12);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let n = [-u[1], u[0]];
    let th = u[1].atan2(u[0]);
    let d = std::f64::consts::PI / (2.0 * ARC as f64);
    let r_out = clear / d.cos();
    let mut out = Vec::with_capacity(2 * ARC + 4);
    // (right side a -> b, round b's end, left side b -> a, round a's end)
    out.push([a[0] - clear * n[0], a[1] - clear * n[1]]);
    out.push([b[0] - clear * n[0], b[1] - clear * n[1]]);
    for k in 0..ARC {
        let ang = th - std::f64::consts::FRAC_PI_2 + (2 * k + 1) as f64 * d;
        out.push([b[0] + r_out * ang.cos(), b[1] + r_out * ang.sin()]);
    }
    out.push([b[0] + clear * n[0], b[1] + clear * n[1]]);
    out.push([a[0] + clear * n[0], a[1] + clear * n[1]]);
    for k in 0..ARC {
        let ang = th + std::f64::consts::FRAC_PI_2 + (2 * k + 1) as f64 * d;
        out.push([a[0] + r_out * ang.cos(), a[1] + r_out * ang.sin()]);
    }
    out
}

/// What subtracting a strip left of a footprint.
#[derive(Debug)]
enum Diff {
    /// They do not meet.
    Unchanged,
    /// What is left (none: the footprint lay in the strip).
    Pieces(Vec<Vec<P2>>),
    /// The strip lies wholly inside the footprint (it would leave a hole).
    Enclosed,
    /// Every try met a degenerate case (the footprint is kept as it was, and counted).
    Failed,
}

/// A vertex of a ring in the subtraction's linked lists.
#[derive(Clone)]
struct V {
    p: P2,
    next: usize,
    prev: usize,
    /// An intersection's twin in the other ring's list.
    twin: usize,
    inter: bool,
    entry: bool,
    seen: bool,
}

/// Ring `a` less ring `b` (both simple; `b` convex here), by Greiner-Hormann: the crossing
/// points put in both rings, marked entering or leaving, and the outline walked from one to
/// the next, along `a` outside `b` and back along `b` inside `a`. Degenerate meetings (a
/// vertex on the other's edge, edges along each other) are made crossings by moving `b` a
/// micrometre or two, each try in another direction, as the method asks; at most eight
/// tries. `a` has no edge shorter than a micrometre (`make_room` cleans it first).
fn difference(a: &[P2], b: &[P2]) -> Diff {
    for k in 0..8 {
        let ang = k as f64 * 2.4;
        let m = if k == 0 { 0.0 } else { 1e-6 * (1.0 + 0.25 * k as f64) };
        let off = [m * ang.cos(), m * ang.sin()];
        let bb: Vec<P2> = b.iter().map(|p| [p[0] + off[0], p[1] + off[1]]).collect();
        if let Some(d) = try_difference(a, &bb) {
            return d;
        }
    }
    Diff::Failed
}

fn try_difference(a: &[P2], b: &[P2]) -> Option<Diff> {
    let (na, nb) = (a.len(), b.len());
    // Crossings: (edge of a, t along it, edge of b, u along it, point).
    let mut xs: Vec<(usize, f64, usize, f64, P2)> = Vec::new();
    for i in 0..na {
        let (p, q) = (a[i], a[(i + 1) % na]);
        for j in 0..nb {
            let (r, s) = (b[j], b[(j + 1) % nb]);
            let d1 = [q[0] - p[0], q[1] - p[1]];
            let d2 = [s[0] - r[0], s[1] - r[1]];
            let den = d1[0] * d2[1] - d1[1] * d2[0];
            let w = [r[0] - p[0], r[1] - p[1]];
            let t = (w[0] * d2[1] - w[1] * d2[0]) / if den.abs() < 1e-18 { 1e-18 } else { den };
            let u = (w[0] * d1[1] - w[1] * d1[0]) / if den.abs() < 1e-18 { 1e-18 } else { den };
            let l1 = (d1[0] * d1[0] + d1[1] * d1[1]).sqrt().max(1e-12);
            let l2 = (d2[0] * d2[0] + d2[1] * d2[1]).sqrt().max(1e-12);
            if den.abs() < 1e-18 {
                // (parallel: degenerate if on one line and overlapping)
                let off = (w[0] * d1[1] - w[1] * d1[0]).abs() / l1;
                if off < EPS {
                    let proj = |x: P2| ((x[0] - p[0]) * d1[0] + (x[1] - p[1]) * d1[1]) / (l1 * l1);
                    let (u0, u1) = (proj(r), proj(s));
                    if u0.max(u1) > -EPS && u0.min(u1) < 1.0 + EPS {
                        return None;
                    }
                }
                continue;
            }
            let (te, ue) = (EPS / l1, EPS / l2);
            let near = |x: f64, e: f64| x.abs() < e || (x - 1.0).abs() < e;
            if (-te..=1.0 + te).contains(&t) && (-ue..=1.0 + ue).contains(&u) {
                if near(t, te) || near(u, ue) {
                    return None;
                }
                xs.push((i, t, j, u, [p[0] + t * d1[0], p[1] + t * d1[1]]));
            }
        }
    }
    if xs.is_empty() {
        return Some(if inside(b, a[0]) {
            Diff::Pieces(Vec::new())
        } else if inside(a, b[0]) {
            Diff::Enclosed
        } else {
            Diff::Unchanged
        });
    }
    // The lists: a's vertices with its crossings in order along each edge, then b's.
    let mut v: Vec<V> = Vec::new();
    let mk = |p: P2, inter: bool| V { p, next: 0, prev: 0, twin: usize::MAX, inter, entry: false, seen: false };
    let mut a_order: Vec<usize> = Vec::new();
    let mut x_in_a = vec![0usize; xs.len()];
    for i in 0..na {
        a_order.push(v.len());
        v.push(mk(a[i], false));
        let mut on: Vec<usize> = (0..xs.len()).filter(|&k| xs[k].0 == i).collect();
        on.sort_by(|&x, &y| xs[x].1.total_cmp(&xs[y].1));
        for k in on {
            x_in_a[k] = v.len();
            a_order.push(v.len());
            v.push(mk(xs[k].4, true));
        }
    }
    let mut b_order: Vec<usize> = Vec::new();
    for j in 0..nb {
        b_order.push(v.len());
        v.push(mk(b[j], false));
        let mut on: Vec<usize> = (0..xs.len()).filter(|&k| xs[k].2 == j).collect();
        on.sort_by(|&x, &y| xs[x].3.total_cmp(&xs[y].3));
        for k in on {
            let ia = x_in_a[k];
            let ib = v.len();
            v.push(mk(xs[k].4, true));
            v[ia].twin = ib;
            v[ib].twin = ia;
            b_order.push(ib);
        }
    }
    for order in [&a_order, &b_order] {
        let n = order.len();
        for k in 0..n {
            v[order[k]].next = order[(k + 1) % n];
            v[order[k]].prev = order[(k + n - 1) % n];
        }
    }
    // Entering or leaving: for a less b, a is walked backwards where it would enter b (its
    // flags start from whether its first vertex is in b, flipped), b forwards.
    let mut fwd = !inside(b, a[0]) ^ true;
    for &k in &a_order {
        if v[k].inter {
            v[k].entry = fwd;
            fwd = !fwd;
        }
    }
    let mut fwd = inside(a, b[0]) ^ true;
    for &k in &b_order {
        if v[k].inter {
            v[k].entry = fwd;
            fwd = !fwd;
        }
    }
    let mut out = Vec::new();
    loop {
        let Some(start) = a_order.iter().copied().find(|&k| v[k].inter && !v[k].seen) else { break };
        let mut ring = vec![v[start].p];
        let mut cur = start;
        let mut guard = 0;
        loop {
            v[cur].seen = true;
            let t = v[cur].twin;
            v[t].seen = true;
            if v[cur].entry {
                loop {
                    cur = v[cur].next;
                    ring.push(v[cur].p);
                    if v[cur].inter {
                        break;
                    }
                }
            } else {
                loop {
                    cur = v[cur].prev;
                    ring.push(v[cur].p);
                    if v[cur].inter {
                        break;
                    }
                }
            }
            cur = v[cur].twin;
            guard += 1;
            if v[cur].seen || guard > 4 * v.len() {
                break;
            }
        }
        // (the walk ends on its first point again)
        ring.dedup_by(|x, y| dist(*x, *y) < 1e-9);
        if ring.len() > 1 && dist(ring[0], ring[ring.len() - 1]) < 1e-9 {
            ring.pop();
        }
        if ring.len() >= 3 {
            if ring_area(&ring) < 0.0 {
                ring.reverse();
            }
            out.push(ring);
        }
    }
    Some(Diff::Pieces(out))
}

/// The streets cut to the area: their runs inside it, each keeping the street's own
/// vertices and gaining a point where it crosses the area's edge (found by halving to a
/// micrometre between two points `STREET_STEP` apart on either side of it), with vertices
/// in line with their neighbours dropped (so that the strips of one straight street do not
/// lie edge on edge).
fn streets_inside(streets: &[Vec<P2>], inside_area: &dyn Fn(P2) -> bool) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    let lerp = |a: P2, b: P2, t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
    for s in streets {
        let mut run: Vec<P2> = Vec::new();
        let flush = |run: &mut Vec<P2>, out: &mut Vec<Vec<P2>>| {
            let r = std::mem::take(run);
            if r.len() >= 2 {
                out.push(straight(r));
            }
        };
        if s.first().is_some_and(|p| inside_area(*p)) {
            run.push(s[0]);
        }
        for q in s.windows(2) {
            let n = (dist(q[0], q[1]) / STREET_STEP).ceil().max(1.0) as usize;
            let mut was = inside_area(q[0]);
            for k in 1..=n {
                let t1 = k as f64 / n as f64;
                let now = inside_area(lerp(q[0], q[1], t1));
                if now != was {
                    // (the edge between the two samples, by halving)
                    let (mut lo, mut hi) = ((k - 1) as f64 / n as f64, t1);
                    while (hi - lo) * dist(q[0], q[1]) > 1e-6 {
                        let mid = 0.5 * (lo + hi);
                        if inside_area(lerp(q[0], q[1], mid)) == was {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    if was {
                        run.push(lerp(q[0], q[1], lo));
                        flush(&mut run, &mut out);
                    } else {
                        run.push(lerp(q[0], q[1], hi));
                    }
                    was = now;
                }
            }
            if was {
                run.push(q[1]);
            }
        }
        flush(&mut run, &mut out);
    }
    out
}

/// A polyline without repeated points and without vertices within a micrometre of the
/// line through their neighbours.
fn straight(mut r: Vec<P2>) -> Vec<P2> {
    r.dedup_by(|a, b| dist(*a, *b) < 1e-6);
    let mut out: Vec<P2> = Vec::with_capacity(r.len());
    for (i, &p) in r.iter().enumerate() {
        if i > 0 && i + 1 < r.len() {
            let a = *out.last().unwrap();
            if dist(closest(a, r[i + 1], p), p) < 1e-6 {
                continue;
            }
        }
        out.push(p);
    }
    out
}

/// A ring cleaned of what the subtraction's micrometre moves leave and of points the
/// footprint loader would merge: points within `MERGE` of the one before, and points within
/// `CLEAN` of the line through their neighbours.
fn clean(mut r: Vec<P2>) -> Vec<P2> {
    loop {
        let n = r.len();
        if n < 3 {
            return r;
        }
        let drop = (0..n).find(|&i| {
            let (a, p, b) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
            dist(a, p) < MERGE || dist(closest(a, b, p), p) < CLEAN
        });
        match drop {
            Some(i) => {
                r.remove(i);
            }
            None => return r,
        }
    }
}

/// A barrier line's runs outside the strips (`near`: within one), taken every
/// `BARRIER_STEP`; a closed line's first and last runs joined. None: nothing in the strips.
fn cut_line(pts: &[P2], near: &dyn Fn(P2) -> bool) -> Option<(Vec<Vec<P2>>, f64)> {
    let closed = pts.len() >= 3 && dist(pts[0], pts[pts.len() - 1]) < 0.01;
    let mut dense: Vec<P2> = Vec::new();
    for q in pts.windows(2) {
        let n = (dist(q[0], q[1]) / BARRIER_STEP).ceil().max(1.0) as usize;
        for k in 0..n {
            let t = k as f64 / n as f64;
            dense.push([q[0][0] + t * (q[1][0] - q[0][0]), q[0][1] + t * (q[1][1] - q[0][1])]);
        }
    }
    dense.push(pts[pts.len() - 1]);
    let inn: Vec<bool> = dense.iter().map(|p| near(*p)).collect();
    if !inn.iter().any(|&b| b) {
        return None;
    }
    let cut: f64 = dense.windows(2).zip(inn.windows(2)).filter(|(_, b)| b[0] || b[1]).map(|(q, _)| dist(q[0], q[1])).sum();
    let mut runs: Vec<Vec<P2>> = Vec::new();
    let mut run: Vec<P2> = Vec::new();
    for (p, &b) in dense.iter().zip(&inn) {
        if b {
            if run.len() >= 2 {
                runs.push(std::mem::take(&mut run));
            }
            run.clear();
        } else {
            run.push(*p);
        }
    }
    if run.len() >= 2 {
        if closed && !inn[0] && runs.first().is_some_and(|f| f[0] == dense[0]) {
            let first = runs.remove(0);
            run.extend(first.into_iter().skip(1));
        }
        runs.push(run);
    }
    // (thinned back to the line's own corners and the cut ends)
    let runs = runs
        .into_iter()
        .map(|r| {
            let mut out = vec![r[0]];
            for i in 1..r.len() - 1 {
                let q = closest(out[out.len() - 1], r[i + 1], r[i]);
                if dist(q, r[i]) > 1e-6 {
                    out.push(r[i]);
                }
            }
            out.push(r[r.len() - 1]);
            out
        })
        .collect();
    Some((runs, cut))
}

/// Building footprints and barrier lines with a point `inside` the area kept `clear` from
/// the streets' centre lines (`streets`, polylines), as the module says.
pub fn make_room(ways: &mut Vec<Way>, streets: &[Vec<P2>], inside_area: &dyn Fn(P2) -> bool, clear: f64) -> Room {
    let cut = streets_inside(streets, inside_area);
    let index = super::index::SegIndex::new(cut.clone(), 16.0);
    let segs: Vec<(P2, P2)> = cut.iter().flat_map(|s| s.windows(2).map(|q| (q[0], q[1]))).filter(|(a, b)| dist(*a, *b) > 1e-6).collect();
    let sbox = segs.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, (p, q)| [b[0].min(p[0]).min(q[0]), b[1].max(p[0]).max(q[0]), b[2].min(p[1]).min(q[1]), b[3].max(p[1]).max(q[1])]);
    let mut room = Room::default();
    let mut out: Vec<Way> = Vec::with_capacity(ways.len());
    for w in ways.drain(..) {
        let closed = w.pts.len() >= 4 && dist(w.pts[0], w.pts[w.pts.len() - 1]) < 0.01;
        // (a barrier near the streets cut to the area: its box within `clear` of theirs)
        let near_streets = |pts: &[P2]| {
            let b = pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            b[1] >= sbox[0] - clear && b[0] <= sbox[1] + clear && b[3] >= sbox[2] - clear && b[2] <= sbox[3] + clear
        };
        if w.tag("building").is_none() && w.tag("barrier").is_some_and(|b| b != "kerb") && w.pts.len() >= 2 && near_streets(&w.pts) {
            match cut_line(&w.pts, &|p| inside_area(p) && index.within(p, clear - 1e-9)) {
                Some((runs, m)) => {
                    room.barriers += 1;
                    room.barrier_m += m;
                    for r in runs {
                        out.push(Way { id: w.id, tags: w.tags.clone(), pts: r });
                    }
                }
                None => out.push(w),
            }
            continue;
        }
        if w.tag("building").is_none() || !closed {
            out.push(w);
            continue;
        }
        // (as the footprint loader takes it, without edges shorter than a micrometre)
        let mut ring: Vec<P2> = w.pts[..w.pts.len() - 1].to_vec();
        ring.dedup_by(|a, b| dist(*a, *b) < 1e-6);
        while ring.len() > 1 && dist(ring[0], ring[ring.len() - 1]) < 1e-6 {
            ring.pop();
        }
        if ring.len() < 3 {
            out.push(w);
            continue;
        }
        if ring_area(&ring) < 0.0 {
            ring.reverse();
        }
        let bb = ring.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
        // (the strip's farthest reach: its round end's vertices, drawn outside the circle)
        let reach = (clear + MARGIN) / (std::f64::consts::PI / (2.0 * ARC as f64)).cos();
        let near: Vec<&(P2, P2)> = segs
            .iter()
            .filter(|(a, b)| a[0].max(b[0]) >= bb[0] - reach && a[0].min(b[0]) <= bb[1] + reach && a[1].max(b[1]) >= bb[2] - reach && a[1].min(b[1]) <= bb[3] + reach)
            .collect();
        if near.is_empty() {
            out.push(w);
            continue;
        }
        let before = ring_area(&ring);
        let mut pieces = vec![ring.clone()];
        let mut changed = false;
        let mut failed = false;
        // (a strip wholly inside a piece is tried again after the others, for as long as a
        // round opens something: the others may open it)
        let mut pending: Vec<Vec<P2>> = near.iter().map(|(a, b)| strip(*a, *b, clear + MARGIN)).collect();
        loop {
            let mut later = Vec::new();
            let mut progress = false;
            for s in pending {
                let mut next = Vec::new();
                let mut held = false;
                for p in pieces {
                    match difference(&p, &s) {
                        Diff::Unchanged => next.push(p),
                        Diff::Pieces(ps) => {
                            changed = true;
                            progress = true;
                            next.extend(ps);
                        }
                        Diff::Enclosed => {
                            held = true;
                            next.push(p);
                        }
                        Diff::Failed => {
                            failed = true;
                            next.push(p);
                        }
                    }
                }
                pieces = next;
                if held {
                    later.push(s);
                }
            }
            if later.is_empty() || !progress {
                pending = later;
                break;
            }
            pending = later;
        }
        if failed {
            room.failed += 1;
            out.push(w);
            continue;
        }
        if !pending.is_empty() {
            room.enclosed += 1;
            out.push(w);
            continue;
        }
        if !changed {
            out.push(w);
            continue;
        }
        let kept: Vec<Vec<P2>> = pieces.into_iter().map(clean).filter(|r| r.len() >= 3 && ring_area(r).abs() >= MIN_AREA).collect();
        let after: f64 = kept.iter().map(|r| ring_area(r).abs()).sum();
        room.area += before - after;
        if kept.is_empty() {
            room.removed += 1;
            continue;
        }
        room.trimmed += 1;
        if kept.len() >= 2 {
            room.split += 1;
            let s = ring.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
            room.splits.push((w.id, [s[0] / ring.len() as f64, s[1] / ring.len() as f64]));
        }
        for mut r in kept {
            r.push(r[0]);
            out.push(Way { id: w.id, tags: w.tags.clone(), pts: r });
        }
    }
    *ways = out;
    room
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clearance the footprints get: `clear` and the margin the strips are drawn wider.
    const C: f64 = 1.45 + MARGIN;

    fn house(id: u64, x0: f64, z0: f64, x1: f64, z1: f64) -> Way {
        Way { id, tags: vec![("building".into(), "yes".into())], pts: vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1], [x0, z0]] }
    }

    fn ring_of(w: &Way) -> Vec<P2> {
        w.pts[..w.pts.len() - 1].to_vec()
    }

    /// The nearest a footprint's outline (taken every centimetre along its edges) or a
    /// barrier line comes to the streets.
    fn min_dist(w: &Way, streets: &[Vec<P2>]) -> f64 {
        let pts: Vec<P2> = if w.tag("barrier").is_some() { w.pts.clone() } else { let mut r = ring_of(w); r.push(r[0]); r };
        let mut best = f64::INFINITY;
        for q in pts.windows(2) {
            let n = (dist(q[0], q[1]) / 0.01).ceil().max(1.0) as usize;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let p = [q[0][0] + t * (q[1][0] - q[0][0]), q[0][1] + t * (q[1][1] - q[0][1])];
                for s in streets {
                    for e in s.windows(2) {
                        best = best.min(dist(closest(e[0], e[1], p), p));
                    }
                }
            }
        }
        best
    }

    /// Whether a ring is simple: no two of its edges cross, touch or overlap, bar neighbours
    /// at their shared corner.
    fn simple(r: &[P2]) -> bool {
        let n = r.len();
        let o = |u: P2, v: P2, w: P2| (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0]);
        let on = |u: P2, v: P2, w: P2| o(u, v, w).abs() < 1e-12 && w[0] >= u[0].min(v[0]) - 1e-12 && w[0] <= u[0].max(v[0]) + 1e-12 && w[1] >= u[1].min(v[1]) - 1e-12 && w[1] <= u[1].max(v[1]) + 1e-12;
        for i in 0..n {
            for j in i + 1..n {
                if j == i + 1 || (i == 0 && j == n - 1) {
                    continue;
                }
                let (p, q, a, b) = (r[i], r[(i + 1) % n], r[j], r[(j + 1) % n]);
                let (d1, d2, d3, d4) = (o(a, b, p), o(a, b, q), o(p, q, a), o(p, q, b));
                if (d1 * d2 < 0.0 && d3 * d4 < 0.0) || on(a, b, p) || on(a, b, q) || on(p, q, a) || on(p, q, b) {
                    return false;
                }
            }
        }
        true
    }

    /// Every footprint a simple ring at the clearance from the streets, as made and as the
    /// footprint loader takes it (`features::building_shape`).
    fn check_all(ways: &[Way], streets: &[Vec<P2>]) {
        for w in ways.iter().filter(|w| w.tag("building").is_some()) {
            let r = ring_of(w);
            assert!(simple(&r), "way {} not a simple ring: {r:?}", w.id);
            assert!(min_dist(w, streets) >= 1.45, "way {} {:.6} m from a street", w.id, min_dist(w, streets));
            let b = super::super::features::building_shape(w).expect("a building");
            let mut pts = b.pts.clone();
            pts.push(pts[0]);
            let loaded = Way { id: w.id, tags: w.tags.clone(), pts };
            assert_eq!(b.pts.len(), r.len(), "way {}: the loader merged points", w.id);
            assert!(min_dist(&loaded, streets) >= 1.45, "way {} as loaded {:.6} m from a street", w.id, min_dist(&loaded, streets));
        }
    }

    fn area_of(ways: &[Way], id: u64) -> f64 {
        ways.iter().filter(|w| w.id == id).map(|w| ring_area(&ring_of(w)).abs()).sum()
    }

    /// A façade 1 m from a street's centre line moves back to the clearance; a house beyond
    /// it, or outside the area, stays as it was.
    #[test]
    fn a_facade_too_near_moves_back() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![house(1, 0.0, 1.0, 10.0, 11.0), house(2, 20.0, 2.0, 30.0, 12.0), house(3, 60.0, 1.0, 70.0, 11.0), house(4, -45.0, -11.0, -35.0, -0.5)];
        let inside = |p: P2| p[0] < 40.0;
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &inside, 1.45);
        assert_eq!((r.trimmed, r.split, r.removed, r.enclosed), (2, 0, 0, 0), "{r:?}");
        assert!((r.area - (10.0 * (C - 1.0) + 10.0 * (C - 0.5))).abs() < 0.03, "{r:?}");
        assert!((area_of(&ways, 1) - 10.0 * (11.0 - C)).abs() < 0.02);
        assert_eq!(ways.iter().find(|w| w.id == 2).unwrap().pts, house(2, 20.0, 2.0, 30.0, 12.0).pts);
        assert_eq!(ways.iter().find(|w| w.id == 3).unwrap().pts, house(3, 60.0, 1.0, 70.0, 11.0).pts);
        let inside_streets = vec![vec![[-50.0, 0.0], [39.5, 0.0]]];
        check_all(&ways.iter().filter(|w| w.id != 3).cloned().collect::<Vec<_>>(), &inside_streets);
    }

    /// A house barely over a street (its wall 10 cm past the centre line) loses the strip
    /// and never grows: what is left starts at the clearance.
    #[test]
    fn a_shallow_crossing_shrinks_and_clears() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![house(1, 0.0, -0.1, 10.0, 6.0)];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!((r.trimmed, r.split, r.removed), (1, 0, 0), "{r:?}");
        assert!((area_of(&ways, 1) - 10.0 * (6.0 - C)).abs() < 0.02, "{}", area_of(&ways, 1));
        check_all(&ways, std::slice::from_ref(&lane));
    }

    /// A street through a house splits it in two, each piece clear of the street, both
    /// with the house's id and tags; the same when the street is mapped as three ways, the
    /// middle one ending on the house's walls.
    #[test]
    fn a_street_through_a_house_splits_it() {
        for lanes in [vec![vec![[-50.0, 0.0], [50.0, 0.0]]], vec![vec![[-50.0, 0.0], [0.0, 0.0]], vec![[0.0, 0.0], [10.0, 0.0]], vec![[10.0, 0.0], [50.0, 0.0]]]] {
            let mut ways = vec![house(7, 0.0, -6.0, 10.0, 6.0)];
            let r = make_room(&mut ways, &lanes, &|_| true, 1.45);
            assert_eq!((r.trimmed, r.split, r.removed, ways.len()), (1, 1, 0, 2), "{r:?}");
            for w in &ways {
                assert_eq!((w.id, w.tag("building")), (7, Some("yes")));
                assert!((ring_area(&ring_of(w)).abs() - 10.0 * (6.0 - C)).abs() < 0.02);
            }
            assert!((r.area - 10.0 * 2.0 * C).abs() < 0.04, "{r:?}");
            check_all(&ways, &lanes);
        }
    }

    /// A short dead end 1 m into a large house takes only its own strip and round end, not a
    /// cut across the whole house.
    #[test]
    fn a_short_dead_end_takes_only_its_strip() {
        let lane = vec![[-50.0, 10.0], [1.0, 10.0]];
        let mut ways = vec![house(1, 0.0, 0.0, 20.0, 20.0)];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!((r.trimmed, r.split, r.removed), (1, 0, 0), "{r:?}");
        // (the strip's straight part over 1 m, its round end a half disc of 1.45 m, a little
        // more for the end drawn outside the circle)
        let taken = 400.0 - area_of(&ways, 1);
        let ideal = 2.0 * C * 1.0 + 0.5 * std::f64::consts::PI * C * C;
        assert!(taken > ideal && taken < ideal * 1.04, "{taken} vs {ideal}");
        check_all(&ways, std::slice::from_ref(&lane));
    }

    /// A U-shaped house cut across both arms falls into three valid pieces: the base and
    /// the two arms' ends, its courtyard kept open.
    #[test]
    fn a_concave_house_falls_into_valid_pieces() {
        let u = Way {
            id: 9,
            tags: vec![("building".into(), "yes".into())],
            pts: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [7.0, 10.0], [7.0, 3.0], [3.0, 3.0], [3.0, 10.0], [0.0, 10.0], [0.0, 0.0]],
        };
        let lane = vec![[-50.0, 6.0], [50.0, 6.0]];
        let mut ways = vec![u];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!((r.trimmed, r.split, r.removed, ways.len()), (1, 1, 0, 3), "{r:?} {:?}", ways.iter().map(|w| &w.pts).collect::<Vec<_>>());
        let total = 100.0 - 4.0 * 7.0;
        assert!((area_of(&ways, 9) - (total - 2.0 * 3.0 * 2.0 * C)).abs() < 0.04, "{}", area_of(&ways, 9));
        for w in &ways {
            assert!(!inside(&ring_of(w), [5.0, 8.0]), "the courtyard closed: {:?}", w.pts);
        }
        check_all(&ways, std::slice::from_ref(&lane));
    }

    /// Corners at a junction of two streets, at a street's end and at an oblique junction
    /// are kept at the clearance all along their edges; a sliver in the strip is no house.
    #[test]
    fn corners_keep_the_clearance() {
        let lanes = vec![vec![[-50.0, 0.0], [50.0, 0.0]], vec![[0.0, -50.0], [0.0, 50.0]], vec![[30.0, 0.0], [60.0, 40.0]]];
        let mut ways = vec![house(1, 0.5, 0.5, 10.0, 10.0), house(2, 20.0, -0.5, 22.0, 0.5), house(3, 32.0, 1.0, 45.0, 8.0)];
        let end = vec![vec![[-30.0, -20.0], [-20.0, -20.0]]];
        ways.push(house(4, -20.0, -19.0, -10.0, -10.0));
        let all: Vec<Vec<P2>> = lanes.iter().chain(end.iter()).cloned().collect();
        let r = make_room(&mut ways, &all, &|_| true, 1.45);
        assert_eq!(r.removed, 1, "{r:?}");
        assert!(ways.iter().all(|w| w.id != 2));
        check_all(&ways, &all);
    }

    /// Only the part of a street inside the area makes room: a house beside a street
    /// outside the area stays as it is, one beside the street inside it moves back.
    #[test]
    fn streets_count_inside_the_area_only() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![house(1, -30.0, 1.0, -20.0, 5.0), house(2, 20.0, 1.0, 30.0, 5.0)];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|p: P2| p[0] > 0.0, 1.45);
        assert_eq!(r.trimmed, 1, "{r:?}");
        assert_eq!(ways.iter().find(|w| w.id == 1).unwrap().pts, house(1, -30.0, 1.0, -20.0, 5.0).pts);
        assert!((area_of(&ways, 2) - 10.0 * (5.0 - C)).abs() < 0.02);
    }

    /// A house just past a street's end, where the strip's round end meets the house's wall
    /// two points 2.6 cm apart (the loader's merge would join them across the strip): the
    /// clearance holds as the loader takes the footprint.
    #[test]
    fn a_house_at_a_streets_end_keeps_the_clearance_as_loaded() {
        let lane = vec![[-10.0, 0.0], [0.0, 0.0]];
        let mut ways = vec![house(1, 1.04, -5.0, 10.0, 5.0)];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!(r.trimmed, 1, "{r:?}");
        check_all(&ways, std::slice::from_ref(&lane));
    }

    /// A street leaving the area and coming back (an outline with a bay) makes room only
    /// where it is inside: a house beside the part outside stays, one beyond is trimmed.
    #[test]
    fn a_street_leaving_and_reentering_the_area() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![house(1, 12.0, 1.0, 18.0, 5.0), house(2, 25.0, 1.0, 30.0, 5.0), house(3, -30.0, 1.0, -25.0, 5.0)];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|p: P2| !(p[0] > 10.0 && p[0] < 20.0), 1.45);
        assert_eq!(r.trimmed, 2, "{r:?}");
        assert_eq!(ways.iter().find(|w| w.id == 1).unwrap().pts, house(1, 12.0, 1.0, 18.0, 5.0).pts);
    }

    /// A street mapped wholly inside a house, reaching none of its walls, would leave a
    /// hole: the house is kept and counted.
    #[test]
    fn a_street_inside_a_house_is_counted() {
        let lane = vec![[5.0, 10.0], [15.0, 10.0]];
        let mut ways = vec![house(1, 0.0, 0.0, 20.0, 20.0)];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!((r.trimmed, r.enclosed), (0, 1), "{r:?}");
        assert_eq!(ways[0].pts, house(1, 0.0, 0.0, 20.0, 20.0).pts);
    }

    /// Three strips inside a house, given innermost first, open it together whatever their
    /// order; a footprint with a repeated point is taken as well.
    #[test]
    fn strips_inside_open_in_any_order() {
        let lanes = vec![vec![[15.0, 0.0], [25.0, 0.0]], vec![[5.0, 0.0], [15.0, 0.0]], vec![[-5.0, 0.0], [5.0, 0.0]]];
        for order in [lanes.clone(), lanes.iter().rev().cloned().collect()] {
            let mut ways = vec![house(1, 0.0, -5.0, 30.0, 5.0)];
            let r = make_room(&mut ways, &order, &|_| true, 1.45);
            assert_eq!((r.trimmed, r.enclosed, r.failed), (1, 0, 0), "{r:?}");
            assert!(area_of(&ways, 1) < 300.0 - 25.0 * 2.0 * 1.45, "{}", area_of(&ways, 1));
            check_all(&ways, &order);
        }
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![Way { id: 2, tags: vec![("building".into(), "yes".into())], pts: vec![[0.0, 1.0], [10.0, 1.0], [10.0, 1.0], [10.0, 11.0], [0.0, 11.0], [0.0, 1.0]] }];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!((r.trimmed, r.enclosed, r.failed), (1, 0, 0), "{r:?}");
        check_all(&ways, std::slice::from_ref(&lane));
    }

    /// A wall whose ends lie outside the area, crossing a street inside it, opens there.
    #[test]
    fn a_barrier_through_the_area_is_cut() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![Way { id: 1, tags: vec![("barrier".into(), "wall".into())], pts: vec![[5.0, -50.0], [5.0, 50.0]] }];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|p: P2| p[1].abs() < 10.0, 1.45);
        assert_eq!(r.barriers, 1, "{r:?}");
        assert_eq!(ways.len(), 2);
    }

    /// A gate across a street and a wall along it lose what lies in the strip; a wall beyond
    /// it stays; a closed ring of fence round a yard the street crosses opens where it does;
    /// a wall across the street outside the area stays.
    #[test]
    fn barriers_in_the_strip_are_cut() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let line = |id: u64, kind: &str, pts: Vec<P2>| Way { id, tags: vec![("barrier".into(), kind.into())], pts };
        let mut ways = vec![
            line(1, "gate", vec![[0.0, -5.0], [0.0, 5.0]]),
            line(2, "wall", vec![[-10.0, 1.0], [10.0, 1.0]]),
            line(3, "wall", vec![[-10.0, 3.0], [10.0, 3.0]]),
            line(4, "fence", vec![[20.0, -4.0], [30.0, -4.0], [30.0, 4.0], [20.0, 4.0], [20.0, -4.0]]),
            line(5, "wall", vec![[45.0, -5.0], [45.0, 5.0]]),
        ];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|p: P2| p[0] < 40.0, 1.45);
        assert_eq!(r.barriers, 3, "{r:?}");
        assert!((r.barrier_m - (2.9 + 20.0 + 2.0 * 2.9)).abs() < 0.3, "{r:?}");
        for w in ways.iter().filter(|w| w.id != 5) {
            assert!(min_dist(w, std::slice::from_ref(&lane)) >= 1.45 - 1e-6, "{} {:?}", w.id, w.pts);
        }
        assert_eq!(ways.iter().filter(|w| w.id == 1).count(), 2);
        assert_eq!(ways.iter().filter(|w| w.id == 2).count(), 0);
        assert_eq!(ways.iter().find(|w| w.id == 3).unwrap().pts, vec![[-10.0, 3.0], [10.0, 3.0]]);
        assert_eq!(ways.iter().filter(|w| w.id == 4).count(), 2);
        assert_eq!(ways.iter().find(|w| w.id == 5).unwrap().pts, vec![[45.0, -5.0], [45.0, 5.0]]);
    }
}
