//! How much a bake's bricks differ from the bricks published beside them, measured where
//! both bricks hold the same ground and things: each kind over the margin a brick takes
//! from round its cell (the ground and land cover `BRICK_GROUND_MARGIN`, the road samples
//! and paved patches `world::PAVING_MARGIN`, the railway `world::RAIL_MARGIN`, everything
//! else `BRICK_MARGIN`), and only what the cut of both cells holds. Measured and reported
//! only: the bricks are baked independently and keep their bytes.

use super::*;
use crate::parking::Parked;
use crate::scenery_view::{centroid, dist, Core, Look, CORE_REACH};
use m7_scene::format::RoadSample;

/// A difference measured over many points: the largest and where it is, the typical (the
/// median) and how many points were compared.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Spread {
    pub most: f64,
    pub at: [f64; 2],
    pub typical: f64,
    pub count: usize,
}

impl Spread {
    fn of(mut v: Vec<(f64, [f64; 2])>) -> Spread {
        if v.is_empty() {
            return Spread::default();
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        Spread { most: v[v.len() - 1].0, at: v[v.len() - 1].1, typical: v[v.len() / 2].0, count: v.len() }
    }

    fn json(&self) -> String {
        format!("{{\"max\": {:.4}, \"at\": [{:.1}, {:.1}], \"typical\": {:.4}, \"count\": {}}}", self.most, self.at[0], self.at[1], self.typical, self.count)
    }

    fn say(&self) -> String {
        if self.most > 0.0 {
            format!("max {:.3} m at ({:.0}, {:.0}), typical {:.3} m ({})", self.most, self.at[0], self.at[1], self.typical, self.count)
        } else {
            format!("max {:.3} m, typical {:.3} m ({})", self.most, self.typical, self.count)
        }
    }
}

/// The kinds of things counted on a border: those standing in the overlap on one side and
/// not the other, compared whole (each with its own numbers in place of the brick's
/// indices).
pub(super) const THINGS: [&str; 17] = [
    "parked vehicles",
    "parked vehicles against their brick's own",
    "trees",
    "buildings",
    "church porches",
    "village core",
    "walls",
    "props",
    "rails",
    "barriers",
    "minor ways",
    "railway",
    "structures",
    "paved patches",
    "islands",
    "paint",
    "viaducts and portals",
];

/// What differs on one border.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Border {
    /// The two bricks' ground lattices lie on the same nodes; else what differs (no
    /// node-for-node comparison).
    pub nodes_meet: bool,
    pub lattice: String,
    /// The final ground and the ground as measured, node for node [m]; the nodes held on
    /// one side only.
    pub ground: Spread,
    pub measured: Spread,
    pub ground_one_side: usize,
    /// Land cover: nodes of another class, nodes held on one side only.
    pub cover: usize,
    pub cover_one_side: usize,
    /// Road height and the road line sideways, sample by sample against the other side's
    /// road of the same own number, both ways [m]; the largest difference of the widths
    /// (asphalt, verge, kerb) [m].
    pub road_height: Spread,
    pub road_line: Spread,
    pub widths: f64,
    /// The roads (own numbers) in the overlap on one side only.
    pub roads_one_side: Vec<u32>,
    /// Road samples on one side only (a sample moved counts on both), and samples in the
    /// same place whose own number or stations (the sample's, its number along the whole
    /// road, the whole road's first and last) differ.
    pub samples_moved: usize,
    pub samples_renumbered: usize,
    /// Per kind of `THINGS`: how many stand on one side and not the other.
    pub things: [usize; THINGS.len()],
}

impl Border {
    /// Whether the two sides are the same in the overlap.
    pub fn same(&self) -> bool {
        self.nodes_meet
            && self.ground.most == 0.0
            && self.measured.most == 0.0
            && self.ground_one_side + self.cover + self.cover_one_side == 0
            && self.road_height.most == 0.0
            && self.road_line.most == 0.0
            && self.widths == 0.0
            && self.roads_one_side.is_empty()
            && self.samples_moved + self.samples_renumbered == 0
            && self.things.iter().all(|&k| k == 0)
    }

    /// The differences in words.
    pub fn say(&self) -> String {
        let measured = if self.nodes_meet || self.ground.count > 0 {
            format!(
                "ground {} nodes, as measured {}, {} nodes on one side only; land cover {} nodes differ, {} on one side only",
                self.ground.say(),
                self.measured.say(),
                self.ground_one_side,
                self.cover,
                self.cover_one_side
            )
        } else {
            String::new()
        };
        // (the lattices that do not meet said first, what was measured of the others after)
        let ground = match (self.nodes_meet, measured.is_empty()) {
            (true, _) => measured,
            (false, true) => self.lattice.clone(),
            (false, false) => format!("{}; {measured}", self.lattice),
        };
        let things: Vec<String> = THINGS.iter().zip(self.things).filter(|(_, k)| *k > 0).map(|(w, k)| format!("{k} {w}")).collect();
        format!(
            "{ground}; road height {} samples; road line {}; widths max {:.3} m; roads on one side only {}; road samples moved {}, renumbered {}; on one side only: {}",
            self.road_height.say(),
            self.road_line.say(),
            self.widths,
            self.roads_one_side.len(),
            self.samples_moved,
            self.samples_renumbered,
            if things.is_empty() { "nothing else".to_string() } else { things.join(", ") }
        )
    }

    /// The same as one line of JSON, for brick `c` and its neighbour `n`.
    pub fn json(&self, c: Cell, n: Cell) -> String {
        let things: Vec<String> = THINGS.iter().zip(self.things).map(|(w, k)| format!("\"{w}\": {k}")).collect();
        format!(
            "{{\"brick\": \"{}\", \"neighbour\": \"{}\", \"nodes_meet\": {}, \"ground\": {}, \"measured\": {}, \"ground_one_side\": {}, \"cover\": {}, \"cover_one_side\": {}, \"road_height\": {}, \"road_line\": {}, \"widths\": {:.4}, \"roads_one_side\": {:?}, \"samples_moved\": {}, \"samples_renumbered\": {}, \"one_side\": {{{}}}}}",
            c.token(),
            n.token(),
            self.nodes_meet,
            self.ground.json(),
            self.measured.json(),
            self.ground_one_side,
            self.cover,
            self.cover_one_side,
            self.road_height.json(),
            self.road_line.json(),
            self.widths,
            self.roads_one_side,
            self.samples_moved,
            self.samples_renumbered,
            things.join(", ")
        )
    }
}

/// A brick read for its border: its cut, its 2 m ground as built and as measured, its look
/// and the parked vehicles it places.
#[derive(Clone)]
pub(super) struct Held {
    pub scene: Scene,
    pub ground: Lattice,
    pub measured: Lattice,
    pub look: Look,
    pub park: Vec<Parked>,
}

/// A brick's two objects read for its border.
pub(super) fn held(osm: &Object, open: &Object) -> Result<Held, String> {
    let BrickParts { scene, ground } = brick_parts(osm, open)?;
    let measured = IntLattice::from_bytes(open.get(HGTS).ok_or(format!("brick {}: no heights", open.cell.token()))?)?.lattice(bricks::from_cm);
    let look = Look::from_bytes(osm.get(LOOK).ok_or(format!("brick {}: no look", osm.cell.token()))?)?;
    let park = park_of(osm.get(PARK).unwrap_or_default())?;
    Ok(Held { scene, ground, measured, look, park })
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

/// Whether two lattices of `what` lie on the same nodes; else why not.
fn meet(what: &str, a: &Lattice, b: &Lattice) -> Result<(), String> {
    let (di, dk) = ((a.x0 - b.x0) / a.cell, (a.z0 - b.z0) / a.cell);
    if a.cell.to_bits() != b.cell.to_bits() || di.fract() != 0.0 || dk.fract() != 0.0 {
        return Err(format!("{what}'s nodes lie elsewhere (a lattice from ({}, {}) every {} m against ({}, {}) every {} m)", a.x0, a.z0, a.cell, b.x0, b.z0, b.cell));
    }
    Ok(())
}

/// Two lattices node for node where `band` holds, both ways: the differences where both
/// hold a node, and the nodes held by one only.
fn node_for_node(a: &Lattice, b: &Lattice, band: &dyn Fn(f64, f64) -> bool) -> (Vec<(f64, [f64; 2])>, usize) {
    let mut d = Vec::new();
    let mut one = 0;
    for (i, k, p) in nodes(a).filter(|(_, _, p)| band(p[0], p[1])) {
        match node(b, p[0], p[1]) {
            Some(h) => d.push(((a.get(i, k) - h).abs() as f64, p)),
            None => one += 1,
        }
    }
    one += nodes(b).filter(|(_, _, p)| band(p[0], p[1]) && node(a, p[0], p[1]).is_none()).count();
    (d, one)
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

/// How many of `a` and `b` (each side's keys of the things it holds in the overlap) stand
/// on one side only, each counted as often as it is held (two like trees on one side, one
/// on the other: one apart).
fn apart<T: Ord>(a: impl Iterator<Item = T>, b: impl Iterator<Item = T>) -> usize {
    let mut n: BTreeMap<T, i64> = BTreeMap::new();
    a.for_each(|t| *n.entry(t).or_default() += 1);
    b.for_each(|t| *n.entry(t).or_default() -= 1);
    n.values().map(|v| v.unsigned_abs() as usize).sum()
}

/// How brick `c` (`mine`) and its neighbour `n` (`theirs`) differ where both hold the
/// same ground and things.
pub(super) fn border(f: &S2Frame, c: Cell, mine: &Held, n: Cell, theirs: &Held) -> Border {
    // (a box round the overlap first: the outline's distance is worked out only inside it)
    let (bc, bn) = (f.bbox(c), f.bbox(n));
    let near = |x: f64, z: f64, m: f64| {
        x >= bc[0].max(bn[0]) - m && x <= bc[1].min(bn[1]) + m && z >= bc[2].max(bn[2]) - m && z <= bc[3].min(bn[3]) + m && world::near_cell(f, c, x, z, m) && world::near_cell(f, n, x, z, m)
    };
    let meets = |pts: &mut dyn Iterator<Item = [f64; 2]>, m: f64| {
        let pts: Vec<[f64; 2]> = pts.collect();
        world::meets_cell(f, c, pts.iter().copied(), m) && world::meets_cell(f, n, pts.iter().copied(), m)
    };
    let mut b = Border { nodes_meet: true, ..Border::default() };
    // Ground and land cover, node for node.
    let gm = BRICK_GROUND_MARGIN;
    let mut why = Vec::new();
    match meet("the ground", &mine.ground, &theirs.ground).and(meet("the measured ground", &mine.measured, &theirs.measured)) {
        Ok(()) => {
            let (d, one) = node_for_node(&mine.ground, &theirs.ground, &|x, z| near(x, z, gm));
            (b.ground, b.ground_one_side) = (Spread::of(d), one);
            // (the ground is built on the measured heights' nodes, `bricks::join_ground`: its
            // count of nodes on one side only stands for both)
            b.measured = Spread::of(node_for_node(&mine.measured, &theirs.measured, &|x, z| near(x, z, gm)).0);
        }
        Err(w) => why.push(w),
    }
    match meet("the land cover", &mine.scene.cover.cells, &theirs.scene.cover.cells) {
        Ok(()) => {
            let (d, one) = node_for_node(&mine.scene.cover.cells, &theirs.scene.cover.cells, &|x, z| near(x, z, gm));
            (b.cover, b.cover_one_side) = (d.iter().filter(|v| v.0 != 0.0).count(), one);
        }
        Err(w) => why.push(w),
    }
    if !why.is_empty() {
        (b.nodes_meet, b.lattice) = (false, why.join("; "));
    }
    // Roads: each side's samples against the other side's road of the same own number,
    // both ways.
    let pm = world::PAVING_MARGIN;
    let (ma, mb) = (lines(&mine.scene), lines(&theirs.scene));
    let (mut dh, mut dl) = (Vec::new(), Vec::new());
    for (one, other) in [(&ma, &mb), (&mb, &ma)] {
        for (id, ls) in one {
            let inside: Vec<&RoadSample> = ls.iter().flat_map(|l| l.iter()).filter(|q| near(q.p[0], q.p[1], pm)).collect();
            if inside.is_empty() {
                continue;
            }
            let Some(them) = other.get(id) else {
                b.roads_one_side.push(*id);
                continue;
            };
            for q in inside {
                let Some((p, y, w)) = project(them, q.p) else { continue };
                dl.push(((p[0] - q.p[0]).hypot(p[1] - q.p[1]), q.p));
                dh.push(((y - q.y).abs(), q.p));
                let own = [q.hw[0], q.hw[1], q.verge, q.kerb[0], q.kerb[1]];
                b.widths = (0..5).fold(b.widths, |a, k| a.max((w[k] - own[k]).abs()));
            }
        }
    }
    b.road_height = Spread::of(dh);
    b.road_line = Spread::of(dl);
    b.roads_one_side.sort();
    b.roads_one_side.dedup();
    // (each sample by its place: on one side only, or in both with another number)
    let numbered = |s: &Scene| -> BTreeMap<[u64; 2], [u64; 5]> {
        s.roads
            .iter()
            .zip(&s.world.roads)
            .flat_map(|(r, pc)| r.samples.iter().enumerate().map(move |(k, q)| (pc, k, q)))
            .filter(|(_, _, q)| near(q.p[0], q.p[1], pm))
            .map(|(pc, k, q)| ([q.p[0].to_bits(), q.p[1].to_bits()], [pc.id as u64, q.s.to_bits(), pc.first as u64 + k as u64, pc.s0.to_bits(), pc.s1.to_bits()]))
            .collect()
    };
    let (na, nb) = (numbered(&mine.scene), numbered(&theirs.scene));
    b.samples_moved = apart(na.keys(), nb.keys());
    b.samples_renumbered = na.iter().filter(|(p, v)| nb.get(*p).is_some_and(|w| w != *v)).count();
    // Things, each whole, by what a cut of both cells holds.
    let m = BRICK_MARGIN;
    let (x, y) = (mine, theirs);
    let mut k = 0;
    let mut count = |v: usize| {
        b.things[k] = v;
        k += 1;
    };
    let rec = |p: &m7_scene::format::ParkedRec| format!("{:?}", (p.kind, p.c.map(f64::to_bits), p.yaw.to_bits()));
    let recs = |s: &Held| s.scene.world.parked.iter().filter(|p| near(p.c[0], p.c[1], m)).map(rec).collect::<Vec<_>>();
    count(apart(recs(x).into_iter(), recs(y).into_iter()));
    // (a brick's own vehicles, as it places them, against the other side's record of them)
    let own = |s: &Held| -> Vec<String> {
        s.park
            .iter()
            .filter(|p| near(p.c[0], p.c[1], m))
            .map(|p| rec(&m7_scene::format::ParkedRec { kind: crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8, c: p.c, yaw: p.yaw }))
            .collect()
    };
    let of_cell = |s: &Held, cell: Cell| -> Vec<String> { s.scene.world.parked.iter().filter(|p| near(p.c[0], p.c[1], m) && f.cell(p.c[0], p.c[1], BRICK_LEVEL) == cell).map(rec).collect() };
    count(apart(own(x).into_iter(), of_cell(y, c).into_iter()) + apart(own(y).into_iter(), of_cell(x, n).into_iter()));
    let trees = |s: &Held| s.scene.trees.iter().filter(|t| near(t.p[0] as f64, t.p[2] as f64, m)).map(|t| format!("{t:?}")).collect::<Vec<_>>();
    count(apart(trees(x).into_iter(), trees(y).into_iter()));
    let in_band = |s: &Held| s.scene.buildings.iter().filter(|o| meets(&mut o.pts.iter().copied(), m)).map(|o| (world::building_key(o), format!("{o:?}"))).collect::<Vec<_>>();
    count(apart(in_band(x).into_iter().map(|o| o.1), in_band(y).into_iter().map(|o| o.1)));
    // (a building in the overlap a porch on one side and not on the other)
    let porches = |s: &Held| in_band(s).into_iter().map(|o| o.0).filter(|k| s.look.porches.contains(k)).collect::<Vec<_>>();
    count(apart(porches(x).into_iter(), porches(y).into_iter()));
    // (the core both sides keep, not the same; or kept by one side only where the other
    // holds a building within its reach, by which a brick keeps it, `Look::of`)
    let keeps = |s: &Held, c: &Core| s.scene.buildings.iter().any(|o| o.pts.len() >= 3 && dist(centroid(&o.pts), c.at) <= CORE_REACH);
    count(usize::from(match (&x.look.core, &y.look.core) {
        (Some(a), Some(b)) => a != b,
        (Some(a), None) => keeps(y, a),
        (None, Some(b)) => keeps(x, b),
        (None, None) => false,
    }));
    let walls = |s: &Held| s.scene.walls.iter().filter(|w| meets(&mut w.pts.iter().copied(), m)).map(|w| format!("{w:?}")).collect::<Vec<_>>();
    count(apart(walls(x).into_iter(), walls(y).into_iter()));
    // (a town or name sign by the name of the place it names, not by its number in the
    // brick's list; a no-exit sign by its place and heading alone: its value is the whole
    // scene's index of its street, which a published brick no longer maps to the street's
    // own number; every other value as it is)
    let props = |s: &Held| {
        use m7_scene::format::{prop, Prop};
        s.scene
            .props
            .iter()
            .filter(|p| near(p.p[0], p.p[2], m))
            .map(|p| {
                let named = matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT | prop::NAME_SIGN) && p.value >= 0.0;
                let name = named.then(|| s.look.places.iter().find(|(k, _)| *k as f32 == p.value).map(|(_, n)| n.clone())).flatten();
                let value = if named || p.kind == prop::NO_EXIT { 0.0 } else { p.value };
                format!("{:?} {name:?}", Prop { value, ..*p })
            })
            .collect::<Vec<_>>()
    };
    count(apart(props(x).into_iter(), props(y).into_iter()));
    let line3 = |v: &[m7_scene::format::Line3], mm: f64| v.iter().filter(|l| meets(&mut l.pts.iter().map(|p| [p[0], p[2]]), mm)).map(|l| format!("{l:?}")).collect::<Vec<_>>();
    count(apart(line3(&x.scene.rails, m).into_iter(), line3(&y.scene.rails, m).into_iter()));
    count(apart(line3(&x.scene.barriers, m).into_iter(), line3(&y.scene.barriers, m).into_iter()));
    count(apart(line3(&x.scene.minor, m).into_iter(), line3(&y.scene.minor, m).into_iter()));
    let rm = m.max(world::RAIL_MARGIN);
    count(apart(line3(&x.scene.railway, rm).into_iter(), line3(&y.scene.railway, rm).into_iter()));
    // (a structure by its road's own number; those whose stretch of road comes into the
    // overlap, which a cut keeps whole)
    let structures = |s: &Held| {
        s.scene
            .structures
            .iter()
            .filter_map(|st| {
                let (r, pc) = (s.scene.roads.get(st.road as usize)?, s.scene.world.roads.get(st.road as usize)?);
                let (a, b) = (st.s[0].min(st.s[1]), st.s[0].max(st.s[1]));
                r.samples.iter().any(|q| q.s >= a && q.s <= b && near(q.p[0], q.p[1], m)).then(|| format!("{:?}", m7_scene::format::Structure { road: pc.id, ..st.clone() }))
            })
            .collect::<Vec<_>>()
    };
    count(apart(structures(x).into_iter(), structures(y).into_iter()));
    let patches = |s: &Held| {
        s.scene.patches.iter().filter(|p| meets(&mut [[p.x0, p.z0], [p.x0 + p.cell * (p.nx - 1) as f64, p.z0 + p.cell * (p.nz - 1) as f64]].into_iter(), m.max(pm))).map(|p| format!("{p:?}")).collect::<Vec<_>>()
    };
    count(apart(patches(x).into_iter(), patches(y).into_iter()));
    let islands = |s: &Held| s.scene.islands.iter().filter(|o| meets(&mut o.pts.iter().copied(), m)).map(|o| format!("{o:?}")).collect::<Vec<_>>();
    count(apart(islands(x).into_iter(), islands(y).into_iter()));
    let paint = |s: &Held| s.scene.paint.iter().filter(|o| meets(&mut o.pts.iter().copied(), m)).map(|o| format!("{o:?}")).collect::<Vec<_>>();
    count(apart(paint(x).into_iter(), paint(y).into_iter()));
    let scenery = |s: &Held| s.scene.scenery.iter().filter(|o| meets(&mut o.pts.iter().map(|p| [p[0], p[2]]).chain(o.ends.into_iter().flatten()), m)).map(|o| format!("{o:?}")).collect::<Vec<_>>();
    count(apart(scenery(x).into_iter(), scenery(y).into_iter()));
    b
}
