//! How much a bake's bricks differ from the bricks published beside them, measured in the
//! overlap of each border (the points within `BRICK_MARGIN` of both cells). Measured and
//! reported only: the bricks are baked independently and keep their bytes.

use super::*;
use m7_scene::format::RoadSample;

/// A difference measured over many points: the largest, the typical (the median) and how
/// many points were compared.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Spread {
    pub most: f64,
    pub typical: f64,
    pub count: usize,
}

impl Spread {
    fn of(mut v: Vec<f64>) -> Spread {
        if v.is_empty() {
            return Spread::default();
        }
        v.sort_by(f64::total_cmp);
        Spread { most: v[v.len() - 1], typical: v[v.len() / 2], count: v.len() }
    }

    fn json(&self) -> String {
        format!("{{\"max\": {:.4}, \"typical\": {:.4}, \"count\": {}}}", self.most, self.typical, self.count)
    }
}

/// What differs on one border.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Border {
    /// Ground, node for node [m].
    pub ground: Spread,
    /// Road height and the road line sideways, sample by sample against the other side's
    /// road of the same own number [m]; the largest difference of the widths (asphalt,
    /// verge, kerb) [m].
    pub road_height: Spread,
    pub road_line: Spread,
    pub widths: f64,
    /// The roads (own numbers) in the overlap on one side only.
    pub alone: Vec<u32>,
    /// Road samples whose own number or stations (the sample's, its number along the whole
    /// road, the whole road's first and last) are not the same on both sides; parked
    /// vehicles, trees and buildings in the overlap on one side and not the other.
    pub numbered: usize,
    pub parked: usize,
    pub trees: usize,
    pub buildings: usize,
    /// The ground's nodes lie elsewhere (no node-for-node comparison).
    pub lattice: Option<String>,
}

impl Border {
    /// Whether the two sides are the same in the overlap.
    pub fn same(&self) -> bool {
        self.lattice.is_none() && self.ground.most == 0.0 && self.road_height.most == 0.0 && self.road_line.most == 0.0 && self.widths == 0.0 && self.alone.is_empty() && self.numbered + self.parked + self.trees + self.buildings == 0
    }

    /// The differences in words.
    pub fn say(&self) -> String {
        if let Some(l) = &self.lattice {
            return l.clone();
        }
        let s = |v: &Spread| format!("max {:.3} m, typical {:.3} m ({})", v.most, v.typical, v.count);
        format!(
            "ground {} nodes; road height {} samples; road line {}; widths max {:.3} m; roads on one side only {}; differing: {} road samples' numbers or stations, {} parked vehicles, {} trees, {} buildings",
            s(&self.ground),
            s(&self.road_height),
            s(&self.road_line),
            self.widths,
            self.alone.len(),
            self.numbered,
            self.parked,
            self.trees,
            self.buildings
        )
    }

    /// The same as one line of JSON, for brick `c` and its neighbour `n`.
    pub fn json(&self, c: Cell, n: Cell) -> String {
        format!(
            "{{\"brick\": \"{}\", \"neighbour\": \"{}\", \"ground\": {}, \"road_height\": {}, \"road_line\": {}, \"widths\": {:.4}, \"roads_one_side\": {:?}, \"numbered\": {}, \"parked\": {}, \"trees\": {}, \"buildings\": {}, \"lattice\": {}}}",
            c.token(),
            n.token(),
            self.ground.json(),
            self.road_height.json(),
            self.road_line.json(),
            self.widths,
            self.alone,
            self.numbered,
            self.parked,
            self.trees,
            self.buildings,
            self.lattice.is_none()
        )
    }
}

/// One side of a border: a brick's cut and its 2 m ground.
#[derive(Clone, Copy)]
pub(super) struct Side<'a> {
    pub scene: &'a Scene,
    pub ground: &'a Lattice,
}

/// The value of lattice `l` at its node on (x, z), if it holds one there.
pub(super) fn node(l: &Lattice, x: f64, z: f64) -> Option<f32> {
    let (fi, fk) = ((x - l.x0) / l.cell, (z - l.z0) / l.cell);
    let (i, k) = (fi.round(), fk.round());
    if (fi - i).abs() > 1e-6 || (fk - k).abs() > 1e-6 || i < 0.0 || k < 0.0 || i >= l.nx as f64 || k >= l.nz as f64 {
        return None;
    }
    let (i, k) = (i as usize, k as usize);
    l.present(i, k).then(|| l.get(i, k))
}

/// Every node of `l` held (i, k, [x, z]).
pub(super) fn nodes(l: &Lattice) -> impl Iterator<Item = (usize, usize, [f64; 2])> + '_ {
    l.tiles().flat_map(move |(ti, tk)| {
        let (is, ks) = l.tile_nodes(ti, tk);
        ks.flat_map(move |k| is.clone().map(move |i| (i, k))).filter(|&(i, k)| l.present(i, k)).map(move |(i, k)| (i, k, l.pos(i, k)))
    })
}

/// The roads of a cut by their own numbers (`world::keyed_pieces`).
fn lines(s: &Scene) -> HashMap<u32, Vec<&[RoadSample]>> {
    let mut out: HashMap<u32, Vec<&[RoadSample]>> = HashMap::new();
    for (r, pc) in s.roads.iter().zip(&s.world.roads) {
        out.entry(pc.id).or_default().push(&r.samples);
    }
    out
}

/// The point of road pieces `ls` nearest to `p`: its place, height and widths
/// ([asphalt left, right, verge, kerb left, right]); none when it lies beyond a piece's
/// end (the other side's cut ends there).
fn project(ls: &[&[RoadSample]], p: [f64; 2]) -> Option<([f64; 2], f64, [f64; 5])> {
    let mut best: Option<(f64, bool, ([f64; 2], f64, [f64; 5]))> = None;
    for l in ls {
        for (k, w) in l.windows(2).enumerate() {
            let (a, b) = (&w[0], &w[1]);
            let d = [b.p[0] - a.p[0], b.p[1] - a.p[1]];
            let ll = d[0] * d[0] + d[1] * d[1];
            if ll <= 0.0 {
                continue;
            }
            let t = ((p[0] - a.p[0]) * d[0] + (p[1] - a.p[1]) * d[1]) / ll;
            let end = (k == 0 && t < -1e-9) || (k + 2 == l.len() && t > 1.0 + 1e-9);
            let t = t.clamp(0.0, 1.0);
            let mix = |u: f64, v: f64| u + t * (v - u);
            let q = [mix(a.p[0], b.p[0]), mix(a.p[1], b.p[1])];
            let widths = [mix(a.hw[0], b.hw[0]), mix(a.hw[1], b.hw[1]), mix(a.verge, b.verge), mix(a.kerb[0], b.kerb[0]), mix(a.kerb[1], b.kerb[1])];
            let dist = (q[0] - p[0]).hypot(q[1] - p[1]);
            if best.as_ref().is_none_or(|(bd, _, _)| dist < *bd) {
                best = Some((dist, end, (q, mix(a.y, b.y), widths)));
            }
        }
    }
    best.filter(|b| !b.1).map(|b| b.2)
}

/// How brick `c` (`mine`) and its neighbour `n` (`theirs`) differ in their overlap.
pub(super) fn border(f: &S2Frame, c: Cell, mine: Side, n: Cell, theirs: Side) -> Border {
    let m = BRICK_MARGIN;
    let band = |x: f64, z: f64| world::near_cell(f, c, x, z, m) && world::near_cell(f, n, x, z, m);
    let mut b = Border::default();
    let (la, lb) = (mine.ground, theirs.ground);
    let (di, dk) = ((la.x0 - lb.x0) / la.cell, (la.z0 - lb.z0) / la.cell);
    if la.cell.to_bits() != lb.cell.to_bits() || di.fract() != 0.0 || dk.fract() != 0.0 {
        b.lattice = Some(format!("the ground's nodes lie elsewhere (a lattice from ({}, {}) every {} m against ({}, {}) every {} m)", la.x0, la.z0, la.cell, lb.x0, lb.z0, lb.cell));
    } else {
        b.ground = Spread::of(nodes(la).filter(|(_, _, p)| band(p[0], p[1])).filter_map(|(i, k, p)| node(lb, p[0], p[1]).map(|h| (la.get(i, k) - h).abs() as f64)).collect());
    }
    // Roads: each side's samples against the other side's road of the same own number,
    // both ways.
    let (ma, mb) = (lines(mine.scene), lines(theirs.scene));
    let (mut dh, mut dl) = (Vec::new(), Vec::new());
    for (one, other) in [(&ma, &mb), (&mb, &ma)] {
        for (id, ls) in one {
            let inside: Vec<&RoadSample> = ls.iter().flat_map(|l| l.iter()).filter(|q| band(q.p[0], q.p[1])).collect();
            if inside.is_empty() {
                continue;
            }
            let Some(them) = other.get(id) else {
                b.alone.push(*id);
                continue;
            };
            for q in inside {
                let Some((p, y, w)) = project(them, q.p) else { continue };
                dl.push((p[0] - q.p[0]).hypot(p[1] - q.p[1]));
                dh.push((y - q.y).abs());
                let own = [q.hw[0], q.hw[1], q.verge, q.kerb[0], q.kerb[1]];
                b.widths = (0..5).fold(b.widths, |a, k| a.max((w[k] - own[k]).abs()));
            }
        }
    }
    b.road_height = Spread::of(dh);
    b.road_line = Spread::of(dl);
    b.alone.sort();
    b.alone.dedup();
    // What stands in the overlap, on one side and not the other.
    fn apart<T: Ord>(a: BTreeSet<T>, b: BTreeSet<T>) -> usize {
        a.symmetric_difference(&b).count()
    }
    let numbered = |s: &Scene| -> BTreeSet<[u64; 7]> {
        s.roads
            .iter()
            .zip(&s.world.roads)
            .flat_map(|(r, pc)| r.samples.iter().enumerate().map(move |(k, q)| (pc, k, q)))
            .filter(|(_, _, q)| band(q.p[0], q.p[1]))
            .map(|(pc, k, q)| [q.p[0].to_bits(), q.p[1].to_bits(), pc.id as u64, q.s.to_bits(), pc.first as u64 + k as u64, pc.s0.to_bits(), pc.s1.to_bits()])
            .collect()
    };
    b.numbered = apart(numbered(mine.scene), numbered(theirs.scene));
    let parked = |s: &Scene| -> BTreeSet<[u64; 4]> { s.world.parked.iter().filter(|p| band(p.c[0], p.c[1])).map(|p| [p.kind as u64, p.c[0].to_bits(), p.c[1].to_bits(), p.yaw.to_bits()]).collect() };
    b.parked = apart(parked(mine.scene), parked(theirs.scene));
    let trees = |s: &Scene| -> BTreeSet<[u32; 4]> { s.trees.iter().filter(|t| band(t.p[0] as f64, t.p[2] as f64)).map(|t| [t.p[0].to_bits(), t.p[1].to_bits(), t.p[2].to_bits(), t.height.to_bits()]).collect() };
    b.trees = apart(trees(mine.scene), trees(theirs.scene));
    // (a building in the overlap: one with a corner there, by its own number, height and
    // floor)
    let buildings = |s: &Scene| -> BTreeSet<[u64; 3]> { s.buildings.iter().filter(|o| o.pts.iter().any(|p| band(p[0], p[1]))).map(|o| [world::building_key(o) as u64, o.height.to_bits(), o.floor.to_bits()]).collect() };
    b.buildings = apart(buildings(mine.scene), buildings(theirs.scene));
    b
}
