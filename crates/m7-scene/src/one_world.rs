//! One world: the scene as one set of triangles per `PIECE` m piece, built once when the
//! piece is first asked for, read by the physics and drawn by the picture.
//!
//! Every triangle comes from the same build (`add`) and carries its data: its surface,
//! whether it is solid or pass-through, and its rank. A triangle of a higher rank cuts the
//! ground-like triangles of lower ranks out of the cells it covers (a road out of its banks,
//! its banks out of the 2 m grid) and gives them its height along the cut, so the ground has
//! no gap there (`close`); rank `STANDS` (rails, barriers) cuts nothing
//! and reaches below the ground it stands on. The index is per 2 m cell: the triangles
//! meeting it. Every solid is closed: a face looks up (a top, the ground) or down (an
//! underside, a ceiling), and its sides stand between. A reading finds the cell, then the
//! faces over the point: the first face above the point looking up means the point is
//! inside that solid, and it reads that top; else the point is in the open and reads the
//! highest face under it looking up. Any number of layers in a cell (a roof, a deck over a
//! road, a tunnel) is data.
//!
//! A piece never changes once built. A face that something has pushed is in a list of its own
//! (`moved`), in the cells it covers now; one found in a piece is asked whether it has moved,
//! and passed over if it has. A wheel's reading, a body's contact and the picture all look
//! at the two.
//!
//! Where two pieces meet, or a piece and the far field, the line between them is worked
//! out once (`Edge`), from the two rows of cells along it: both sides take its points, so
//! they share them to the bit whatever stands on either side, and nobody builds a piece
//! to know another's edge.
//!
//! Sources, each made into triangles here:
//! - the 2 m grid of the scene's heights, split along (i, k)-(i + 1, k + 1) (rank 0);
//! - each road's cross-section between two sections as flat strips: asphalt, verge or
//!   pavement (rank 2), and the bank or cut beyond, from the formation's edge at
//!   `BANK_SLOPE` (`WALL_SLOPE` where a wall holds it) down or up to the grid (rank 1);
//!   none on a bridge or in a tunnel, where the road's strips cut nothing;
//! - the junction patches' baked surface, its 0.5 m cells where any node is paved or within
//!   the 1 m verge (rank 3);
//! - the railway's bed, a strip along the line (rank 2);
//! - guard rails and barriers as prisms reaching `FOOT` below their
//!   base (rank `STANDS`);
//! - the sea as a pass-through plane over the grid's cells under it.

use crate::format::{Cover, StructKind};
use crate::terrain::{SceneTerrain, Surface};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;

mod close;
#[cfg(test)]
mod closed_tests;
#[cfg(test)]
mod fan_tests;
mod moved;
#[cfg(test)]
mod moved_tests;
pub use moved::{Met, Push};

/// The side of a piece [m] (the picture's chunk).
pub const PIECE: f64 = 256.0;
/// The side of an index cell [m] (the grid's).
pub const CELL: f64 = 2.0;
const N: usize = (PIECE / CELL) as usize;
/// A bridge's deck slab, its underside this far under the road surface [m]: the depth the
/// picture draws it at (`structures_view`), an estimate for a generic road bridge's slab
/// and beams (flagged). A tunnel's ceiling is its bore's clear height over the road
/// (`Structure::height`, baked).
pub const DECK: f64 = 1.0;
/// Rank of the things that stand on the ground and cut nothing.
pub const STANDS: u8 = 255;
/// How far a standing thing reaches below its base [m] (rule 5; chosen, flagged).
const FOOT: f64 = 0.5;
/// A bank's slope, rise per metre (the old embankment's figure, `EMBANK_SLOPE`).
const BANK_SLOPE: f64 = 0.65;
/// A cut face held by a retaining wall, rise per metre (the old `WALL_SLOPE`).
const WALL_SLOPE: f64 = 40.0;
/// The farthest a bank reaches past the formation's edge [m] (the old `BLEND1`).
const BANK_MAX: f64 = 24.0;
/// The railway bed's half width [m] (the old `RAIL_HALF`).
const BED_HALF: f64 = 3.5;
/// A minor road's half width [m] (the old strip's, `MINOR_REACH` less its 1 m of earth).
const MINOR_HALF: f64 = 2.0;
/// A face smaller than this that has left the plane it was made on is drawn but not solid
/// [m^2]: a body would catch on it (chosen: 1 cm by 2 cm).
const SLIVER: f64 = 1e-4;
/// Parts of a cut smaller than this are dropped [m^2] (rounding).
const SPECK: f64 = 1e-9;

/// One triangle of the world: corners relative to its piece's corner (x0, 0, z0), its
/// plane `y = a x + b z + c` in the same frame (NaN for a vertical face), its surface,
/// and whether a wheel or a body meets it.
#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub p: [[f32; 3]; 3],
    pub plane: [f32; 3],
    pub surface: Surface,
    pub solid: bool,
    /// Drawn by this piece (a whole triangle shared with a neighbouring piece is drawn by
    /// the piece holding its centroid).
    pub own: bool,
    /// A thing standing on the ground (a wall, a house, a tree, a rail), drawn by its own
    /// shape; the rest is the ground the picture draws from here.
    pub stands: bool,
    /// How the solid gives under a body pushing on it (`None`: rigid).
    pub give: Option<&'static Give>,
    /// The face looks down (an underside, a ceiling): a point under it is in the open.
    pub down: bool,
    /// A face that bends: each corner moves with a node of a guard rail's line.
    pub bend: Option<Bend>,
    /// The closed solid it bounds (0: the ground's, no solid of its own).
    pub body: u32,
}

/// The guard rail line (`World::rails`) and the node of each corner of a face that bends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub line: u32,
    pub node: [u32; 3],
}

impl Bend {
    /// Its line and its lowest node.
    fn first(&self) -> (u32, u32) {
        let [a, b, c] = self.node;
        (self.line, a.min(b).min(c))
    }
}

/// A guard rail's line as the world bends it: every `RAIL_NODE` m along it, a node's
/// point at the rail's base, the line's left normal there (on the ground), and how far the
/// node has been pushed along that normal [m] (f32 bits; 0 as built; `SceneTerrain::push`).
/// The rail's faces are drawn and met where their nodes are.
pub struct RailLine {
    pub pts: Vec<[f64; 3]>,
    pub nl: Vec<[f64; 2]>,
    dent: Vec<AtomicU32>,
}

/// A guard rail's nodes are this far apart along it [m] (the deflection model's, as on
/// main: the beam is continuous, a dent spreads over its neighbours).
pub const RAIL_NODE: f64 = 0.5;
/// A rail post's side [m] and spacing [nodes] (posts every 2 m, as main drew them; a
/// solid that gives with its node: estimates).
const POST: f64 = 0.1;
const POST_EVERY: usize = 4;

impl RailLine {
    fn new(pts: &[[f64; 3]]) -> RailLine {
        let mut out: Vec<[f64; 3]> = Vec::new();
        for w in pts.windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
            let n = (l / RAIL_NODE).round().max(1.0) as usize;
            for k in 0..n {
                let u = k as f64 / n as f64;
                out.push(std::array::from_fn(|i| w[0][i] + u * (w[1][i] - w[0][i])));
            }
        }
        if let Some(&e) = pts.last() {
            out.push(e);
        }
        let m = out.len();
        let nl = (0..m)
            .map(|i| {
                let (a, b) = (out[i.saturating_sub(1)], out[(i + 1).min(m - 1)]);
                let l = (b[0] - a[0]).hypot(b[2] - a[2]).max(1e-9);
                [-(b[2] - a[2]) / l, (b[0] - a[0]) / l]
            })
            .collect();
        RailLine {
            pts: out,
            nl,
            dent: (0..m).map(|_| AtomicU32::new(0)).collect(),
        }
    }

    /// How far node `k` has been pushed along its left normal [m].
    pub fn dent(&self, k: usize) -> f64 {
        f32::from_bits(self.dent[k].load(Ordering::Relaxed)) as f64
    }

    pub fn len(&self) -> usize {
        self.pts.len()
    }

    /// The side the line has been pushed to (+1: along its left normal), if it is dented:
    /// a rail bends away from the road it guards, the same way all along.
    pub fn pushed(&self) -> Option<f64> {
        (0..self.len())
            .map(|k| self.dent(k))
            .find(|&d| d != 0.0)
            .map(f64::signum)
    }
}

/// How a solid gives under a body: its elastic stiffness at one contact, then its
/// force against its permanent deflection, piecewise linear through `knots`
/// ((deflection [m], force [N])), then a backstop of `back` N/m up to `cap` N, where it
/// tears away and gives at `cap`.
#[derive(Debug, PartialEq)]
pub struct Give {
    pub k: f64,
    pub knots: [(f64, f64); 3],
    pub back: f64,
    pub cap: f64,
}

/// A W-beam guard rail on posts, its beam's faces: elastic at 3 MN/m at one contact
/// before its posts yield; the posts start to turn in the soil at ~20 kN, post bending and
/// beam tension build the force to 60 kN at 0.45 m and 90 kN at 0.9 m, then the rail is
/// taut on flattened posts (stiff backstop: the deflection stays near 1 m) up to 250 kN,
/// where the beam tears off its posts (a 12-gauge W-beam splice holds ~400 kN of tension).
/// (Engineering estimates from published crash-test descriptions, as the contact model's
/// rail had them.)
pub static W_BEAM: Give = Give {
    k: 3.0e6,
    knots: [(0.0, 20e3), (0.45, 60e3), (0.9, 90e3)],
    back: 2e6,
    cap: 250e3,
};

/// Height range of a W-beam guard rail's beam above the rail's base (its road-side
/// ground) [m]: 0.31 m deep, top at about 0.8 m (as drawn), 0.24 m from face to back
/// with its blockouts; the posts below stand within its depth (simplified, flagged at
/// `POST`).
pub const RAIL_BEAM: [f64; 2] = [0.45, 0.80];
const RAIL_DEPTH: f64 = 0.24;
/// A concrete end barrier: 0.7 m wide at its base, to 1.3 m above its base (the
/// New-Jersey profile's slopes left out: a block; flagged).
const BARRIER: (f64, f64) = (0.7, 1.3);

impl Tri {
    /// Whether a reading can land on the face: a solid one with a height to give (an upright
    /// face has none).
    fn readable(&self) -> bool {
        self.solid && !self.plane[0].is_nan()
    }

    /// Whether (x, z) (piece frame) lies over the triangle.
    #[inline]
    fn holds(&self, x: f32, z: f32) -> bool {
        let [a, b, c] = self.p;
        let e = |p: [f32; 3], q: [f32; 3]| (q[0] - p[0]) * (z - p[2]) - (q[2] - p[2]) * (x - p[0]);
        let (d0, d1, d2) = (e(a, b), e(b, c), e(c, a));
        let eps = 1e-6;
        (d0 >= -eps && d1 >= -eps && d2 >= -eps) || (d0 <= eps && d1 <= eps && d2 <= eps)
    }
}

/// Faces listed per cell: which of them meet each.
struct Listed {
    /// Per cell, the range of `items` that lists its faces.
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Listed {
    /// Over `n` cells, from (cell, face) in order of cell.
    fn new(n: usize, per: &[(u32, u32)]) -> Listed {
        let mut start = vec![0; n + 1];
        for p in per {
            start[p.0 as usize + 1] += 1;
        }
        for c in 0..n {
            start[c + 1] += start[c];
        }
        Listed {
            start,
            items: per.iter().map(|p| p.1).collect(),
        }
    }

    #[inline]
    fn of(&self, c: usize) -> &[u32] {
        &self.items[self.start[c] as usize..self.start[c + 1] as usize]
    }
}

/// The triangles of one piece and its index (cells row by row along x).
pub struct Piece {
    pub x0: f64,
    pub z0: f64,
    all: Listed,
    /// ... those a reading can land on (`Tri::readable`).
    readable: Listed,
    pub tris: Vec<Tri>,
}

impl Piece {
    /// The triangles meeting cell (i, k) of the piece, where the scene put them.
    #[inline]
    fn cell(&self, i: usize, k: usize) -> impl Iterator<Item = &Tri> {
        self.all
            .of(k * N + i)
            .iter()
            .map(|&j| &self.tris[j as usize])
    }
}

/// The world's pieces over the scene's extent, each built on first use.
pub struct World {
    kx0: i32,
    kz0: i32,
    nx: usize,
    nz: usize,
    pieces: Vec<OnceLock<Piece>>,
    /// The lines between the pieces: per piece corner, the one along x and the one along z.
    edges: Vec<[OnceLock<Edge>; 2]>,
    /// The guard rails' lines, their nodes and dents (`RailLine`).
    pub rails: Vec<RailLine>,
    /// Counts the dents made (the picture redraws the rails when it changes).
    dents_made: AtomicU32,
    /// The faces that have moved.
    hand: moved::Hand,
}

impl World {
    /// The pieces over [x0, x1] x [z0, z1] (and one more around it).
    pub fn new(x0: f64, x1: f64, z0: f64, z1: f64, rails: &[crate::format::Line3]) -> World {
        let kx0 = (x0 / PIECE).floor() as i32 - 1;
        let kz0 = (z0 / PIECE).floor() as i32 - 1;
        let nx = ((x1 / PIECE).floor() as i32 + 2 - kx0) as usize;
        let nz = ((z1 / PIECE).floor() as i32 + 2 - kz0) as usize;
        World {
            kx0,
            kz0,
            nx,
            nz,
            pieces: (0..nx * nz).map(|_| OnceLock::new()).collect(),
            edges: (0..(nx + 1) * (nz + 1))
                .map(|_| Default::default())
                .collect(),
            rails: rails.iter().map(|l| RailLine::new(&l.pts)).collect(),
            dents_made: AtomicU32::new(0),
            hand: Default::default(),
        }
    }

    fn slot(&self, key: (i32, i32)) -> Option<&OnceLock<Piece>> {
        let (i, k) = (key.0 - self.kx0, key.1 - self.kz0);
        (i >= 0 && k >= 0 && (i as usize) < self.nx && (k as usize) < self.nz)
            .then(|| &self.pieces[k as usize * self.nx + i as usize])
    }

    /// Every rail straight again (a drive in the scene starts).
    pub fn straighten(&self) {
        self.hand.clear(|| {
            for n in self.rails.iter().flat_map(|l| &l.dent) {
                n.store(0f32.to_bits(), Ordering::Relaxed);
            }
        });
        self.dents_made.fetch_add(1, Ordering::Release);
    }

    /// Counts the pushes made in this world (it changes with each, once its faces are found
    /// where they are).
    pub fn dents_made(&self) -> u32 {
        self.dents_made.load(Ordering::Acquire)
    }

    /// The faces that can move drawn with piece `key`, where they are now (nothing if it is
    /// not built).
    pub fn bending(&self, key: (i32, i32), mut f: impl FnMut(&Met)) {
        let Some(p) = self.built_piece(key) else {
            return;
        };
        let moved = self.hand.held();
        let o = [p.x0, p.z0];
        let has = |t: &Tri| moved.as_ref().is_some_and(|m| m.has(t, o));
        for t in p
            .tris
            .iter()
            .filter(|t| t.bend.is_some() && t.own && !has(t))
        {
            f(&Met::still(t, o));
        }
        if let Some(m) = &moved {
            m.over(key, f);
        }
    }

    /// The piece with key `key` if it is built (builds nothing).
    pub fn built_piece(&self, key: (i32, i32)) -> Option<&Piece> {
        self.slot(key)?.get()
    }

    /// How many pieces are built.
    pub fn built(&self) -> usize {
        self.pieces.iter().filter(|p| p.get().is_some()).count()
    }
}

/// The key of the piece holding (x, z).
#[inline]
pub fn key_of(x: f64, z: f64) -> (i32, i32) {
    ((x / PIECE).floor() as i32, (z / PIECE).floor() as i32)
}

impl SceneTerrain {
    /// The piece with key `key` (built now if it is not yet), or `None` outside the world.
    pub fn piece(&self, key: (i32, i32)) -> Option<&Piece> {
        Some(self.world().slot(key)?.get_or_init(|| build(self, key)))
    }

    /// The line from the corner of piece `key` along +x, or +z where `along_z` (worked out
    /// now if it is not yet), or `None` outside the world.
    pub fn edge(&self, key: (i32, i32), along_z: bool) -> Option<&Edge> {
        let w = self.world();
        let (i, k) = (key.0 - w.kx0, key.1 - w.kz0);
        if i < 0 || k < 0 || i as usize > w.nx || k as usize > w.nz {
            return None;
        }
        let e = &w.edges[k as usize * (w.nx + 1) + i as usize][along_z as usize];
        Some(e.get_or_init(|| Edge::new(self, key, along_z)))
    }

    /// `f` of each face a reading can land on over (x, z), where it is now, and its height
    /// there; `None` outside the world.
    #[inline]
    fn over(&self, x: f64, z: f64, mut f: impl FnMut(&Tri, f32)) -> Option<()> {
        let key = key_of(x, z);
        let p = self.piece(key)?;
        let (lx, lz) = (x - p.x0, z - p.z0);
        let i = ((lx / CELL) as usize).min(N - 1);
        let k = ((lz / CELL) as usize).min(N - 1);
        let (lx, lz) = (lx as f32, lz as f32);
        let mut at = |t: &Tri| f(t, t.plane[0] * lx + t.plane[1] * lz + t.plane[2]);
        let c = |key: i32, i: usize| key * N as i32 + i as i32;
        self.world().hand.with(|moved| {
            let here = moved.and_then(|m| m.at(c(key.0, i), c(key.1, k)));
            for &j in p.readable.of(k * N + i) {
                let t = &p.tris[j as usize];
                if t.holds(lx, lz) && !here.is_some_and(|h| h.has(t)) {
                    at(t);
                }
            }
            if let Some(h) = here {
                h.readable().filter(|t| t.holds(lx, lz)).for_each(at);
            }
        });
        Some(())
    }

    /// The solid surface a point at height `y` over (x, z) belongs to: inside a solid (the
    /// first face above the point looks up), that solid's top; in the open, the highest
    /// face under the point looking up (the lowest looking up where there is none). Its
    /// height and surface; `None` where no solid lies over the point (outside the world).
    #[inline]
    pub fn reading(&self, x: f64, z: f64, y: f64) -> Option<(f64, Surface)> {
        let yq = y as f32;
        let mut below: Option<(f32, Surface)> = None;
        let mut above: Option<(f32, bool, Surface)> = None;
        let mut lowest: Option<(f32, Surface)> = None;
        self.over(x, z, |t, h| {
            if !t.down && lowest.is_none_or(|b| h < b.0) {
                lowest = Some((h, t.surface));
            }
            if h <= yq {
                if !t.down && below.is_none_or(|b| h > b.0) {
                    below = Some((h, t.surface));
                }
            } else if above.is_none_or(|b| h < b.0) {
                above = Some((h, t.down, t.surface));
            }
        })?;
        match above {
            Some((h, false, s)) => Some((h, s)),
            _ => below.or(lowest),
        }
        .map(|(h, s)| (h as f64, s))
    }

    /// The height of the world at (x, z) for a point at height `y` (`reading`; the grid
    /// outside the world).
    #[inline]
    pub fn height_near_y(&self, x: f64, z: f64, y: f64) -> f64 {
        match self.reading(x, z, y) {
            Some((h, _)) => h,
            None => self.grid().sample(x, z),
        }
    }

    /// The top of the world at (x, z): what is seen from above.
    #[inline]
    pub fn top(&self, x: f64, z: f64) -> f64 {
        self.height_near_y(x, z, f64::INFINITY)
    }

    /// A level over the ground at (x, z): the highest face looking up where something has
    /// an underside over the lowest (a deck, a roof), else `None`.
    pub fn level_at(&self, x: f64, z: f64) -> Option<f64> {
        let lo = self.reading(x, z, f64::NEG_INFINITY)?.0;
        let mut over = false;
        self.over(x, z, |t, h| over |= t.down && h as f64 > lo)?;
        over.then(|| self.top(x, z))
    }

    /// The surface the world has at (x, z) for a point at height `y`.
    pub fn surface_at(&self, x: f64, z: f64, y: f64) -> Surface {
        match self.reading(x, z, y) {
            Some((_, s)) => s,
            None => Surface::Ground(self.cover_at(x, z)),
        }
    }

    /// Every solid triangle meeting the cells over [x0, x1] x [z0, z1], where it is now (a
    /// triangle meeting several cells is visited once per cell): what a body's boxes meet.
    pub fn solids(&self, x0: f64, x1: f64, z0: f64, z1: f64, mut f: impl FnMut(&Met)) {
        let moved = self.world().hand.held();
        let (a, b) = (key_of(x0, z0), key_of(x1, z1));
        for kz in a.1..=b.1 {
            for kx in a.0..=b.0 {
                let o = [kx as f64 * PIECE, kz as f64 * PIECE];
                let c = |v: f64, o: f64| (((v - o) / CELL).floor().max(0.0) as usize).min(N - 1);
                let (i0, i1, k0, k1) = (c(x0, o[0]), c(x1, o[0]), c(z0, o[1]), c(z1, o[1]));
                // (nothing is met outside the world, moved there or not)
                let Some(p) = self.piece((kx, kz)) else {
                    continue;
                };
                for (i, k) in (k0..=k1).flat_map(|k| (i0..=i1).map(move |i| (i, k))) {
                    let n = N as i32;
                    let here = moved
                        .as_ref()
                        .and_then(|m| m.at(kx * n + i as i32, kz * n + k as i32));
                    for t in p.cell(i, k) {
                        if t.solid && !here.is_some_and(|h| h.has(t)) {
                            f(&Met::still(t, o));
                        }
                    }
                    for m in here.iter().flat_map(|h| h.all(o)) {
                        if m.tri.solid {
                            f(&m);
                        }
                    }
                }
            }
        }
    }
}

/// A triangle as made, before it is cut and indexed (world frame).
struct Src {
    p: [[f64; 3]; 3],
    surface: Surface,
    solid: bool,
    rank: u8,
    give: Option<&'static Give>,
    down: bool,
    bend: Option<Bend>,
    body: u32,
}

/// A convex polygon in the plan (x, z).
type Poly = Vec<[f64; 2]>;

fn area(p: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        a += u[0] * v[1] - v[0] * u[1];
    }
    0.5 * a
}

/// The middle of the area of an outline (x, z), inside it where it is convex (its corners'
/// mean where it has no area).
fn middle(p: &[[f64; 3]]) -> [f64; 2] {
    let n = p.len() as f64;
    let c = [0, 2].map(|i| p.iter().map(|v| v[i]).sum::<f64>() / n);
    // (from the corners' mean: far from the frame's centre the products keep their digits)
    let (mut m, mut size) = ([0.0; 2], 0.0);
    for i in 0..p.len() {
        let [u, v] = [p[i], p[(i + 1) % p.len()]].map(|q| [q[0] - c[0], q[2] - c[1]]);
        let a = u[0] * v[1] - v[0] * u[1];
        size += a;
        m = [m[0] + a * (u[0] + v[0]), m[1] + a * (u[1] + v[1])];
    }
    if size.abs() < 2.0 * SPECK {
        return c;
    }
    [c[0] + m[0] / (3.0 * size), c[1] + m[1] / (3.0 * size)]
}

/// The triangles of a convex outline, with no more corners than its own: the best shaped
/// ear first, and none that leaves only corners on one line (a side can hold many).
fn faces(p: &[[f64; 3]], mut f: impl FnMut([[f64; 3]; 3])) {
    let double =
        |[a, b, c]: [[f64; 3]; 3]| (b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0]);
    let mut ring = p.to_vec();
    let mut left: f64 = (1..p.len() - 1)
        .map(|e| double([p[0], p[e], p[e + 1]]))
        .sum();
    while ring.len() > 3 {
        let n = ring.len();
        let ear = |i: usize| [ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]];
        let shape = |i: usize| {
            let t = ear(i);
            let size = double(t) * left.signum();
            let side =
                |a: usize, b: usize| (t[a][0] - t[b][0]).powi(2) + (t[a][2] - t[b][2]).powi(2);
            let long = side(0, 1).max(side(1, 2)).max(side(2, 0));
            (size > 0.0 && left.abs() - size > 2.0 * SPECK).then(|| (size / long, i))
        };
        let best = (0..n).filter_map(shape).max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, i)) = best else { break };
        let t = ear(i);
        left -= double(t);
        f(t);
        ring.remove(i);
    }
    for e in 1..ring.len() - 1 {
        f([ring[0], ring[e], ring[e + 1]]);
    }
}

/// The part of `p` on the left of the line a -> b (`keep` true) or on its right.
fn clip(p: &[[f64; 2]], a: [f64; 2], b: [f64; 2], keep: bool) -> Poly {
    let side = |q: [f64; 2]| {
        let s = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
        if keep {
            s
        } else {
            -s
        }
    };
    let mut out = Vec::with_capacity(p.len() + 1);
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        let (su, sv) = (side(u), side(v));
        if su >= 0.0 {
            out.push(u);
        }
        if (su >= 0.0) != (sv >= 0.0) {
            let t = su / (su - sv);
            out.push([u[0] + t * (v[0] - u[0]), u[1] + t * (v[1] - u[1])]);
        }
    }
    out
}

/// `p` minus the convex polygon `c` (counter-clockwise): convex parts larger than `SPECK`.
fn subtract(p: Poly, c: &[[f64; 2]], out: &mut Vec<Poly>) {
    let mut rest = p;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        let outside = clip(&rest, a, b, false);
        if outside.len() >= 3 && area(&outside).abs() > SPECK {
            out.push(outside);
        }
        rest = clip(&rest, a, b, true);
        if rest.len() < 3 || area(&rest).abs() <= SPECK {
            return;
        }
    }
}

fn ccw(mut p: Poly) -> Poly {
    if area(&p) < 0.0 {
        p.reverse();
    }
    p
}

/// The plane y = a x + b z + c through three points (NaN where they stand vertical).
fn plane_of(p: &[[f64; 3]; 3]) -> [f64; 3] {
    let (u, v) = (
        [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]],
        [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]],
    );
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if n[1].abs() < 1e-3 * len.max(1e-12) {
        return [f64::NAN; 3];
    }
    let (a, b) = (-n[0] / n[1], -n[2] / n[1]);
    [a, b, p[0][1] - a * p[0][0] - b * p[0][2]]
}

/// The made triangles of piece `key` and their index.
fn build(t: &SceneTerrain, key: (i32, i32)) -> Piece {
    let (x0, z0) = (key.0 as f64 * PIECE, key.1 as f64 * PIECE);
    let bb = [x0, x0 + PIECE, z0, z0 + PIECE];
    let t0 = std::time::Instant::now();
    let mut src = ground(t, bb);
    add_standing(t, bb, &mut src);
    let t1 = t0.elapsed();
    let edges = [
        t.edge(key, false),
        t.edge((key.0, key.1 + 1), false),
        t.edge(key, true),
        t.edge((key.0 + 1, key.1), true),
    ];
    let t2 = t0.elapsed();
    let n = src.len();
    let p = index(x0, z0, &src, edges);
    if std::env::var("OW_PROFILE").is_ok() {
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
        eprintln!(
            "piece {key:?}: made in {:.1} ms, edges {:.1}, cut and index {:.1}; {n} made, {} kept",
            ms(t1),
            ms(t2 - t1),
            ms(t0.elapsed() - t2),
            p.tris.len()
        );
    }
    p
}

/// The triangles of the ground over `bb` (whole cells), before they are cut: the grid, the
/// roads, the junction patches and the railway.
fn ground(t: &SceneTerrain, bb: [f64; 4]) -> Vec<Src> {
    let mut src = Vec::new();
    add_grid(t, bb, &mut src);
    add_roads(t, bb, &mut src);
    add_patches(t, bb, &mut src);
    add_railway(t, bb, &mut src);
    src
}

/// The line between two pieces: the ground's points along it, in order, (along, height)
/// with the along coordinate the world's x or z. It has a point at every corner of the 2 m
/// cells and wherever the cut ground of either side has a corner on it (a road's edge, a
/// bank's toe); where the ground steps there are two points at one place, the height
/// before and the one after. Every place is a multiple of `EDGE_GRID`, so that
/// a side holding it relative to its own corner (a multiple of `PIECE`) gives back the
/// same bits.
pub struct Edge {
    pub points: Vec<[f64; 2]>,
}

/// Points of an edge nearer than this along it are one [m] (chosen: under what a picture
/// shows from a car, and over the rounding of the two sides' cuts).
const EDGE_MERGE: f64 = 1e-3;
/// The places along an edge are multiples of this [m], 0.12 mm: a piece holds them from its
/// own corner, at most `PIECE` away, where an `f32` (24 bits) has them exact, as it does up
/// to 2 km. The picture's meshes are measured from the scene's middle, up to about 15 km:
/// there an `f32` steps by 0.5 mm from 4 km and by 1 mm from 8 km (2^13 m / 2^23), so a drawn
/// place is off by up to 0.25 mm and 0.5 mm. Two meshes sharing a place round the same
/// number and still meet to the bit.
const EDGE_GRID: f64 = 1.0 / 8192.0;
/// A step in height along an edge smaller than this is none [m] (rounding).
const EDGE_STEP: f64 = 1e-4;
/// A corner this near an edge's line is on it [m] (what an `f32` far out in a scene cannot
/// tell from it).
const ON_EDGE: f64 = 1e-3;

impl Edge {
    fn new(t: &SceneTerrain, key: (i32, i32), along_z: bool) -> Edge {
        let (x0, z0) = (key.0 as f64 * PIECE, key.1 as f64 * PIECE);
        // (along the line, across it)
        let (a, c) = if along_z { (2, 0) } else { (0, 2) };
        let (from, line) = if along_z { (z0, x0) } else { (x0, z0) };
        // (a cell more at each end: a corner's height is that of the four cells around it)
        let cells = if along_z {
            Cells {
                x0: x0 - CELL,
                z0: z0 - CELL,
                nx: 2,
                nz: N + 2,
            }
        } else {
            Cells {
                x0: x0 - CELL,
                z0: z0 - CELL,
                nx: N + 2,
                nz: 2,
            }
        };
        let src = ground(t, cells.bb());
        // The sides of the cut ground lying on the line: ((from, height), (to, height),
        // rank).
        let mut spans: Vec<([f64; 2], [f64; 2], u8)> = Vec::new();
        cut(cells, &src, |c_| {
            let Cut::Part { of, p, .. } = c_ else { return };
            for i in 0..p.len() {
                let (u, v) = (p[i], p[(i + 1) % p.len()]);
                if (u[c] - line).abs() < ON_EDGE && (v[c] - line).abs() < ON_EDGE {
                    let (u, v) = if u[a] <= v[a] { (u, v) } else { (v, u) };
                    let mid = 0.5 * (u[a] + v[a]) - from;
                    if (0.0..=PIECE).contains(&mid) {
                        spans.push(([u[a], u[1]], [v[a], v[1]], src[of].rank));
                    }
                }
            }
        });
        spans.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        // Its places: the cells' corners, and the spans' ends between them.
        let mut ends: Vec<f64> = spans
            .iter()
            .flat_map(|s| [s.0[0], s.1[0]])
            .map(|v| (v / EDGE_GRID).round() * EDGE_GRID)
            .collect();
        ends.sort_by(f64::total_cmp);
        let mut at: Vec<f64> = Vec::with_capacity(ends.len());
        let mut ends = ends.into_iter().peekable();
        for i in 0..=N {
            let corner = from + i as f64 * CELL;
            while let Some(e) = ends.next_if(|&e| e < corner - EDGE_MERGE) {
                if at.last().is_none_or(|&l| e > l + EDGE_MERGE) {
                    at.push(e);
                }
            }
            while ends.next_if(|&e| e <= corner + EDGE_MERGE).is_some() {}
            at.push(corner);
        }
        // Between two places the line is the higher rank's (the higher one's of a rank):
        // the same choice as inside a cell, made over both sides.
        let height = |s: &([f64; 2], [f64; 2], u8), v: f64| {
            let u = ((v - s.0[0]) / (s.1[0] - s.0[0]).max(1e-12)).clamp(0.0, 1.0);
            s.0[1] + u * (s.1[1] - s.0[1])
        };
        let over: Vec<Option<usize>> = at
            .windows(2)
            .map(|w| {
                let m = 0.5 * (w[0] + w[1]);
                // (a span is no longer than its cell)
                let first = spans.partition_point(|s| s.0[0] < m - CELL - ON_EDGE);
                (first..spans.len())
                    .take_while(|&j| spans[j].0[0] <= m)
                    .filter(|&j| spans[j].1[0] >= m)
                    .max_by(|&i, &j| {
                        let (p, q) = (&spans[i], &spans[j]);
                        p.2.cmp(&q.2).then(height(p, m).total_cmp(&height(q, m)))
                    })
            })
            .collect();
        let mut points: Vec<[f64; 2]> = Vec::with_capacity(at.len() + 8);
        for (i, &s) in at.iter().enumerate() {
            let y = |o: Option<usize>| o.map(|j| height(&spans[j], s) as f32 as f64);
            let before = i.checked_sub(1).and_then(|i| y(over[i]));
            let after = over.get(i).and_then(|&o| y(o));
            // (no ground on either side of the place: only slivers were cut there)
            let Some(first) = before.or(after) else {
                continue;
            };
            points.push([s, first]);
            if let Some(b) = after.filter(|b| (b - first).abs() > EDGE_STEP) {
                points.push([s, b]);
            }
        }
        Edge { points }
    }

    /// The point nearest `s` along the line: its place.
    fn place(&self, s: f64) -> f64 {
        let j = self.points.partition_point(|p| p[0] < s);
        let near = [j.wrapping_sub(1), j]
            .into_iter()
            .filter_map(|j| self.points.get(j));
        near.min_by(|a, b| (a[0] - s).abs().total_cmp(&(b[0] - s).abs()))
            .map_or(s, |p| p[0])
    }

    /// The line's points from the place nearest `a` to the one nearest `b`, in that order
    /// (`b` may lie before `a`): at the two ends the heights the ground between them has.
    pub fn between(&self, a: f64, b: f64) -> Vec<[f64; 2]> {
        let (pa, pb) = (self.place(a), self.place(b));
        let (lo, hi) = (pa.min(pb), pa.max(pb));
        let i0 = self
            .points
            .partition_point(|p| p[0] <= lo)
            .saturating_sub(1);
        let i1 = self.points.partition_point(|p| p[0] < hi).max(i0);
        let mut out = self.points[i0..=i1].to_vec();
        if a > b {
            out.reverse();
        }
        out
    }

    /// The line's point at the place nearest `s`, the one of a step's two nearest `y`.
    fn nearest(&self, s: f64, y: f64) -> [f64; 2] {
        let s = self.place(s);
        let j = self.points.partition_point(|p| p[0] < s);
        let here = self.points[j..].iter().take_while(|p| p[0] == s);
        here.min_by(|a, b| (a[1] - y).abs().total_cmp(&(b[1] - y).abs()))
            .copied()
            .unwrap_or([s, y])
    }
}

/// The part `p` of a piece's ground with its corners on the piece's borders at the edges'
/// points, and every edge point along its sides there; `None` where it has no side on one.
/// `edges`: the lines z = z0, z = z0 + PIECE, x = x0, x = x0 + PIECE.
fn fit(p: &mut [[f64; 3]], o: [f64; 2], edges: &[Option<&Edge>; 4]) -> Option<Vec<[f64; 3]>> {
    let line = |e: usize| {
        if e < 2 {
            o[1] + e as f64 * PIECE
        } else {
            o[0] + (e - 2) as f64 * PIECE
        }
    };
    // (across and along the line, in a corner's coordinates)
    let axes = |e: usize| if e < 2 { (2, 0) } else { (0, 2) };
    let on =
        |v: &[f64; 3], e: usize| edges[e].is_some() && (v[axes(e).0] - line(e)).abs() < ON_EDGE;
    let put = |e: usize, q: [f64; 2]| {
        if e < 2 {
            [q[0], q[1], line(e)]
        } else {
            [line(e), q[1], q[0]]
        }
    };
    let n = p.len();
    // (a side between two corners at one place of the line is none: each takes the point there
    // at its own height)
    let along = |e: usize, i: usize| edges[e].unwrap().place(p[i % n][axes(e).1]);
    let side: Vec<Option<usize>> = (0..n)
        .map(|i| {
            (0..4)
                .find(|&e| on(&p[i], e) && on(&p[(i + 1) % n], e) && along(e, i) != along(e, i + 1))
        })
        .collect();
    if side.iter().all(Option::is_none) {
        for v in p.iter_mut() {
            if let Some(e) = (0..4).find(|&e| on(v, e)) {
                *v = put(e, edges[e].unwrap().nearest(v[axes(e).1], v[1]));
            }
        }
        return None;
    }
    let mut ring: Vec<[f64; 3]> = Vec::with_capacity(n + 4);
    for i in 0..n {
        if let Some(e) = side[i] {
            let a = axes(e).1;
            ring.extend(
                edges[e]
                    .unwrap()
                    .between(p[i][a], p[(i + 1) % n][a])
                    .into_iter()
                    .map(|q| put(e, q)),
            );
        } else if side[(i + n - 1) % n].is_none() {
            ring.push(match (0..4).find(|&e| on(&p[i], e)) {
                Some(e) => put(e, edges[e].unwrap().nearest(p[i][axes(e).1], p[i][1])),
                None => p[i],
            });
        }
    }
    ring.dedup();
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    Some(ring)
}

fn add(src: &mut Vec<Src>, p: [[f64; 3]; 3], surface: Surface, solid: bool, rank: u8) {
    src.push(Src {
        p,
        surface,
        solid,
        rank,
        give: None,
        down: false,
        bend: None,
        body: 0,
    });
}

/// The upward part of a face's normal under which it is a wall to a body, over which it is
/// ground: 0.5, faces steeper than 60 degrees (a chosen split: a bank at the old
/// embankment's 0.65 rise per metre, 33 degrees, stays ground).
pub const FACE_STEEP: f64 = 0.5;

/// The triangles of one closed convex solid (a prism over a convex ring): its id, a
/// hash of its first corner (the same in every piece that builds it).
fn one_body(src: &mut [Src]) {
    let Some(f) = src.first() else { return };
    let h = f.p[0]
        .iter()
        .fold(0x811c_9dc5u32, |h, v| {
            v.to_bits()
                .to_le_bytes()
                .iter()
                .fold(h, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
        })
        .max(1);
    for t in src {
        t.body = h;
    }
}

/// Two triangles of the quad a b c d (in order round it).
fn quad(src: &mut Vec<Src>, q: [[f64; 3]; 4], surface: Surface, solid: bool, rank: u8) {
    add(src, [q[0], q[1], q[2]], surface, solid, rank);
    add(src, [q[0], q[2], q[3]], surface, solid, rank);
}

fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[1] && a[1] >= b[0] && a[2] <= b[3] && a[3] >= b[2]
}

/// The 2 m grid over `bb`, and the sea over its cells under it.
fn add_grid(t: &SceneTerrain, bb: [f64; 4], src: &mut Vec<Src>) {
    let g = t.grid();
    let sea = t.sea_level();
    let (nx, nz) = (
        ((bb[1] - bb[0]) / CELL) as usize,
        ((bb[3] - bb[2]) / CELL) as usize,
    );
    let h: Vec<f64> = (0..=nz)
        .flat_map(|k| (0..=nx).map(move |i| (i, k)))
        .map(|(i, k)| g.sample(bb[0] + i as f64 * CELL, bb[2] + k as f64 * CELL))
        .collect();
    for k in 0..nz {
        for i in 0..nx {
            let v = |a: usize, b: usize| {
                [
                    bb[0] + (i + a) as f64 * CELL,
                    h[(k + b) * (nx + 1) + i + a],
                    bb[2] + (k + b) as f64 * CELL,
                ]
            };
            let cover = t.cover_at(
                bb[0] + (i as f64 + 0.5) * CELL,
                bb[2] + (k as f64 + 0.5) * CELL,
            );
            let s = Surface::Ground(cover);
            let q = [v(0, 0), v(1, 0), v(1, 1), v(0, 1)];
            add(src, [q[0], q[2], q[1]], s, true, 0);
            add(src, [q[0], q[3], q[2]], s, true, 0);
            if t.has_sea() && q.iter().all(|p| p[1] < sea) {
                quad(
                    src,
                    q.map(|p| [p[0], sea, p[2]]),
                    Surface::Ground(Cover::Sea),
                    false,
                    STANDS,
                );
            }
        }
    }
}

/// Every road's strips and banks between its sections near the piece.
fn add_roads(t: &SceneTerrain, bb: [f64; 4], src: &mut Vec<Src>) {
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        let reach = t.road_reach(ri);
        // (the section segment i starts from, where the one before it was made)
        let mut from = None;
        for i in 0..ss.len().saturating_sub(1) {
            let (a, b) = (&ss[i], &ss[i + 1]);
            let sb = [
                a.p[0].min(b.p[0]) - reach,
                a.p[0].max(b.p[0]) + reach,
                a.p[1].min(b.p[1]) - reach,
                a.p[1].max(b.p[1]) + reach,
            ];
            let before = from.take();
            if !overlaps(sb, bb) {
                continue;
            }
            let pa = before.unwrap_or_else(|| section(t, ri, i, 0.0));
            let mut pb = section(t, ri, i, 1.0);
            // (between the toes, two segments have their line in common to the bit)
            if i + 2 < ss.len() {
                let next = section(t, ri, i + 1, 0.0);
                let k = 1..pb.0.len() - 1;
                pb.0[k.clone()].copy_from_slice(&next.0[k]);
                from = Some(next);
            }
            let gap = t.structure_at(ri, 0.5 * (a.s + b.s));
            let open = gap.is_none();
            for j in 0..pa.0.len() - 1 {
                let (s, rank) = pa.1[j];
                if !open && rank < 2 {
                    continue;
                }
                let q = [pa.0[j], pa.0[j + 1], pb.0[j + 1], pb.0[j]];
                quad(src, q, s, true, if open { rank } else { STANDS });
                if let Some(g) = gap {
                    // (on a bridge, the deck's underside; in a tunnel, the bore's ceiling:
                    // faces looking down, drawn by the structures, not here)
                    let dy = if g.kind == StructKind::Tunnel {
                        g.height
                    } else {
                        -DECK
                    };
                    {
                        let n0 = src.len();
                        quad(src, q.map(|p| [p[0], p[1] + dy, p[2]]), s, true, STANDS);
                        for t in &mut src[n0..] {
                            t.down = true;
                        }
                    }
                }
            }
        }
    }
}

/// The cross-section of road `ri` at (segment `seg`, t): its knots left to right (world
/// points) and the strip after each knot (surface, rank).
fn section(
    t: &SceneTerrain,
    ri: usize,
    seg: usize,
    tt: f64,
) -> (Vec<[f64; 3]>, Vec<(Surface, u8)>) {
    let lat = t.lateral(ri, seg, tt);
    let cy = t.centre_y(ri, seg, tt);
    let carriage = match lat.surf {
        crate::format::surf::STONE => Surface::Stone,
        crate::format::surf::GRAVEL => Surface::Ground(Cover::Gravel),
        _ => Surface::Asphalt,
    };
    let at = |d: f64| {
        let p = t.point(ri, seg, tt, d);
        [p[0], cy + lat.offset(d), p[1]]
    };
    let mut pts = Vec::with_capacity(9);
    let mut strips = Vec::with_capacity(8);
    for side in [-1.0f64, 1.0] {
        let k = (side > 0.0) as usize;
        let f = lat.formation(side);
        let hw = lat.hw[k];
        let kerb = (hw + crate::terrain::KERB_CHAMFER).min(f);
        let edge = at(side * f);
        // (the bank: from the formation's edge at its slope to where it meets the grid)
        let slope = if lat.wall(side) {
            WALL_SLOPE
        } else {
            BANK_SLOPE
        };
        let room = (lat.lim[k] - f).clamp(0.5, BANK_MAX);
        let ground = |u: f64| {
            let p = t.point(ri, seg, tt, side * (f + u));
            [p[0], t.grid().sample(p[0], p[1]), p[1]]
        };
        let meets = |u: f64| (ground(u)[1] - edge[1]).abs() <= slope * u;
        let mut u = 0.5f64.min(room);
        while u < room && !meets(u) {
            u = (u + 0.5).min(room);
        }
        if meets(u) {
            let (mut lo, mut hi) = ((u - 0.5).max(0.0), u);
            for _ in 0..6 {
                let m = 0.5 * (lo + hi);
                if meets(m) {
                    hi = m
                } else {
                    lo = m
                }
            }
            u = hi;
        }
        let toe = ground(u);
        let toe_cover = Surface::Ground(t.cover_at(toe[0], toe[2]));
        let edge_surface = if lat.pave[k] > 0.0 {
            Surface::Pavement
        } else {
            Surface::Verge
        };
        let half = [toe, edge, at(side * kerb), at(side * hw)];
        let surf = [
            (toe_cover, 1u8),
            (edge_surface, 2),
            (edge_surface, 2),
            (carriage, 2),
        ];
        if side < 0.0 {
            pts.extend_from_slice(&half);
            strips.extend_from_slice(&surf);
            pts.push(at(0.0));
            strips.push((carriage, 2));
        } else {
            for j in (0..4).rev() {
                pts.push(half[j]);
                if j > 0 {
                    strips.push(surf[j - 1]);
                }
            }
        }
    }
    (pts, strips)
}

/// The junction patches' paved surface and verge near the piece.
fn add_patches(t: &SceneTerrain, bb: [f64; 4], src: &mut Vec<Src>) {
    for p in t.patches() {
        let (x1, z1) = (
            p.x0 + p.cell * (p.nx - 1) as f64,
            p.z0 + p.cell * (p.nz - 1) as f64,
        );
        if !overlaps([p.x0, x1, p.z0, z1], bb) {
            continue;
        }
        let c =
            |v: f64, o: f64, n: usize| (((v - o) / p.cell).floor().max(0.0) as usize).min(n - 1);
        let (i0, i1) = (c(bb[0], p.x0, p.nx), c(bb[1], p.x0, p.nx));
        let (k0, k1) = (c(bb[2], p.z0, p.nz), c(bb[3], p.z0, p.nz));
        let node = |i: usize, k: usize| {
            let j = k * p.nx + i;
            let sdf = p.sdf[j] as f64;
            let kerb = if sdf > 0.0 && !p.kerb.is_empty() {
                p.kerb[j] as f64
            } else {
                0.0
            };
            (
                [
                    p.x0 + i as f64 * p.cell,
                    p.h[j] as f64 + kerb,
                    p.z0 + k as f64 * p.cell,
                ],
                sdf,
                kerb,
            )
        };
        for k in k0..k1.min(p.nz - 1) {
            for i in i0..i1.min(p.nx - 1) {
                let q = [
                    node(i, k),
                    node(i + 1, k),
                    node(i + 1, k + 1),
                    node(i, k + 1),
                ];
                if q.iter().all(|n| n.1 > 1.0) {
                    continue;
                }
                let sdf = q.iter().map(|n| n.1).sum::<f64>() / 4.0;
                let s = if sdf <= 0.0 {
                    Surface::Asphalt
                } else if q.iter().any(|n| n.2 > 0.0) {
                    Surface::Pavement
                } else {
                    Surface::Verge
                };
                add(src, [q[0].0, q[2].0, q[1].0], s, true, 3);
                add(src, [q[0].0, q[3].0, q[2].0], s, true, 3);
            }
        }
    }
}

/// The railway's bed, a strip `BED_HALF` either side of its line, and the minor roads,
/// `MINOR_HALF`, at the line's height.
fn add_railway(t: &SceneTerrain, bb: [f64; 4], src: &mut Vec<Src>) {
    for (lines, half, surface) in [
        (
            &t.things().railway,
            BED_HALF,
            Surface::Ground(Cover::Ballast),
        ),
        (&t.things().minor, MINOR_HALF, Surface::Verge),
    ] {
        for l in lines.iter() {
            for w in l.pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let sb = [
                    a[0].min(b[0]) - half,
                    a[0].max(b[0]) + half,
                    a[2].min(b[2]) - half,
                    a[2].max(b[2]) + half,
                ];
                if !overlaps(sb, bb) {
                    continue;
                }
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let l = dx.hypot(dz).max(1e-9);
                let n = [-dz / l * half, dx / l * half];
                let q = [
                    [a[0] - n[0], a[1], a[2] - n[1]],
                    [b[0] - n[0], b[1], b[2] - n[1]],
                    [b[0] + n[0], b[1], b[2] + n[1]],
                    [a[0] + n[0], a[1], a[2] + n[1]],
                ];
                quad(src, q, surface, true, 2);
            }
        }
    }
}

/// A prism over the plan polygon `ring` (closed implicitly) from `lo` to `hi` at each
/// corner: its sides and its top.
fn prism(
    src: &mut Vec<Src>,
    ring: &[[f64; 2]],
    lo: &[f64],
    hi: &[f64],
    surface: Surface,
    solid: bool,
) {
    let n0 = src.len();
    let n = ring.len();
    // (sides looking out: the ring taken clockwise in (x, z), its left side outside)
    let area: f64 = (0..n)
        .map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1])
        .sum();
    let ord: Vec<usize> = if area > 0.0 {
        (0..n).rev().collect()
    } else {
        (0..n).collect()
    };
    for w in 0..n {
        let (i, j) = (ord[w], ord[(w + 1) % n]);
        let (a, b) = (ring[i], ring[j]);
        quad(
            src,
            [
                [a[0], lo[i], a[1]],
                [b[0], lo[j], b[1]],
                [b[0], hi[j], b[1]],
                [a[0], hi[i], a[1]],
            ],
            surface,
            solid,
            STANDS,
        );
    }
    for w in 1..n.saturating_sub(1) {
        let (i, j) = (ord[w], ord[w + 1]);
        add(
            src,
            [
                [ring[ord[0]][0], hi[ord[0]], ring[ord[0]][1]],
                [ring[i][0], hi[i], ring[i][1]],
                [ring[j][0], hi[j], ring[j][1]],
            ],
            surface,
            solid,
            STANDS,
        );
        add(
            src,
            [
                [ring[ord[0]][0], lo[ord[0]], ring[ord[0]][1]],
                [ring[j][0], lo[j], ring[j][1]],
                [ring[i][0], lo[i], ring[i][1]],
            ],
            surface,
            solid,
            STANDS,
        );
        src.last_mut().unwrap().down = true;
    }
    // (a convex prism's way out is its least face; any other's faces are met one by one)
    let turn = |i: usize| {
        let (a, b, c) = (ring[i], ring[(i + 1) % n], ring[(i + 2) % n]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    };
    if (0..n).all(|i| turn(i) >= 0.0) || (0..n).all(|i| turn(i) <= 0.0) {
        one_body(&mut src[n0..]);
    }
}

/// A thick line `pts` (plan) of width `w` from `lo` to `hi` per point, as one closed
/// solid along it: its two sides (mitred at the points), its top and underside, and a
/// cap at each end; every face looks out.
fn thick_line(
    src: &mut Vec<Src>,
    pts: &[[f64; 2]],
    w: f64,
    lo: &[f64],
    hi: &[f64],
    surface: Surface,
    solid: bool,
) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let left = |a: [f64; 2], b: [f64; 2]| {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
    };
    // (each point's offset to the left side: the mitre of its two segments' normals)
    let off: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let n0 = left(
                pts[i.saturating_sub(1).min(n - 2)],
                pts[i.saturating_sub(1).min(n - 2) + 1],
            );
            let n1 = left(pts[i.min(n - 2)], pts[i.min(n - 2) + 1]);
            let m = [n0[0] + n1[0], n0[1] + n1[1]];
            let ml = m[0].hypot(m[1]).max(1e-9);
            let m = [m[0] / ml, m[1] / ml];
            let k = 0.5 * w / (m[0] * n1[0] + m[1] * n1[1]).max(0.3);
            [m[0] * k, m[1] * k]
        })
        .collect();
    let at =
        |i: usize, sd: f64, y: f64| [pts[i][0] + sd * off[i][0], y, pts[i][1] + sd * off[i][1]];
    // (each stretch from point to point is a convex solid of its own, the caps with the
    // stretches they close: a piece inside it is pushed out by its least face)
    let mut bodies = Vec::with_capacity(n);
    for i in 0..n - 1 {
        let j = i + 1;
        let s0 = src.len();
        // (sides: [a lo, b lo, b hi, a hi] looks to the left of a to b)
        quad(
            src,
            [
                at(i, 1.0, lo[i]),
                at(j, 1.0, lo[j]),
                at(j, 1.0, hi[j]),
                at(i, 1.0, hi[i]),
            ],
            surface,
            solid,
            STANDS,
        );
        quad(
            src,
            [
                at(j, -1.0, lo[j]),
                at(i, -1.0, lo[i]),
                at(i, -1.0, hi[i]),
                at(j, -1.0, hi[j]),
            ],
            surface,
            solid,
            STANDS,
        );
        quad(
            src,
            [
                at(i, -1.0, hi[i]),
                at(i, 1.0, hi[i]),
                at(j, 1.0, hi[j]),
                at(j, -1.0, hi[j]),
            ],
            surface,
            solid,
            STANDS,
        );
        let n0 = src.len();
        quad(
            src,
            [
                at(i, -1.0, lo[i]),
                at(j, -1.0, lo[j]),
                at(j, 1.0, lo[j]),
                at(i, 1.0, lo[i]),
            ],
            surface,
            solid,
            STANDS,
        );
        for t in &mut src[n0..] {
            t.down = true;
        }
        one_body(&mut src[s0..]);
        bodies.push(src[s0].body);
    }
    let e = n - 1;
    let c0 = src.len();
    quad(
        src,
        [
            at(0, -1.0, lo[0]),
            at(0, 1.0, lo[0]),
            at(0, 1.0, hi[0]),
            at(0, -1.0, hi[0]),
        ],
        surface,
        solid,
        STANDS,
    );
    quad(
        src,
        [
            at(e, 1.0, lo[e]),
            at(e, -1.0, lo[e]),
            at(e, -1.0, hi[e]),
            at(e, 1.0, hi[e]),
        ],
        surface,
        solid,
        STANDS,
    );
    let (b0, b1) = (bodies[0], bodies[n - 2]);
    for (k, t) in src[c0..].iter_mut().enumerate() {
        t.body = if k < 2 { b0 } else { b1 };
    }
}

/// The faces of line `line` (`l`) that move with its `nodes`, each with the lowest of the nodes
/// it moves with: the beam from node to node, the caps at the line's own ends, and the
/// posts. Made from the line alone, the same for one node as for a stretch of them: a piece
/// asks for the nodes near it, a push (`moved`) for the ones it moves.
fn faces_of(line: u32, l: &RailLine, nodes: RangeInclusive<usize>) -> Vec<Src> {
    let mut src = Vec::new();
    let end = l.len().saturating_sub(1);
    let (a, b) = (*nodes.start(), (*nodes.end()).min(end));
    if end == 0 || a > b {
        return src;
    }
    // (two points more each way: a face between two nodes takes its mitres from the points
    // beyond both, and in a sharp bend all its corners can be nearest the later node)
    let (k0, k1) = (a.saturating_sub(2), (b + 2).min(end));
    let pts: Vec<[f64; 2]> = l.pts[k0..=k1].iter().map(|p| [p[0], p[2]]).collect();
    let [lo, hi] =
        RAIL_BEAM.map(|h| -> Vec<f64> { l.pts[k0..=k1].iter().map(|p| p[1] + h).collect() });
    thick_line(&mut src, &pts, RAIL_DEPTH, &lo, &hi, Surface::Stone, true);
    // (each corner's node: of a segment's faces, the nearer of its two ends; a cap's its own)
    let segs = k1 - k0;
    for (j, t) in src.iter_mut().enumerate() {
        let (a, b) = if j < 8 * segs {
            (j / 8, j / 8 + 1)
        } else if j < 8 * segs + 2 {
            (0, 0)
        } else {
            (segs, segs)
        };
        let node = t.p.map(|v| {
            let d = |k: usize| (pts[k][0] - v[0]).hypot(pts[k][1] - v[2]);
            (k0 + if d(a) <= d(b) { a } else { b }) as u32
        });
        t.bend = Some(Bend { line, node });
    }
    // (the caps of points `k0` and `k1` go with those nodes: asked for only at the line's ends)
    for k in (a..=b).filter(|k| k % POST_EVERY == 0) {
        // (within the beam's depth, from under the ground to under its top: a post
        // stands behind the beam on its blockout, away from the road, but a rail line
        // does not carry which side its road is on: simplified, flagged)
        let q = l.pts[k];
        let c = [q[0], q[2]];
        let h = 0.5 * POST;
        let ring = [
            [c[0] - h, c[1] - h],
            [c[0] + h, c[1] - h],
            [c[0] + h, c[1] + h],
            [c[0] - h, c[1] + h],
        ];
        let n1 = src.len();
        prism(
            &mut src,
            &ring,
            &[q[1] - FOOT; 4],
            &[q[1] + RAIL_BEAM[1] - 0.05; 4],
            Surface::Stone,
            true,
        );
        for t in &mut src[n1..] {
            t.bend = Some(Bend {
                line,
                node: [k as u32; 3],
            });
        }
    }
    src.retain(|t| {
        t.bend
            .is_some_and(|n| (a..=b).contains(&(n.first().1 as usize)))
    });
    for t in &mut src {
        t.give = Some(&W_BEAM);
    }
    src
}

/// Guard rails and barriers near the piece.
fn add_standing(t: &SceneTerrain, bb: [f64; 4], src: &mut Vec<Src>) {
    let th = t.things();
    let near = |pts: &mut dyn Iterator<Item = [f64; 2]>, m: f64| {
        let b = pts.fold(
            [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ],
            |b, q| {
                [
                    b[0].min(q[0]),
                    b[1].max(q[0]),
                    b[2].min(q[1]),
                    b[3].max(q[1]),
                ]
            },
        );
        overlaps([b[0] - m, b[1] + m, b[2] - m, b[3] + m], bb)
    };
    // (a rail: the faces of its nodes within 4 m of the piece, `faces_of`; a barrier: its
    // block, rigid)
    for (li, l) in t.world().rails.iter().enumerate() {
        let g = 4.0;
        let inb = |q: &[f64; 3]| {
            q[0] >= bb[0] - g && q[0] <= bb[1] + g && q[2] >= bb[2] - g && q[2] <= bb[3] + g
        };
        let Some(first) = l.pts.iter().position(inb) else {
            continue;
        };
        let last = l.pts.iter().rposition(inb).unwrap_or(first);
        src.extend(faces_of(li as u32, l, first..=last));
    }
    for l in th.barriers.iter() {
        let pts: Vec<[f64; 2]> = l.pts.iter().map(|p| [p[0], p[2]]).collect();
        if pts.len() < 2 || !near(&mut pts.iter().copied(), 1.0) {
            continue;
        }
        let lo: Vec<f64> = l.pts.iter().map(|p| p[1] - FOOT).collect();
        let hi: Vec<f64> = l.pts.iter().map(|p| p[1] + BARRIER.1).collect();
        thick_line(src, &pts, BARRIER.0, &lo, &hi, Surface::Stone, true);
    }
}

fn bbox(p: &[[f64; 2]]) -> [f64; 4] {
    p.iter().fold(
        [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, q| {
            [
                b[0].min(q[0]),
                b[1].max(q[0]),
                b[2].min(q[1]),
                b[3].max(q[1]),
            ]
        },
    )
}

/// The cells a cut works over: `nx` by `nz` of them from (x0, z0).
#[derive(Clone, Copy)]
struct Cells {
    x0: f64,
    z0: f64,
    nx: usize,
    nz: usize,
}

impl Cells {
    fn bb(self) -> [f64; 4] {
        [
            self.x0,
            self.x0 + self.nx as f64 * CELL,
            self.z0,
            self.z0 + self.nz as f64 * CELL,
        ]
    }
}

/// What a cut gives, in order.
enum Cut {
    /// The next cell begins (row by row along x).
    Cell,
    /// The made triangle meets the cell and stays whole: a thing standing, a vertical face.
    Whole { of: usize, plane: [f64; 3] },
    /// A convex part of the ground in the cell, of the made triangle `of`, made on `plane`:
    /// its corners along a cut are at the height of what cuts it.
    Part {
        of: usize,
        plane: [f64; 3],
        p: Vec<[f64; 3]>,
    },
}

/// Cut the made triangles cell by cell, a rank cut out of the lower ones' cells, and close
/// the ground along the cuts (`close`).
fn cut(cells: Cells, src: &[Src], mut out: impl FnMut(Cut)) {
    let Cells { x0, z0, nx, nz } = cells;
    let [_, x1, _, z1] = cells.bb();
    // (higher ranks first, the order made kept within a rank)
    let mut order: Vec<usize> = (0..src.len()).collect();
    order.sort_by_key(|&j| std::cmp::Reverse(src[j].rank));
    let planes: Vec<[f64; 3]> = src.iter().map(|s| plane_of(&s.p)).collect();
    let boxes: Vec<[f64; 4]> = src
        .iter()
        .map(|s| bbox(&s.p.map(|v| [v[0], v[2]])))
        .collect();
    // (the cells each triangle meets, as a counting sort: per cell, in rank order)
    let c = |v: f64, o: f64, n: usize| (((v - o) / CELL).floor().max(0.0) as usize).min(n - 1);
    let span = |b: &[f64; 4]| {
        (
            c(b[0], x0, nx),
            c(b[1], x0, nx),
            c(b[2], z0, nz),
            c(b[3], z0, nz),
        )
    };
    let inside = |b: &[f64; 4]| b[1] >= x0 && b[0] <= x1 && b[3] >= z0 && b[2] <= z1;
    let mut count = vec![0u32; nx * nz + 1];
    for &j in &order {
        if !inside(&boxes[j]) {
            continue;
        }
        let (i0, i1, k0, k1) = span(&boxes[j]);
        for k in k0..=k1 {
            for i in i0..=i1 {
                count[k * nx + i + 1] += 1;
            }
        }
    }
    for q in 1..count.len() {
        count[q] += count[q - 1];
    }
    let mut fill = count.clone();
    let mut per = vec![0u32; count[nx * nz] as usize];
    for &j in &order {
        if !inside(&boxes[j]) {
            continue;
        }
        let (i0, i1, k0, k1) = span(&boxes[j]);
        for k in k0..=k1 {
            for i in i0..=i1 {
                per[fill[k * nx + i] as usize] = j as u32;
                fill[k * nx + i] += 1;
            }
        }
    }
    let mut cover: Vec<(u8, [f64; 4], Poly)> = Vec::new();
    let mut made: Vec<Cut> = Vec::with_capacity(per.len());
    let mut start = Vec::with_capacity(nx * nz + 1);
    let mut busy = Vec::with_capacity(nx * nz);
    for k in 0..nz {
        for i in 0..nx {
            start.push(made.len());
            let cell = [
                x0 + i as f64 * CELL,
                x0 + (i + 1) as f64 * CELL,
                z0 + k as f64 * CELL,
                z0 + (k + 1) as f64 * CELL,
            ];
            let square: [[f64; 2]; 4] = [
                [cell[0], cell[2]],
                [cell[1], cell[2]],
                [cell[1], cell[3]],
                [cell[0], cell[3]],
            ];
            cover.clear();
            for &j in &per[count[k * nx + i] as usize..count[k * nx + i + 1] as usize] {
                let s = &src[j as usize];
                let pl = planes[j as usize];
                let b = boxes[j as usize];
                let in_cell =
                    b[0] >= cell[0] && b[1] <= cell[1] && b[2] >= cell[2] && b[3] <= cell[3];
                let cutters = cover
                    .iter()
                    .filter(|(r, cb, _)| *r > s.rank && overlaps(*cb, b))
                    .count();
                if s.rank == STANDS || pl[0].is_nan() {
                    made.push(Cut::Whole {
                        of: j as usize,
                        plane: pl,
                    });
                    continue;
                }
                // (inside the cell with nothing over it here: as it was made)
                if in_cell && cutters == 0 {
                    made.push(Cut::Part {
                        of: j as usize,
                        plane: pl,
                        p: s.p.to_vec(),
                    });
                    if s.rank > 0 {
                        cover.push((s.rank, b, ccw(s.p.iter().map(|v| [v[0], v[2]]).collect())));
                    }
                    continue;
                }
                let mut part = ccw(s.p.iter().map(|v| [v[0], v[2]]).collect());
                if !in_cell {
                    for e in 0..4 {
                        part = clip(&part, square[e], square[(e + 1) % 4], true);
                        if part.len() < 3 {
                            break;
                        }
                    }
                }
                if part.len() < 3 || area(&part) <= SPECK {
                    continue;
                }
                let mut parts = vec![part.clone()];
                for (r, cb, cp) in &cover {
                    if *r <= s.rank {
                        continue;
                    }
                    let mut next = Vec::new();
                    for q in parts {
                        if overlaps(bbox(&q), *cb) {
                            subtract(q, cp, &mut next);
                        } else {
                            next.push(q);
                        }
                    }
                    parts = next;
                    if parts.is_empty() {
                        break;
                    }
                }
                let y = |v: [f64; 2]| pl[0] * v[0] + pl[1] * v[1] + pl[2];
                for q in &parts {
                    let p = q.iter().map(|&v| [v[0], y(v), v[1]]).collect();
                    made.push(Cut::Part {
                        of: j as usize,
                        plane: pl,
                        p,
                    });
                }
                if s.rank > 0 {
                    let pb = bbox(&part);
                    cover.push((s.rank, pb, part));
                }
            }
            busy.push(!cover.is_empty());
        }
    }
    start.push(made.len());
    close::close(cells, src, &mut made, &start, &busy);
    let mut made = made.into_iter();
    for c in start.windows(2) {
        out(Cut::Cell);
        for m in made.by_ref().take(c[1] - c[0]) {
            if !matches!(&m, Cut::Part { p, .. } if p.len() < 3) {
                out(m);
            }
        }
    }
}

/// A face's corners from a piece's corner `o`, and its plane there.
fn from_corner(o: [f64; 2], q: &[[f64; 3]; 3]) -> ([[f32; 3]; 3], [f32; 3]) {
    let p = q.map(|v| [v[0] - o[0], v[1], v[2] - o[1]]);
    (
        p.map(|v| v.map(|c| c as f32)),
        plane_of(&p).map(|v| v as f32),
    )
}

/// The triangle with corners `p` and plane `pl` (world frame) of what `s` was made as, in the
/// frame of the piece with corner `o`.
fn make(o: [f64; 2], p: [[f64; 3]; 3], s: &Src, pl: [f64; 3], own: bool) -> Tri {
    let loc = p.map(|v| [(v[0] - o[0]) as f32, v[1] as f32, (v[2] - o[1]) as f32]);
    let plane = if s.bend.is_some() {
        // (as `moved` works it out: a push of nothing changes nothing)
        from_corner(
            o,
            &loc.map(|v| [v[0] as f64 + o[0], v[1] as f64, v[2] as f64 + o[1]]),
        )
        .1
    } else if pl[0].is_nan() {
        [f32::NAN; 3]
    } else {
        [
            pl[0] as f32,
            pl[1] as f32,
            (pl[2] + pl[0] * o[0] + pl[1] * o[1]) as f32,
        ]
    };
    Tri {
        p: loc,
        plane,
        surface: s.surface,
        solid: s.solid,
        own,
        stands: s.rank == STANDS,
        give: s.give,
        down: s.down,
        bend: s.bend,
        body: s.body,
    }
}

/// The piece of the made triangles: cut, on the edges `edges` (`fit`) at its borders, and
/// indexed.
fn index(x0: f64, z0: f64, src: &[Src], edges: [Option<&Edge>; 4]) -> Piece {
    let mut tris: Vec<Tri> = Vec::with_capacity(src.len());
    let mut whole: Vec<u32> = vec![u32::MAX; src.len()];
    let mut start = Vec::with_capacity(N * N + 1);
    let mut items: Vec<u32> = Vec::with_capacity(2 * src.len());
    let mk = |p: [[f64; 3]; 3], s: &Src, pl: [f64; 3], own: bool| make([x0, z0], p, s, pl, own);
    cut(
        Cells {
            x0,
            z0,
            nx: N,
            nz: N,
        },
        src,
        |c| match c {
            Cut::Cell => start.push(items.len() as u32),
            // (listed in every cell it meets, drawn by the piece holding its centroid)
            Cut::Whole { of, plane } => {
                let s = &src[of];
                if whole[of] == u32::MAX {
                    let cc = [
                        (s.p[0][0] + s.p[1][0] + s.p[2][0]) / 3.0,
                        (s.p[0][2] + s.p[1][2] + s.p[2][2]) / 3.0,
                    ];
                    let own =
                        cc[0] >= x0 && cc[0] < x0 + PIECE && cc[1] >= z0 && cc[1] < z0 + PIECE;
                    whole[of] = tris.len() as u32;
                    tris.push(mk(s.p, s, plane, own));
                }
                items.push(whole[of]);
            }
            Cut::Part { of, plane, mut p } => {
                let mut push = |q: [[f64; 3]; 3]| {
                    // (a corner a cut or an edge holds off the plane the part was made on: the
                    // plane of the corners)
                    let off = q.iter().any(|v| {
                        (plane[0] * v[0] + plane[1] * v[2] + plane[2] - v[1]).abs() > EDGE_MERGE
                    });
                    if q[0] == q[1] || q[1] == q[2] || q[2] == q[0] {
                        return;
                    }
                    let size = area(&q.map(|v| [v[0], v[2]])).abs();
                    items.push(tris.len() as u32);
                    let plane = if off { plane_of(&q) } else { plane };
                    let mut tri = mk(q, &src[of], plane, true);
                    // (a sliver off its part's plane, or the upright face of a step along the
                    // line, is there for the picture to close: a body would catch on it)
                    tri.solid &= size >= SLIVER || !off;
                    tris.push(tri);
                };
                match fit(&mut p, [x0, z0], &edges) {
                    None => faces(&p, push),
                    // (from the middle of its outline: the points along a border lie on one
                    // line, and the corners as cut may hold one of them twice)
                    Some(ring) => {
                        let [x, z] = middle(&ring);
                        let m = [x, plane[0] * x + plane[1] * z + plane[2], z];
                        for e in 0..ring.len() {
                            push([m, ring[e], ring[(e + 1) % ring.len()]]);
                        }
                    }
                }
            }
        },
    );
    start.push(items.len() as u32);
    let all = Listed { start, items };
    let per: Vec<(u32, u32)> = (0..N * N)
        .flat_map(|c| all.of(c).iter().map(move |&j| (c as u32, j)))
        .filter(|p| tris[p.1 as usize].readable())
        .collect();
    Piece {
        x0,
        z0,
        readable: Listed::new(N * N, &per),
        all,
        tris,
    }
}
