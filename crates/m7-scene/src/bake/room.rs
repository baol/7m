//! Room for a car between the houses of an area that asks for it (`spec::Area::room`):
//! Arco's old town, whose lanes the map draws between house outlines often closer together
//! than a car is wide (1 to 2.5 m: OSM's footprints, by the owner's choice of 21 December
//! 2026 "a bit of space so that a car can drive through when necessary").
//!
//! Every building footprint with a point in the area is kept `clear` metres from the centre
//! line of every driven street there (`network::is_street`, or a link-class road), the street
//! builder's own clearance between a façade and the narrowest carriageway
//! (`street::MIN_HALF` + `street::VERGE` + `street::FACADE_GAP`). A footprint reaching nearer
//! is trimmed: its outline, taken every 0.25 m, is moved out of the strip to its edge (a
//! house corner at a junction is rounded on the same radius), then thinned again. A street
//! running through a footprint (a passage the map does not tag as one) splits it in two at
//! the strip's edges. Streets mapped as tunnels or covered are not given (the caller's
//! choice: they pass under their house as mapped). What is left under 3 m2 is no building. This departs from the
//! map on purpose; the bake reports how many footprints and how much floor it took.

use super::input::Way;
use super::line::P2;

/// What `make_room` did.
#[derive(Debug, Default, PartialEq)]
pub struct Room {
    pub trimmed: usize,
    pub split: usize,
    pub removed: usize,
    /// Footprint area taken [m2].
    pub area: f64,
    /// The footprints split, by way id, with the middle of their outline.
    pub splits: Vec<(u64, P2)>,
    /// Barrier lines (walls, gates, fences: OSM `barrier`, not kerbs) cut where they lie in
    /// the strip, and the length taken from them [m].
    pub barriers: usize,
    pub barrier_m: f64,
}

/// Step along a barrier line while its part in the strip is found [m].
const BARRIER_STEP: f64 = 0.05;

/// A barrier line's runs outside the strip (`near`: within it), taken every
/// `BARRIER_STEP`; a closed line's first and last runs joined. None: nothing in the strip.
fn cut_line(pts: &[P2], near: &dyn Fn(P2) -> bool) -> Option<(Vec<Vec<P2>>, f64)> {
    let closed = pts.len() >= 3 && (pts[0][0] - pts[pts.len() - 1][0]).hypot(pts[0][1] - pts[pts.len() - 1][1]) < 0.01;
    let mut dense: Vec<P2> = Vec::new();
    for q in pts.windows(2) {
        let l = (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1]);
        let n = (l / BARRIER_STEP).ceil().max(1.0) as usize;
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
    let cut: f64 = dense.windows(2).zip(inn.windows(2)).filter(|(_, b)| b[0] || b[1]).map(|(q, _)| (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1])).sum();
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
                let (q, _) = closest(out[out.len() - 1], r[i + 1], r[i]);
                if (q[0] - r[i][0]).hypot(q[1] - r[i][1]) > 1e-6 {
                    out.push(r[i]);
                }
            }
            out.push(r[r.len() - 1]);
            out
        })
        .collect();
    Some((runs, cut))
}

/// Step of the outline while it is moved [m].
const STEP: f64 = 0.25;
/// A point this near the line through its neighbours is dropped after the move [m].
const THIN: f64 = 0.02;
/// Smallest footprint kept [m2] (`features::building_shape` takes nothing smaller).
const MIN_AREA: f64 = 3.0;

fn ring_area(r: &[P2]) -> f64 {
    let n = r.len();
    0.5 * (0..n).map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1]).sum::<f64>()
}

fn closest(a: P2, b: P2, p: P2) -> (P2, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ([a[0] + t * d[0], a[1] + t * d[1]], t)
}

/// The open ring with points every `STEP` along its edges.
fn densify(r: &[P2]) -> Vec<P2> {
    let mut out = Vec::new();
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let n = (l / STEP).ceil().max(1.0) as usize;
        for k in 0..n {
            let t = k as f64 / n as f64;
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

/// Points dropped where they lie within `THIN` of the line through their neighbours, and
/// where two coincide.
fn thin(r: Vec<P2>) -> Vec<P2> {
    let mut r = r;
    loop {
        let n = r.len();
        if n <= 3 {
            return r;
        }
        let drop = (0..n).find(|&i| {
            let (a, p, b) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
            let (q, _) = closest(a, b, p);
            (q[0] - p[0]).hypot(q[1] - p[1]) < THIN || (a[0] - p[0]).hypot(a[1] - p[1]) < 1e-6
        });
        match drop {
            Some(i) => {
                r.remove(i);
            }
            None => return r,
        }
    }
}

/// Whether segment a-b runs inside the ring (a point of it, taken every `STEP`, more than
/// `STEP` inside the outline): a street under a house, mapped as one way or as several
/// ending on its walls.
fn runs_inside(ring: &[P2], a: P2, b: P2) -> bool {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = (l / STEP).ceil().max(1.0) as usize;
    (0..=n).any(|k| {
        let t = k as f64 / n as f64;
        let p = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
        super::features::inside(ring, p) && (0..ring.len()).all(|i| {
            let (q, _) = closest(ring[i], ring[(i + 1) % ring.len()], p);
            (q[0] - p[0]).hypot(q[1] - p[1]) > STEP
        })
    })
}

/// The ring kept `clear` from the segments: split where a segment runs inside it, else
/// moved out of the strip. Returns the pieces (none: nothing left) and whether it split.
fn clear_ring(ring: &[P2], segs: &[(P2, P2)], clear: f64) -> (Vec<Vec<P2>>, bool) {
    let n = ring.len();
    // A street through the footprint: split along the segment's line, at the strip's edges.
    for &(a, b) in segs {
        if runs_inside(ring, a, b) {
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let mut out = Vec::new();
            for sd in [1.0, -1.0] {
                let o = [a[0] + sd * clear * nr[0], a[1] + sd * clear * nr[1]];
                let piece = super::features::clip_half(ring, o, [sd * nr[0], sd * nr[1]]);
                if piece.len() >= 3 {
                    let (more, _) = clear_ring(&piece, segs, clear);
                    out.extend(more);
                }
            }
            return (out, true);
        }
    }
    let c = {
        let s = ring.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
        [s[0] / n as f64, s[1] / n as f64]
    };
    let mut pts = densify(ring);
    for p in pts.iter_mut() {
        // (a point pushed out of one strip may land in a neighbour's: a few rounds)
        for _ in 0..4 {
            let near = segs
                .iter()
                .map(|&(a, b)| {
                    let (q, _) = closest(a, b, *p);
                    (q, (q[0] - p[0]).hypot(q[1] - p[1]), a, b)
                })
                .min_by(|x, y| x.1.total_cmp(&y.1));
            let Some((q, d, a, b)) = near else { break };
            if d >= clear - 1e-9 {
                break;
            }
            let dir = if d > 1e-6 {
                [(p[0] - q[0]) / d, (p[1] - q[1]) / d]
            } else {
                // (on the line itself: away from it towards the footprint's middle)
                let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                let s = if (c[0] - q[0]) * nr[0] + (c[1] - q[1]) * nr[1] >= 0.0 { 1.0 } else { -1.0 };
                [s * nr[0], s * nr[1]]
            };
            *p = [q[0] + dir[0] * clear, q[1] + dir[1] * clear];
        }
    }
    let pts = thin(pts);
    if pts.len() < 3 || ring_area(&pts).abs() < MIN_AREA {
        return (Vec::new(), false);
    }
    (vec![pts], false)
}

/// Building footprints with a point `inside` kept `clear` from the streets' centre lines
/// (`streets`, polylines), as the module says. A footprint split in two stays one way per
/// piece, each with the way's id and tags (the same house either side of an arch).
pub fn make_room(ways: &mut Vec<Way>, streets: &[Vec<P2>], inside: &dyn Fn(P2) -> bool, clear: f64) -> Room {
    let index = super::index::SegIndex::new(streets.to_vec(), 16.0);
    let mut room = Room::default();
    let mut out: Vec<Way> = Vec::with_capacity(ways.len());
    for w in ways.drain(..) {
        let closed = w.pts.len() >= 4 && (w.pts[0][0] - w.pts[w.pts.len() - 1][0]).hypot(w.pts[0][1] - w.pts[w.pts.len() - 1][1]) < 0.01;
        if w.tag("building").is_none() && w.tag("barrier").is_some_and(|b| b != "kerb") && w.pts.len() >= 2 && w.pts.iter().any(|p| inside(*p)) {
            match cut_line(&w.pts, &|p| index.within(p, clear - 1e-9)) {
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
        if w.tag("building").is_none() || !closed || !w.pts.iter().any(|p| inside(*p)) {
            out.push(w);
            continue;
        }
        let ring = &w.pts[..w.pts.len() - 1];
        // (the segments within reach of the footprint: its box grown by `clear`)
        let bb = ring.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
        let mut segs: Vec<(P2, P2)> = Vec::new();
        for s in streets {
            for q in s.windows(2) {
                let lo = [q[0][0].min(q[1][0]), q[0][1].min(q[1][1])];
                let hi = [q[0][0].max(q[1][0]), q[0][1].max(q[1][1])];
                if hi[0] >= bb[0] - clear && lo[0] <= bb[1] + clear && hi[1] >= bb[2] - clear && lo[1] <= bb[3] + clear {
                    segs.push((q[0], q[1]));
                }
            }
        }
        let touched = densify(ring).iter().any(|p| index.within(*p, clear - 1e-9)) || segs.iter().any(|&(a, b)| runs_inside(ring, a, b));
        if !touched {
            out.push(w);
            continue;
        }
        let (pieces, split) = clear_ring(ring, &segs, clear);
        let before = ring_area(ring).abs();
        let after: f64 = pieces.iter().map(|r| ring_area(r).abs()).sum();
        room.area += (before - after).max(0.0);
        room.split += split as usize;
        if split {
            let s = ring.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
            room.splits.push((w.id, [s[0] / ring.len() as f64, s[1] / ring.len() as f64]));
        }
        if pieces.is_empty() {
            room.removed += 1;
            continue;
        }
        room.trimmed += 1;
        for mut r in pieces {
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

    fn house(id: u64, x0: f64, z0: f64, x1: f64, z1: f64) -> Way {
        Way { id, tags: vec![("building".into(), "yes".into())], pts: vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1], [x0, z0]] }
    }

    fn min_dist(w: &Way, lane: &[P2]) -> f64 {
        let open = w.tag("barrier").is_some();
        let pts: Vec<P2> = if open { w.pts.windows(2).flat_map(|q| (0..20).map(move |k| { let t = k as f64 / 20.0; [q[0][0] + t * (q[1][0] - q[0][0]), q[0][1] + t * (q[1][1] - q[0][1])] })).chain(w.pts.last().copied()).collect() } else { densify(&w.pts[..w.pts.len() - 1]) };
        pts
            .iter()
            .map(|p| lane.windows(2).map(|s| {
                let (q, _) = closest(s[0], s[1], *p);
                (q[0] - p[0]).hypot(q[1] - p[1])
            }).fold(f64::INFINITY, f64::min))
            .fold(f64::INFINITY, f64::min)
    }

    /// A façade 1 m from a lane's centre line moves back to the clearance; a house beyond it,
    /// or outside the area, stays as it was.
    #[test]
    fn a_facade_too_near_moves_back_to_the_clearance() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![house(1, 0.0, 1.0, 10.0, 11.0), house(2, 20.0, 2.0, 30.0, 12.0), house(3, 60.0, 1.0, 70.0, 11.0), house(4, -45.0, -11.0, -35.0, -0.5)];
        let inside = |p: P2| p[0] < 40.0;
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &inside, 1.45);
        assert_eq!((r.trimmed, r.split, r.removed), (2, 0, 0), "{r:?}");
        assert!((r.area - (10.0 * 0.45 + 10.0 * 0.95)).abs() < 0.05, "{r:?}");
        assert_eq!(ways.len(), 4);
        let by = |id: u64| ways.iter().find(|w| w.id == id).unwrap();
        assert!((min_dist(by(1), &lane) - 1.45).abs() < 1e-6);
        assert!((ring_area(&by(1).pts[..by(1).pts.len() - 1]).abs() - 95.5).abs() < 0.05);
        assert_eq!(by(2).pts, house(2, 20.0, 2.0, 30.0, 12.0).pts);
        assert_eq!(by(3).pts, house(3, 60.0, 1.0, 70.0, 11.0).pts);
        assert!((min_dist(by(4), &lane) - 1.45).abs() < 1e-6);
    }

    /// A lane through a house (an arch) splits it in two, each piece clear of the lane, both
    /// with the house's id and tags.
    #[test]
    fn a_lane_through_a_house_splits_it() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let mut ways = vec![house(7, 0.0, -6.0, 10.0, 6.0)];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!((r.trimmed, r.split, r.removed), (1, 1, 0), "{r:?}");
        assert_eq!(ways.len(), 2);
        for w in &ways {
            assert_eq!(w.id, 7);
            assert_eq!(w.tag("building"), Some("yes"));
            assert!(min_dist(w, &lane) >= 1.45 - 1e-6);
            assert!((ring_area(&w.pts[..w.pts.len() - 1]).abs() - 10.0 * 4.55).abs() < 0.05);
        }
        assert!((r.area - 10.0 * 2.9).abs() < 0.05, "{r:?}");
        // (mapped as three ways, the middle one under the house ending on its walls)
        let lanes = vec![vec![[-50.0, 0.0], [0.0, 0.0]], vec![[0.0, 0.0], [10.0, 0.0]], vec![[10.0, 0.0], [50.0, 0.0]]];
        let mut ways = vec![house(7, 0.0, -6.0, 10.0, 6.0)];
        let r = make_room(&mut ways, &lanes, &|_| true, 1.45);
        assert_eq!((r.trimmed, r.split, r.removed, ways.len()), (1, 1, 0, 2), "{r:?}");
    }

    /// A gate across a lane and a wall along it, both mapped as barrier lines, lose what
    /// lies in the strip; a wall beyond it stays; a closed ring of fence round a yard the
    /// lane crosses opens where it does.
    #[test]
    fn barriers_in_the_strip_are_cut() {
        let lane = vec![[-50.0, 0.0], [50.0, 0.0]];
        let line = |id: u64, kind: &str, pts: Vec<P2>| Way { id, tags: vec![("barrier".into(), kind.into())], pts };
        let mut ways = vec![
            line(1, "gate", vec![[0.0, -5.0], [0.0, 5.0]]),
            line(2, "wall", vec![[-10.0, 1.0], [10.0, 1.0]]),
            line(3, "wall", vec![[-10.0, 3.0], [10.0, 3.0]]),
            line(4, "fence", vec![[20.0, -4.0], [30.0, -4.0], [30.0, 4.0], [20.0, 4.0], [20.0, -4.0]]),
        ];
        let r = make_room(&mut ways, std::slice::from_ref(&lane), &|_| true, 1.45);
        assert_eq!(r.barriers, 3, "{r:?}");
        assert!((r.barrier_m - (2.9 + 20.0 + 2.0 * 2.9)).abs() < 0.6, "{r:?}");
        for w in &ways {
            assert!(min_dist(w, &lane) >= 1.45 - 1e-6, "{} {:?}", w.id, w.pts);
        }
        assert_eq!(ways.iter().filter(|w| w.id == 1).count(), 2);
        assert_eq!(ways.iter().filter(|w| w.id == 2).count(), 0);
        assert_eq!(ways.iter().find(|w| w.id == 3).unwrap().pts, vec![[-10.0, 3.0], [10.0, 3.0]]);
        assert_eq!(ways.iter().filter(|w| w.id == 4).count(), 2);
    }

    /// A house corner at a junction of two lanes is kept clear of both; a sliver in the
    /// strip is no house; a footway is not a building and stays.
    #[test]
    fn junction_corners_and_slivers() {
        let lanes = vec![vec![[-50.0, 0.0], [50.0, 0.0]], vec![[0.0, -50.0], [0.0, 50.0]]];
        let mut ways = vec![house(1, 0.5, 0.5, 10.0, 10.0), house(2, 20.0, -0.5, 22.0, 0.5)];
        ways.push(Way { id: 3, tags: vec![("highway".into(), "footway".into())], pts: vec![[0.0, 0.0], [5.0, 0.0]] });
        let r = make_room(&mut ways, &lanes, &|_| true, 1.45);
        assert_eq!((r.trimmed, r.removed), (1, 1), "{r:?}");
        assert_eq!(ways.len(), 2);
        let h = ways.iter().find(|w| w.id == 1).unwrap();
        for l in &lanes {
            assert!(min_dist(h, l) >= 1.45 - 1e-6);
        }
        assert_eq!(ways.iter().find(|w| w.id == 3).unwrap().pts, vec![[0.0, 0.0], [5.0, 0.0]]);
    }
}
