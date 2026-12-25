//! The world scene's felt tiles: a whole area baked in a world frame, cut into S2 cells
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 6), and the objects they are
//! stored in.
//!
//! A tile is a scene of the existing format holding what the physics needs inside its
//! cell, so that its own `SceneTerrain` answers every point of the cell exactly as the
//! whole area's does ([`compare`]):
//!
//! - **Roads** are cut into pieces: one per road and tile, from the first to the last of
//!   its samples within the cell grown by the margin, one sample more at each end, and
//!   grown to hold every structure it carries whole (and, through bridge groups, the
//!   other members' roads too). The whole road's figures go with it (`RoadPiece`).
//! - **Things with an extent** (rails, barriers, walls, islands, paint, scenery, junction
//!   surfaces, buildings, railway and minor lines) are whole in every tile whose grown
//!   cell they meet; **points** (trees, props) in every tile whose grown cell holds them.
//! - **The ground**: the 2 m lattice's blocks meeting the grown cell, in the whole area's
//!   geometry (node numbering, block size); the coarse grids (far ground, far cover, water)
//!   keep the whole area's geometry too, their values kept where they can matter and 0
//!   elsewhere (deflate makes the rest small). Their origin is not moved: a moved origin
//!   changes bilinear interpolation in the last bits.
//! - The list of waters is the whole area's (a few dozen names and levels).
//!
//! Places and the panorama are not in tiles (the far objects carry them, a later step).

use crate::format::{cut, FrameRec, Grid, RoadPiece, Scene, TileRec, WorldExt};
use crate::lattice::Dense;
use crate::lattice::Lattice;
use crate::s2cell::Cell;
use crate::s2frame::S2Frame;
use crate::terrain::SceneTerrain;

/// The tiles' S2 level (about 1 km).
pub const TILE_LEVEL: u8 = 13;
/// How far beyond its cell a tile's content reaches [m]. A starting figure: it covers the
/// reach of what the physics derives along a road (the embankment's cap beside the railway
/// eases out over about 80 m, the curvature window is 30 m, the wall weights 22 m), and
/// is checked by [`compare`].
pub const MARGIN: f64 = 128.0;
/// The ground's and the cover's nodes are kept this far beyond the cell [m]: the surface
/// at a point reads the nodes round it (the roads' own heights come from their samples,
/// the junction surfaces' from their rasters), so a few metres do (checked by
/// [`compare`]).
pub const GROUND_MARGIN: f64 = 8.0;
/// The water raster reaches further: the shore band is `terrain::WATER_SHORE` (240 m)
/// wide [m].
pub const WATER_MARGIN: f64 = 480.0;
/// A cut with a smaller margin (a scene brick's) keeps some things from further out [m]:
/// the roads' samples and the paved patches within 48 m, since the terrain looks for paving
/// 40 m round a point (`SceneTerrain::enclosed_by_paving`) and the ground is drawn 8 m beyond
/// the cell; the railway lines within 128 m, since the embankment's cap beside the railway
/// eases out over about 80 m from the roads' samples, which reach the margin.
pub const PAVING_MARGIN: f64 = 48.0;
pub const RAIL_MARGIN: f64 = 128.0;

/// The world frame of a scene that has one.
pub fn s2frame(s: &Scene) -> Option<S2Frame> {
    s.world.frame.map(|f: FrameRec| S2Frame { p0: f.p0, ex: f.ex, ez: f.ez })
}

/// Where the scene's metres lie on the earth: its world frame if it has one, else UTM grid
/// metres about its origin in its zone.
pub fn georef(s: &Scene) -> crate::geo::Georef {
    match s2frame(s) {
        Some(f) => crate::geo::Georef::World(f),
        None => crate::geo::Georef::Utm(crate::geo::LocalFrame::utm(s.origin_utm, s.zone)),
    }
}

/// The tile cells of a whole area: every cell of `TILE_LEVEL` meeting a block of its fine
/// ground, sorted.
pub fn tile_cells(whole: &Scene) -> Vec<Cell> {
    let f = s2frame(whole).expect("a world area");
    let g = &whole.grid.fine;
    let mut out = std::collections::BTreeSet::new();
    for (ti, tk) in g.tiles() {
        let (is, ks) = g.tile_nodes(ti, tk);
        let a = g.pos(is.start, ks.start);
        let b = g.pos(is.end - 1, ks.end - 1);
        // (sampled every 100 m: a tile's sides are 900 m or more)
        out.extend(f.cells_in([a[0], b[0], a[1], b[1]], TILE_LEVEL, 100.0));
    }
    out.into_iter().collect()
}

/// A cell's outline in the frame (a convex quadrilateral: its edges are great circles,
/// straight in the frame) and the distance of things from it.
struct Outline {
    k: [[f64; 2]; 4],
}

impl Outline {
    /// Distance of a point from the outline's inside (0 inside).
    fn dist(&self, x: f64, z: f64) -> f64 {
        let k = &self.k;
        let side = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (z - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let s: Vec<f64> = (0..4).map(|e| side(k[e], k[(e + 1) % 4])).collect();
        if s.iter().all(|&v| v >= 0.0) || s.iter().all(|&v| v <= 0.0) {
            return 0.0;
        }
        (0..4)
            .map(|e| {
                let (a, b) = (k[e], k[(e + 1) % 4]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let t = (((x - a[0]) * d[0] + (z - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
                (x - a[0] - t * d[0]).hypot(z - a[1] - t * d[1])
            })
            .fold(f64::INFINITY, f64::min)
    }
    /// Whether a point is within `m` of the cell.
    fn near(&self, x: f64, z: f64, m: f64) -> bool {
        self.dist(x, z) <= m
    }
    /// Whether a box [x0, x1, z0, z1] may come within `m` of the cell (its centre within
    /// `m` plus its half diagonal: never false where it does).
    fn meets_box(&self, b: [f64; 4], m: f64) -> bool {
        let half = 0.5 * (b[1] - b[0]).hypot(b[3] - b[2]);
        self.near(0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3]), m + half)
    }
    /// Whether a set of points' bounding box may come within `m` of the cell.
    fn meets(&self, pts: impl Iterator<Item = [f64; 2]>, m: f64) -> bool {
        let mut bb = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
        let mut any = false;
        for p in pts {
            any = true;
            bb = [bb[0].min(p[0]), bb[1].max(p[0]), bb[2].min(p[1]), bb[3].max(p[1])];
        }
        any && self.meets_box(bb, m)
    }
}

/// Nodes per block of a tile's ground (32 m at 2 m) and cover (32 m at 4 m): finer than the
/// whole area's 256 m blocks, so a tile carries less beyond its margin. A node's value and
/// the lattice's geometry are the whole area's: only the blocks are cut finer.
const GROUND_BLOCK: usize = 16;
const COVER_BLOCK: usize = 8;

/// Where a world area's grids start [m]: at whole multiples of this in the level-5 cell's
/// frame (`m7-bake --world`, `bake::input::anchored`). It is the 2 m ground's and the 4 m
/// cover's tile (128 and 64 nodes) and a whole number of the 16 m far field's and the
/// 32 m far cover's nodes, so any two areas under one level-5 cell put their nodes, tiles
/// and blocks on the same places, and their bricks meet node for node. (The panorama's
/// 60 m nodes lie at whole multiples of 60 m in every area already.)
pub const GRID_ANCHOR: f64 = 256.0;

/// Whether (x, z) is within `m` of cell `c` (inside it, or nearer its outline than `m`),
/// as a tile's cut takes what lies round its cell.
pub fn near_cell(f: &S2Frame, c: Cell, x: f64, z: f64, m: f64) -> bool {
    Outline { k: f.corners(c) }.near(x, z, m)
}

/// Whether the points `pts` come within `m` of cell `c` as a cut takes them (`cut_in`: by
/// their bounding box).
pub fn meets_cell(f: &S2Frame, c: Cell, pts: impl Iterator<Item = [f64; 2]>, m: f64) -> bool {
    Outline { k: f.corners(c) }.meets(pts, m)
}

/// How far inside cell `c` the point (x, z) lies: its distance from the nearest edge of
/// the cell's outline, 0 outside.
pub fn depth_in(f: &S2Frame, c: Cell, x: f64, z: f64) -> f64 {
    let o = Outline { k: f.corners(c) };
    if o.dist(x, z) > 0.0 {
        return 0.0;
    }
    (0..4)
        .map(|e| {
            let (a, b) = (o.k[e], o.k[(e + 1) % 4]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = (((x - a[0]) * d[0] + (z - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
            (x - a[0] - t * d[0]).hypot(z - a[1] - t * d[1])
        })
        .fold(f64::INFINITY, f64::min)
}

pub fn grow(b: [f64; 4], m: f64) -> [f64; 4] {
    [b[0] - m, b[1] + m, b[2] - m, b[3] + m]
}

pub fn inside(b: &[f64; 4], x: f64, z: f64) -> bool {
    x >= b[0] && x <= b[1] && z >= b[2] && z <= b[3]
}

/// The boxes a tile's coarse grids are kept in ([`mask_dense`]): its cell's bounding box
/// grown by `MARGIN` (the far field and its cover) and by `WATER_MARGIN` (the water).
pub fn tile_boxes(f: &S2Frame, cell: Cell) -> ([f64; 4], [f64; 4]) {
    let cb = f.bbox(cell);
    (grow(cb, MARGIN), grow(cb, WATER_MARGIN))
}

/// A coarse grid in its own geometry, its values kept at the nodes within `b` (grown by a
/// cell and a half, the bilinear neighbourhood) and 0 elsewhere.
pub fn mask_dense(d: &Dense, b: [f64; 4]) -> Dense {
    if d.is_empty() {
        return d.clone();
    }
    let b = grow(b, 1.5 * d.cell);
    let mut h = vec![0.0f32; d.h.len()];
    for k in 0..d.nz {
        for i in 0..d.nx {
            if inside(&b, d.x0 + i as f64 * d.cell, d.z0 + k as f64 * d.cell) {
                h[k * d.nx + i] = d.h[k * d.nx + i];
            }
        }
    }
    Dense { h, ..d.clone() }
}

/// A sparse lattice on its present tiles alone: its origin moved by whole tiles to the
/// first present one, its last nodes those of the last present one. The same nodes,
/// values and tiles, so the same bytes whichever area's grid held them (every area's grids
/// lie on whole multiples of `GRID_ANCHOR`); sampled where it has data, as the lattice
/// was (its cells are powers of two: moving the origin by whole cells leaves bilinear
/// interpolation's numbers as they were, away from the frame's centre, `bricks::Crop`).
pub fn rebased(l: &Lattice) -> Lattice {
    let t: Vec<(usize, usize)> = l.tiles().collect();
    let (Some(ti0), Some(tk0)) = (t.iter().map(|p| p.0).min(), t.iter().map(|p| p.1).min()) else {
        return Lattice::new(0.0, 0.0, l.cell, 2, 2, l.tile);
    };
    let (ti1, tk1) = (t.iter().map(|p| p.0).max().unwrap(), t.iter().map(|p| p.1).max().unwrap());
    let (nx, nz) = (l.nx.min((ti1 + 1) * l.tile) - ti0 * l.tile, l.nz.min((tk1 + 1) * l.tile) - tk0 * l.tile);
    let mut out = Lattice::new(l.x0 + (ti0 * l.tile) as f64 * l.cell, l.z0 + (tk0 * l.tile) as f64 * l.cell, l.cell, nx.max(2), nz.max(2), l.tile);
    for (ti, tk) in t {
        out.add_tile(ti - ti0, tk - tk0);
        out.tile_values_mut(ti - ti0, tk - tk0).unwrap().copy_from_slice(l.tile_values(ti, tk).unwrap());
    }
    out
}

/// A lattice stored on its present tiles (`rebased`) laid back in the origin and extent of
/// `g` (the box of fine ground in a level-9 cell's header, on which the near ground is
/// drawn), the same nodes, values and tiles (its own tiles' size); None when its tiles
/// do not lie on `g`'s nodes.
pub fn placed(l: &Lattice, g: &Lattice) -> Option<Lattice> {
    let step = l.cell * l.tile as f64;
    let (di, dk) = ((l.x0 - g.x0) / step, (l.z0 - g.z0) / step);
    if l.cell.to_bits() != g.cell.to_bits() || di.fract() != 0.0 || dk.fract() != 0.0 || di < 0.0 || dk < 0.0 {
        return None;
    }
    let (di, dk) = (di as usize, dk as usize);
    let mut out = Lattice::new(g.x0, g.z0, g.cell, g.nx, g.nz, l.tile);
    for (ti, tk) in l.tiles() {
        let (oi, ok) = (ti + di, tk + dk);
        if oi >= out.tx || ok >= out.tz {
            return None;
        }
        let v = l.tile_values(ti, tk)?;
        out.add_tile(oi, ok);
        let w = out.tile_values_mut(oi, ok)?;
        if w.len() != v.len() {
            return None;
        }
        w.copy_from_slice(v);
    }
    Some(out)
}

/// A lattice in its own geometry (origin, cell, node numbering) cut into blocks of `block`
/// nodes, with only the blocks that come within `m` of the cell and hold data in it.
fn cut_lattice(l: &Lattice, o: &Outline, m: f64, block: usize) -> Lattice {
    let mut out = Lattice::new(l.x0, l.z0, l.cell, l.nx, l.nz, block);
    for tk in 0..out.tz {
        for ti in 0..out.tx {
            let (is, ks) = out.tile_nodes(ti, tk);
            let (a, c) = (l.pos(is.start, ks.start), l.pos(is.end - 1, ks.end - 1));
            // (a node's cell reaches one node further)
            if !o.meets_box([a[0] - l.cell, c[0] + l.cell, a[1] - l.cell, c[1] + l.cell], m) {
                continue;
            }
            if !ks.clone().any(|k| is.clone().any(|i| l.present(i, k))) {
                continue;
            }
            out.add_tile(ti, tk);
            for k in ks.clone() {
                for i in is.clone() {
                    out.set(i, k, l.get(i, k));
                }
            }
        }
    }
    out
}

/// A tile's 2 m ground: the blocks of `l` (in its own geometry) that its cut keeps
/// ([`cut`]), for a lattice of the same geometry as the whole area's (its ground as
/// measured, `bricks`).
pub fn cut_ground(l: &Lattice, f: &S2Frame, cell: Cell) -> Lattice {
    cut_ground_in(l, f, cell, GROUND_MARGIN)
}

/// [`cut_ground`] with the nodes kept `gm` beyond the cell [m].
pub fn cut_ground_in(l: &Lattice, f: &S2Frame, cell: Cell, gm: f64) -> Lattice {
    cut_lattice(l, &Outline { k: f.corners(cell) }, gm, GROUND_BLOCK)
}

/// The sample range [lo, hi] of road `ri` covering stations [s0, s1], one sample more at
/// each end.
fn range_of(whole: &Scene, ri: usize, s0: f64, s1: f64) -> (usize, usize) {
    let ss = &whole.roads[ri].samples;
    let (a, b) = (s0.min(s1), s0.max(s1));
    let lo = ss.partition_point(|q| q.s < a).saturating_sub(1);
    let hi = (ss.partition_point(|q| q.s <= b)).min(ss.len() - 1);
    (lo, hi.max(lo))
}

/// The cut of `cell` (`m` beyond it) from `part`, itself a cut of a larger cell holding
/// `cell` (a scene brick): its road pieces name the whole roads as `part`'s do. Inside
/// `part`'s own margin it equals the cut from the whole.
pub fn recut(part: &Scene, cell: Cell, m: f64) -> Scene {
    let mut t = cut_in(part, cell, "", 0, m, GROUND_MARGIN);
    for p in &mut t.world.roads {
        let q = &part.world.roads[p.id as usize];
        let first = q.first + p.first;
        *p = RoadPiece {
            id: q.id,
            cut: if first > 0 { cut::FIRST } else { 0 } | if p.cut & cut::LAST != 0 || q.cut & cut::LAST != 0 { cut::LAST } else { 0 },
            first,
            s0: q.s0,
            s1: q.s1,
            half: q.half,
            ds0: q.ds0,
        };
    }
    t
}

/// A number of a thing of the map made from what it is, not from where it stands in a
/// list: the FNV-1a hash of `words`, folded to 32 bits.
fn key_of(words: impl IntoIterator<Item = i64>) -> u32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for w in words {
        for b in w.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    (h ^ (h >> 32)) as u32
}

/// A length on the frame in whole centimetres (the keys' unit).
fn cm(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

/// A building's own number (scene bricks): from its footprint's corners on the frame, so
/// the same building has the same number in every brick and bake that holds it. (Its look
/// is drawn from its outline: the game's `scenery_view::look_key`.)
pub fn building_key(b: &crate::format::Building) -> u32 {
    key_of(b.pts.iter().flat_map(|p| [cm(p[0]), cm(p[1])]))
}

/// A tree's own number (scene bricks): from its place on the frame.
pub fn tree_key(t: &crate::format::Tree) -> u32 {
    key_of([cm(t.p[0] as f64), cm(t.p[2] as f64), 1])
}

/// The step of a route's outline in the headers of scene bricks (`route_outline`) [m] (a
/// choice: the ground is read a felt tile, about 1 km, at a time, so a place found to within
/// this is found).
pub const OUTLINE_STEP: f64 = 250.0;

/// Of a route's cross-sections those its outline keeps: the first of every `OUTLINE_STEP`
/// of its stations and its two ends (all of them, of an outline).
pub fn outline(ss: &[crate::format::RoadSample]) -> impl Iterator<Item = &crate::format::RoadSample> {
    let step = |q: &crate::format::RoadSample| (q.s / OUTLINE_STEP).floor();
    (0..ss.len()).filter(move |&i| i == 0 || i + 1 == ss.len() || step(&ss[i]) > step(&ss[i - 1])).map(|i| &ss[i])
}

/// The routes (`RoadKind::Main`) of a whole scene as the header of a brick cell keeps
/// them: of each, the cross-sections of its `outline` whose centre `here` holds, with the
/// whole road's figures.
pub fn route_outline(whole: &Scene, here: impl Fn([f64; 2]) -> bool) -> (Vec<crate::format::Road>, Vec<RoadPiece>) {
    let mut out = (Vec::new(), Vec::new());
    for (r, piece) in whole.roads.iter().zip(whole_pieces(whole)).filter(|(r, _)| r.kind == crate::RoadKind::Main) {
        let samples: Vec<_> = outline(&r.samples).filter(|q| here(q.p)).copied().collect();
        if !samples.is_empty() {
            out.0.push(crate::format::Road { samples, ..r.clone() });
            out.1.push(piece);
        }
    }
    out
}

/// Each road's own number (scene bricks), in the scene's order: from the map's ways it was
/// built from, its kind and name; where two roads would share one, their first samples'
/// places are taken in too (and, should those meet, the road's index). Rough ground and
/// the looks along a road are seeded by it.
pub fn road_keys(scene: &Scene) -> Vec<u32> {
    let own = |r: &crate::format::Road| key_of(r.osm.iter().map(|&w| w as i64).chain([r.kind as u8 as i64]).chain(r.name.bytes().map(i64::from)));
    let mut keys: Vec<u32> = scene.roads.iter().map(own).collect();
    let mut count: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    keys.iter().for_each(|k| *count.entry(*k).or_default() += 1);
    for (k, r) in keys.iter_mut().zip(&scene.roads) {
        if count[k] > 1 {
            let p = r.samples.first().map_or([0.0, 0.0], |q| q.p);
            *k = key_of([*k as i64, cm(p[0]), cm(p[1])]);
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (i, k) in keys.iter_mut().enumerate() {
        if !seen.insert(*k) {
            *k = key_of([*k as i64, i as i64]);
            seen.insert(*k);
        }
    }
    keys
}

/// Every road of a whole scene as one piece numbered by its own number (`road_keys`), as a
/// brick's road pieces are: a scene kept in one file is drawn and felt by the numbers its
/// bricks have (`SceneTerrain::piece`).
pub fn whole_pieces(whole: &Scene) -> Vec<RoadPiece> {
    let form = |q: &crate::format::RoadSample| (q.hw[0] + q.verge.max(q.kerb[0])).max(q.hw[1] + q.verge.max(q.kerb[1]));
    whole
        .roads
        .iter()
        .zip(road_keys(whole))
        .map(|(r, id)| {
            let ss = &r.samples;
            RoadPiece { id, cut: 0, first: 0, s0: ss[0].s, s1: ss[ss.len() - 1].s, half: ss.iter().map(form).fold(0.0, f64::max), ds0: if ss.len() > 1 { ss[1].s - ss[0].s } else { 1.0 } }
        })
        .collect()
}

/// A cut's road pieces named by their roads' own numbers (`keys`, of the whole scene's
/// roads, `road_keys`) instead of the whole scene's indices.
pub fn keyed_pieces(cut: &mut Scene, keys: &[u32]) {
    for p in &mut cut.world.roads {
        p.id = keys[p.id as usize];
    }
}

/// The tile of `cell`: what of `whole` its physics needs (see the module text). `bake` is
/// the whole area's checksum, `area` its name.
pub fn cut(whole: &Scene, cell: Cell, area: &str, bake: u64) -> Scene {
    cut_in(whole, cell, area, bake, MARGIN, GROUND_MARGIN)
}

/// [`cut`] with the content reaching `m` beyond the cell and the ground and the cover `gm`
/// [m] (a scene brick's, `BRICK_MARGIN`).
pub fn cut_in(whole: &Scene, cell: Cell, area: &str, bake: u64, m: f64, gm: f64) -> Scene {
    let f = s2frame(whole).expect("a world area");
    let o = Outline { k: f.corners(cell) };
    let (g, gw) = tile_boxes(&f, cell);
    // Roads: the sample range of each road within the margin of the cell.
    let mut ranges: std::collections::BTreeMap<usize, (usize, usize)> = std::collections::BTreeMap::new();
    for (ri, r) in whole.roads.iter().enumerate() {
        let ins: Vec<usize> = r.samples.iter().enumerate().filter(|(_, q)| o.near(q.p[0], q.p[1], m.max(PAVING_MARGIN))).map(|(k, _)| k).collect();
        if let (Some(&a), Some(&b)) = (ins.first(), ins.last()) {
            ranges.insert(ri, (a.saturating_sub(1), (b + 1).min(r.samples.len() - 1)));
        }
    }
    // Structures whole, and through bridge groups the other members (and their roads):
    // until nothing grows.
    let group_of: std::collections::HashMap<usize, usize> = whole.bridge_groups.iter().enumerate().flat_map(|(gi, g)| g.iter().map(move |&k| (k as usize, gi))).collect();
    let mut keep_st = vec![false; whole.structures.len()];
    loop {
        let mut grew = false;
        for (k, st) in whole.structures.iter().enumerate() {
            let ri = st.road as usize;
            let Some(&(lo, hi)) = ranges.get(&ri) else { continue };
            let ss = &whole.roads[ri].samples;
            let (a, b) = (st.s[0].min(st.s[1]), st.s[0].max(st.s[1]));
            if !keep_st[k] && b >= ss[lo].s && a <= ss[hi].s {
                keep_st[k] = true;
                grew = true;
            }
            if keep_st[k] {
                let (l2, h2) = range_of(whole, ri, a, b);
                if l2 < lo || h2 > hi {
                    ranges.insert(ri, (lo.min(l2), hi.max(h2)));
                    grew = true;
                }
                for &m in group_of.get(&k).map(|&gi| &whole.bridge_groups[gi]).into_iter().flatten() {
                    let m = m as usize;
                    if !keep_st[m] {
                        keep_st[m] = true;
                        grew = true;
                    }
                    let o = &whole.structures[m];
                    let r2 = range_of(whole, o.road as usize, o.s[0], o.s[1]);
                    let e = ranges.entry(o.road as usize).or_insert(r2);
                    let merged = (e.0.min(r2.0), e.1.max(r2.1));
                    if merged != *e {
                        *e = merged;
                        grew = true;
                    }
                }
            }
        }
        if !grew {
            break;
        }
    }
    let form = |q: &crate::format::RoadSample| (q.hw[0] + q.verge.max(q.kerb[0])).max(q.hw[1] + q.verge.max(q.kerb[1]));
    let mut road_map = std::collections::HashMap::new();
    let mut roads = Vec::new();
    let mut pieces = Vec::new();
    for (&ri, &(lo, hi)) in &ranges {
        let r = &whole.roads[ri];
        let ss = &r.samples;
        road_map.insert(ri, roads.len());
        roads.push(crate::format::Road { samples: ss[lo..=hi].to_vec(), ..r.clone() });
        pieces.push(RoadPiece {
            id: ri as u32,
            cut: if lo > 0 { cut::FIRST } else { 0 } | if hi + 1 < ss.len() { cut::LAST } else { 0 },
            first: lo as u32,
            s0: ss[0].s,
            s1: ss[ss.len() - 1].s,
            half: ss.iter().map(form).fold(0.0, f64::max),
            ds0: if ss.len() > 1 { ss[1].s - ss[0].s } else { 1.0 },
        });
    }
    let mut st_map = std::collections::HashMap::new();
    let mut structures = Vec::new();
    for (k, st) in whole.structures.iter().enumerate() {
        if keep_st[k] {
            st_map.insert(k, structures.len());
            structures.push(crate::format::Structure { road: road_map[&(st.road as usize)] as u32, ..st.clone() });
        }
    }
    let bridge_groups = whole.bridge_groups.iter().filter(|gr| gr.iter().all(|k| st_map.contains_key(&(*k as usize)))).map(|gr| gr.iter().map(|k| st_map[&(*k as usize)] as u32).collect()).collect();
    let lines = |v: &[crate::format::Line3]| v.iter().filter(|l| o.meets(l.pts.iter().map(|p| [p[0], p[2]]), m)).cloned().collect::<Vec<_>>();
    Scene {
        name: format!("{area}:{}", cell.token()),
        title: whole.title.clone(),
        attribution: whole.attribution.clone(),
        notes: Vec::new(),
        drawing: whole.drawing,
        zone: whole.zone,
        origin_utm: whole.origin_utm,
        origin_latlon: whole.origin_latlon,
        start: whole.start,
        sea_level: whole.sea_level,
        waters: whole.waters.clone(),
        water: mask_dense(&whole.water, gw),
        grid: Grid { fine: cut_lattice(&whole.grid.fine, &o, gm, GROUND_BLOCK), far: mask_dense(&whole.grid.far, g) },
        cover: crate::format::CoverGrid { cells: cut_lattice(&whole.cover.cells, &o, gm, COVER_BLOCK), far: mask_dense(&whole.cover.far, g) },
        roads,
        rails: lines(&whole.rails),
        barriers: lines(&whole.barriers),
        railway: whole.railway.iter().filter(|l| o.meets(l.pts.iter().map(|p| [p[0], p[2]]), m.max(RAIL_MARGIN))).cloned().collect(),
        minor: lines(&whole.minor),
        trees: whole.trees.iter().filter(|t| o.near(t.p[0] as f64, t.p[2] as f64, m)).cloned().collect(),
        structures,
        patches: whole.patches.iter().filter(|p| o.meets([[p.x0, p.z0], [p.x0 + p.cell * (p.nx - 1) as f64, p.z0 + p.cell * (p.nz - 1) as f64]].into_iter(), m.max(PAVING_MARGIN))).cloned().collect(),
        islands: whole.islands.iter().filter(|i| o.meets(i.pts.iter().copied(), m)).cloned().collect(),
        paint: whole.paint.iter().filter(|p| o.meets(p.pts.iter().copied(), m)).cloned().collect(),
        buildings: whole.buildings.iter().filter(|b| o.meets(b.pts.iter().copied(), m)).cloned().collect(),
        walls: whole.walls.iter().filter(|w| o.meets(w.pts.iter().copied(), m)).cloned().collect(),
        props: whole.props.iter().filter(|p| o.near(p.p[0], p.p[2], m)).cloned().collect(),
        // (by its points: `ends` are directions, not places)
        scenery: whole.scenery.iter().filter(|s| o.meets(s.pts.iter().map(|p| [p[0], p[2]]), m)).cloned().collect(),
        bridge_groups,
        places: Vec::new(),
        panorama: Dense::default(),
        rough: whole.rough,
        world: WorldExt {
            frame: whole.world.frame,
            tile: Some(TileRec { face: cell.face, level: cell.level, i: cell.i, j: cell.j, area: area.to_string(), margin: m, bake }),
            roads: pieces,
            kids: Vec::new(),
            parked: Vec::new(),
        },
    }
}

/// A scene with `like`'s header (frame, credits, origin, start, sea level, waters, drawing
/// rules) and nothing else: no ground, no roads, no things.
pub fn bare_scene(like: &Scene, name: &str) -> Scene {
    use crate::format::*;
    let empty = Lattice::new(0.0, 0.0, 1.0, 2, 2, 2);
    Scene {
        name: name.to_string(),
        title: like.title.clone(),
        attribution: like.attribution.clone(),
        notes: Vec::new(),
        drawing: like.drawing,
        zone: like.zone,
        origin_utm: like.origin_utm,
        origin_latlon: like.origin_latlon,
        start: like.start,
        sea_level: like.sea_level,
        waters: like.waters.clone(),
        water: Default::default(),
        grid: Grid { fine: empty.clone(), far: Default::default() },
        cover: CoverGrid { cells: empty, far: Default::default() },
        roads: Vec::new(),
        rails: Vec::new(),
        barriers: Vec::new(),
        railway: Vec::new(),
        minor: Vec::new(),
        trees: Vec::new(),
        structures: Vec::new(),
        patches: Vec::new(),
        islands: Vec::new(),
        paint: Vec::new(),
        buildings: Vec::new(),
        walls: Vec::new(),
        props: Vec::new(),
        scenery: Vec::new(),
        bridge_groups: Vec::new(),
        places: Vec::new(),
        panorama: Default::default(),
        rough: like.rough,
        world: WorldExt { frame: like.world.frame, ..Default::default() },
    }
}

/// The version of the world's objects: the name of their folder (`v10`). It goes up when
/// the bytes of any kind of object in the folder change: the scene cut into tiles and
/// directories (the scene format, [`crate::format::VERSION`]), the meshfile of the chunks,
/// mid and far objects, the pictures from above and their lists (`topview`), the areas'
/// parts of a fixed name ([`AreaParts`]) and the index ([`WorldIndex`]). A build reads the
/// folder of its own version only, so the objects of two versions live side by side.
/// It started equal to the scene format's version (10); the two need not stay equal.
pub const WORLD_VERSION: u32 = 10;

/// The folder of the world's objects under a base, and in a baked folder and the game's
/// cache: `v` and [`WORLD_VERSION`], `v10` today. Objects are at `<base>/v10/<level>/<name>`.
pub fn version_folder() -> String {
    format!("v{WORLD_VERSION}")
}

/// Whether a folder's or an address's last part names a format's folder (`v` and digits).
pub fn is_version_folder(name: &str) -> bool {
    name.strip_prefix('v').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// The objects with fixed names, a directory (`5/<token>.m7t`) and a directory's list of
/// pictures from above (`5/<token>.top.m7l`), hold one part for each area that reaches
/// their cell: areas are baked and published one at a time into one folder of their
/// format, and two areas can share a level-5 cell. Everything below a directory is named
/// by its checksum, so the areas' objects never collide; only these two are merged
/// ([`AreaParts::merged`]: an area's parts replace that area's, the others stay).
///
/// Bytes: `M7AREAS\0`, `u32` 1, `u32` the count, then per part (sorted by area, each area
/// once) `u16` the area's name's length, the name (UTF-8), `u64` the part's length, the
/// part (a directory: a world object, `object_bytes`; a list: `topview::TopList`'s bytes);
/// then FNV-1a 64 of everything before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AreaParts {
    /// (area, part), sorted by area, each area once.
    pub parts: Vec<(String, Vec<u8>)>,
}

pub const AREAS_MAGIC: &[u8; 8] = b"M7AREAS\0";

/// The index of a version folder: every directory in it (level-5 cells), so a reader that
/// cannot list the folder (a bucket over HTTP) finds every area's, a new area's too, with
/// no new build. Under [`INDEX_NAME`] beside the levels' folders; written again whenever an
/// area is put in, after the directories it names. `M7INDEX\0`, `u32` 1, the count, per
/// directory its cell's token (`u8` length, ASCII), sorted, then the FNV-1a 64 of all before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldIndex {
    pub dirs: Vec<crate::s2cell::Cell>,
}

pub const INDEX_MAGIC: &[u8; 8] = b"M7INDEX\0";
pub const INDEX_NAME: &str = "index.m7i";

impl WorldIndex {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut dirs = self.dirs.clone();
        dirs.sort();
        dirs.dedup();
        let mut b = INDEX_MAGIC.to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&(dirs.len() as u32).to_le_bytes());
        for c in dirs {
            let t = c.token();
            b.push(t.len() as u8);
            b.extend_from_slice(t.as_bytes());
        }
        let h = crate::format::fnv1a(&b);
        b.extend_from_slice(&h.to_le_bytes());
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<WorldIndex, String> {
        if b.len() < 8 + 4 + 4 + 8 || &b[..8] != INDEX_MAGIC {
            return Err("not a 7m world index".into());
        }
        let (body, tail) = b.split_at(b.len() - 8);
        if crate::format::fnv1a(body) != u64::from_le_bytes(tail.try_into().unwrap()) {
            return Err("world index: checksum mismatch (damaged or truncated)".into());
        }
        let v = u32::from_le_bytes(body[8..12].try_into().unwrap());
        if v != 1 {
            return Err(format!("world index: version {v}, this build reads 1"));
        }
        let n = u32::from_le_bytes(body[12..16].try_into().unwrap()) as usize;
        let short = || "world index: wrong length".to_string();
        let mut at = 16;
        let mut dirs = Vec::with_capacity(n.min(1 << 16));
        for _ in 0..n {
            let len = *body.get(at).ok_or_else(short)? as usize;
            let t = std::str::from_utf8(body.get(at + 1..at + 1 + len).ok_or_else(short)?).map_err(|_| short())?;
            at += 1 + len;
            dirs.push(crate::s2cell::Cell::from_token(t).ok_or(format!("world index: {t:?} is not a cell"))?);
        }
        if at != body.len() {
            return Err(short());
        }
        Ok(WorldIndex { dirs })
    }
}

/// The area of a bare list of pictures from above ([`AreaParts::any`]): its directory's.
pub const BARE_LIST_AREA: &str = "";

impl AreaParts {
    /// A level-5 object as parts: one of areas as it is; a bare one, as the first bake of an
    /// area wrote it into the folder alone (a world object, or a `topview::TopList`), as the
    /// one part of its area: a directory's area is the one its cell record names, a list's
    /// is [`BARE_LIST_AREA`] (its directory's, which the reader knows).
    pub fn any(b: &[u8]) -> Result<AreaParts, String> {
        if b.starts_with(AREAS_MAGIC) {
            return AreaParts::from_bytes(b);
        }
        if b.starts_with(crate::topview::LIST_MAGIC) {
            crate::topview::TopList::from_bytes(b)?;
            return Ok(AreaParts::one(BARE_LIST_AREA, b.to_vec()));
        }
        let file = object_scene_file(b)?;
        let scene = crate::Scene::from_bytes(&file)?;
        let area = scene.world.tile.as_ref().map(|t| t.area.clone()).ok_or("a world object without its cell record")?;
        Ok(AreaParts::one(&area, b.to_vec()))
    }

    /// One area's part.
    pub fn one(area: &str, part: Vec<u8>) -> AreaParts {
        AreaParts { parts: vec![(area.to_string(), part)] }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = AREAS_MAGIC.to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&(self.parts.len() as u32).to_le_bytes());
        let mut parts: Vec<&(String, Vec<u8>)> = self.parts.iter().collect();
        parts.sort_by(|a, b| a.0.cmp(&b.0));
        for (area, part) in parts {
            b.extend_from_slice(&(area.len() as u16).to_le_bytes());
            b.extend_from_slice(area.as_bytes());
            b.extend_from_slice(&(part.len() as u64).to_le_bytes());
            b.extend_from_slice(part);
        }
        let h = crate::format::fnv1a(&b);
        b.extend_from_slice(&h.to_le_bytes());
        b
    }

    /// Whole, sealed, sorted, each area once.
    pub fn from_bytes(b: &[u8]) -> Result<AreaParts, String> {
        if b.len() < 8 + 4 + 4 + 8 || &b[..8] != AREAS_MAGIC {
            return Err("not a 7m object of areas".into());
        }
        let (body, tail) = b.split_at(b.len() - 8);
        if crate::format::fnv1a(body) != u64::from_le_bytes(tail.try_into().unwrap()) {
            return Err("object of areas: checksum mismatch (damaged or truncated)".into());
        }
        let v = u32::from_le_bytes(body[8..12].try_into().unwrap());
        if v != 1 {
            return Err(format!("object of areas: version {v}, this build reads 1"));
        }
        let n = u32::from_le_bytes(body[12..16].try_into().unwrap()) as usize;
        let short = || "object of areas: wrong length".to_string();
        let mut at = 16;
        let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
        for _ in 0..n {
            let len = u16::from_le_bytes(body.get(at..at + 2).ok_or_else(short)?.try_into().unwrap()) as usize;
            at += 2;
            let area = std::str::from_utf8(body.get(at..at + len).ok_or_else(short)?).map_err(|_| "object of areas: a name not UTF-8".to_string())?.to_string();
            at += len;
            let len = u64::from_le_bytes(body.get(at..at + 8).ok_or_else(short)?.try_into().unwrap()) as usize;
            at += 8;
            let part = body.get(at..at.checked_add(len).ok_or_else(short)?).ok_or_else(short)?.to_vec();
            at += len;
            if parts.last().is_some_and(|p| p.0 >= area) {
                return Err(format!("object of areas: {area:?} out of order or twice"));
            }
            parts.push((area, part));
        }
        if at != body.len() {
            return Err(short());
        }
        Ok(AreaParts { parts })
    }

    /// The areas named.
    pub fn areas(&self) -> Vec<&str> {
        self.parts.iter().map(|p| p.0.as_str()).collect()
    }

    /// The part of `area`, if any.
    pub fn part(&self, area: &str) -> Option<&[u8]> {
        self.parts.iter().find(|p| p.0 == area).map(|p| p.1.as_slice())
    }

    /// These parts with `newer`'s in place of those of the same areas; the other areas'
    /// parts kept as they are.
    pub fn merged(&self, newer: &AreaParts) -> AreaParts {
        let mut parts: Vec<(String, Vec<u8>)> = self.parts.iter().filter(|p| newer.part(&p.0).is_none()).cloned().collect();
        parts.extend(newer.parts.iter().cloned());
        parts.sort_by(|a, b| a.0.cmp(&b.0));
        AreaParts { parts }
    }
}

/// An object's bytes: `M7TILE\0\0`, `u32` 1, `u64` the scene file's length, then the scene
/// file zlib-deflated.
pub fn object_bytes(scene_file: &[u8]) -> Vec<u8> {
    let mut out = b"M7TILE\0\0".to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(scene_file.len() as u64).to_le_bytes());
    out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(scene_file, 9));
    out
}

/// The scene file inside an object.
pub fn object_scene_file(object: &[u8]) -> Result<Vec<u8>, String> {
    if object.len() < 20 || &object[..8] != b"M7TILE\0\0" {
        return Err("not a 7m world object".into());
    }
    let v = u32::from_le_bytes(object[8..12].try_into().unwrap());
    if v != 1 {
        return Err(format!("world object version {v}, this build reads 1"));
    }
    let n = u64::from_le_bytes(object[12..20].try_into().unwrap()) as usize;
    let b = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&object[20..], n).map_err(|e| format!("world object: {e:?}"))?;
    if b.len() != n {
        return Err("world object: truncated".into());
    }
    Ok(b)
}

/// The checksum of a scene file (its trailer, the FNV-1a 64 of the rest).
pub fn file_checksum(scene_file: &[u8]) -> u64 {
    u64::from_le_bytes(scene_file[scene_file.len() - 8..].try_into().unwrap())
}

/// An object's path under its format's folder ([`version_folder`]): `<level>/<token>.<checksum>.m7t`.
pub fn object_path(cell: Cell, scene_file: &[u8]) -> String {
    format!("{}/{}.{:016x}.m7t", cell.level, cell.token(), file_checksum(scene_file))
}

/// What differed between a tile's surface and the whole area's, at the points checked.
#[derive(Debug, Default)]
pub struct Comparison {
    pub points: usize,
    pub differ: usize,
    /// The first few differences, described.
    pub first: Vec<String>,
}

/// Compare a tile's surface with the whole area's at points of the tile's cell: a grid
/// every `step` m over the cell and points every `edge_step` m along its edges (each point
/// taken by the cell the partition gives it). At each: the top height, the level and the
/// ground (friction, soil) felt at four heights, the land cover, and the roads located
/// there (by the road's own number, `road_keys`, segment, parameter, station, offset and distance beyond).
/// Bit for bit.
pub fn compare(whole: &SceneTerrain, tile_scene: &Scene, tile: &SceneTerrain, cell: Cell, step: f64, edge_step: f64) -> Comparison {
    use m7_physics::Terrain;
    let f = s2frame(tile_scene).expect("a world tile");
    let pieces = &tile_scene.world.roads;
    let mut pts = Vec::new();
    let bb = f.bbox(cell);
    let nx = ((bb[1] - bb[0]) / step).ceil() as usize;
    let nz = ((bb[3] - bb[2]) / step).ceil() as usize;
    for k in 0..=nz {
        for i in 0..=nx {
            pts.push([bb[0] + i as f64 * step, bb[2] + k as f64 * step]);
        }
    }
    let c = f.corners(cell);
    for e in 0..4 {
        let (a, b) = (c[e], c[(e + 1) % 4]);
        let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / edge_step).ceil() as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            pts.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    let mut out = Comparison::default();
    for p in pts {
        let [x, z] = p;
        if f.cell(x, z, cell.level) != cell {
            continue;
        }
        out.points += 1;
        let mut what = Vec::new();
        let (h0, h1) = (whole.height(x, z), tile.height(x, z));
        if h0.to_bits() != h1.to_bits() {
            what.push(format!("height {h0} / {h1}"));
        }
        for y in [h0 + 0.3, whole.natural(x, z) + 0.3, h0 - 3.0, -1.0e4] {
            let (a, b) = (whole.height_near(x, z, y), tile.height_near(x, z, y));
            if a.to_bits() != b.to_bits() {
                what.push(format!("height near {y:.2}: {a} / {b}"));
            }
            let (a, b) = (whole.ground_near(x, z, y), tile.ground_near(x, z, y));
            if format!("{a:?}") != format!("{b:?}") {
                what.push(format!("ground near {y:.2}: {a:?} / {b:?}"));
            }
        }
        let (a, b) = (whole.cover_at(x, z), tile.cover_at(x, z));
        if a != b {
            what.push(format!("cover {a:?} / {b:?}"));
        }
        let key = |h: &crate::terrain::Hit, map: &dyn Fn(usize, usize) -> (usize, usize)| {
            let (r, s) = map(h.road, h.seg);
            (r, s, h.t.to_bits(), h.s.to_bits(), h.d.to_bits(), h.beyond.to_bits())
        };
        let mut ha: Vec<_> = whole.hits(x, z).iter().flatten().map(|h| key(h, &|r, s| (whole.piece(r).id as usize, s))).collect();
        let mut hb: Vec<_> = tile.hits(x, z).iter().flatten().map(|h| key(h, &|r, s| (pieces[r].id as usize, s + pieces[r].first as usize))).collect();
        ha.sort();
        hb.sort();
        if ha != hb {
            what.push(format!("hits {ha:?} / {hb:?}"));
        }
        if !what.is_empty() {
            out.differ += 1;
            if out.first.len() < 12 {
                out.first.push(format!("({x:.3}, {z:.3}): {}", what.join("; ")));
            }
        }
    }
    out
}

/// A felt tile read for the game: its scene and the physics surface over it.
pub struct Tile {
    pub cell: Cell,
    pub scene: Scene,
    pub terrain: SceneTerrain,
}

impl Tile {
    /// A tile from its object's bytes, checked against the checksum its parent lists.
    pub fn read(object: &[u8], want: u64) -> Result<Tile, String> {
        let file = object_scene_file(object)?;
        if file_checksum(&file) != want {
            return Err("world tile: not the object listed".into());
        }
        let scene = Scene::from_bytes(&file)?;
        let t = scene.world.tile.as_ref().ok_or("world tile: no cell")?;
        let cell = Cell { face: t.face, level: t.level, i: t.i, j: t.j };
        let terrain = SceneTerrain::new(&scene);
        Ok(Tile { cell, scene, terrain })
    }
}

/// The world scene's physics surface: a point is answered by the tile whose cell holds it
/// (the frame's partition, `S2Frame::cell`), as the whole area would answer it
/// (`compare`). Tiles come and go whole. Where no tile is loaded the ground is far below:
/// the game holds the simulation before the car gets there (`ready_near`).
pub struct WorldTerrain {
    pub frame: S2Frame,
    tiles: std::sync::RwLock<std::collections::HashMap<(u32, u32), std::sync::Arc<Tile>>>,
    /// The exact pieces of the bricks read (`set_exact`): inside its box a piece answers
    /// before the tiles.
    exact: std::sync::RwLock<Vec<std::sync::Arc<Exact>>>,
    /// The box holding every piece set (x0, x1, z0, z1, as `f64` bits; empty until one is):
    /// a query outside it, as most are, asks no lock.
    exact_box: [std::sync::atomic::AtomicU64; 4],
}

/// An exact piece of ground a brick carries: a terrain in its own metres, placed in the
/// frame by one addition (`offset`) and its heights raised by `lift`, answering every query
/// inside `frame_box` (the frame's x0, x1, z0, z1: its outline placed). Off it, the tiles
/// answer.
pub struct Exact {
    /// What it is known by (its brick's cell id): a piece set again replaces the one before.
    pub key: u64,
    /// What it carries besides its ground, by name: the props list and the drawing the
    /// game puts on it (`lot`: the lot's); empty for none.
    pub name: String,
    pub frame_box: [f64; 4],
    pub offset: [f64; 2],
    pub lift: f64,
    pub terrain: std::sync::Arc<dyn m7_physics::Terrain + Send + Sync>,
}

impl Exact {
    /// Whether the frame's (x, z) is on it.
    #[inline]
    pub fn holds(&self, x: f64, z: f64) -> bool {
        let b = &self.frame_box;
        x >= b[0] && x <= b[1] && z >= b[2] && z <= b[3]
    }

    /// The frame's (x, z) in the piece's own metres.
    #[inline]
    pub fn own(&self, x: f64, z: f64) -> [f64; 2] {
        [x - self.offset[0], z - self.offset[1]]
    }
}

/// The height reported where no tile is loaded [m].
pub const NO_GROUND: f64 = -10_000.0;

impl WorldTerrain {
    pub fn new(frame: S2Frame) -> WorldTerrain {
        let side = |v: f64| std::sync::atomic::AtomicU64::new(v.to_bits());
        WorldTerrain {
            frame,
            tiles: Default::default(),
            exact: Default::default(),
            exact_box: [side(f64::INFINITY), side(f64::NEG_INFINITY), side(f64::INFINITY), side(f64::NEG_INFINITY)],
        }
    }

    /// Whether (x, z) is inside the box of the pieces set (`exact_box`).
    #[inline]
    fn in_exact_box(&self, x: f64, z: f64) -> bool {
        let b = |k: usize| f64::from_bits(self.exact_box[k].load(std::sync::atomic::Ordering::Acquire));
        x >= b(0) && x <= b(1) && z >= b(2) && z <= b(3)
    }

    /// An exact piece in, replacing the one of the same key.
    pub fn set_exact(&self, e: Exact) {
        let mut v = self.exact.write().unwrap();
        v.retain(|o| o.key != e.key);
        // (grown, never shrunk: a piece set again in a smaller box leaves it wider, which
        // only costs a lock)
        let grow = |k: usize, v: f64, wider: fn(f64, f64) -> f64| {
            let a = &self.exact_box[k];
            let was = f64::from_bits(a.load(std::sync::atomic::Ordering::Acquire));
            a.store(wider(was, v).to_bits(), std::sync::atomic::Ordering::Release);
        };
        grow(0, e.frame_box[0], f64::min);
        grow(1, e.frame_box[1], f64::max);
        grow(2, e.frame_box[2], f64::min);
        grow(3, e.frame_box[3], f64::max);
        v.push(std::sync::Arc::new(e));
    }

    /// The exact pieces in, in the order they came.
    pub fn exacts(&self) -> Vec<std::sync::Arc<Exact>> {
        self.exact.read().unwrap().clone()
    }

    /// The exact piece holding (x, z), if any.
    #[inline]
    pub fn exact_at(&self, x: f64, z: f64) -> Option<std::sync::Arc<Exact>> {
        if !self.in_exact_box(x, z) {
            return None;
        }
        self.exact.read().unwrap().iter().find(|e| e.holds(x, z)).cloned()
    }

    pub fn insert(&self, t: std::sync::Arc<Tile>) {
        self.tiles.write().unwrap().insert((t.cell.i, t.cell.j), t);
    }

    pub fn remove(&self, c: Cell) {
        self.tiles.write().unwrap().remove(&(c.i, c.j));
    }

    pub fn has(&self, c: Cell) -> bool {
        self.tiles.read().unwrap().contains_key(&(c.i, c.j))
    }

    pub fn loaded(&self) -> Vec<Cell> {
        self.tiles.read().unwrap().values().map(|t| t.cell).collect()
    }

    /// The tile holding (x, z), if loaded.
    #[inline]
    pub fn tile_at(&self, x: f64, z: f64) -> Option<std::sync::Arc<Tile>> {
        let c = self.frame.cell(x, z, TILE_LEVEL);
        self.tiles.read().unwrap().get(&(c.i, c.j)).cloned()
    }

    /// The tile cells within `r` of (x, z) (their bounding boxes).
    pub fn cells_near(&self, x: f64, z: f64, r: f64) -> Vec<Cell> {
        self.frame.cells_in([x - r, x + r, z - r, z + r], TILE_LEVEL, 200.0).into_iter().filter(|&c| self.within(c, x, z, r)).collect()
    }

    fn within(&self, c: Cell, x: f64, z: f64, r: f64) -> bool {
        let b = self.frame.bbox(c);
        let dx = (b[0] - x).max(x - b[1]).max(0.0);
        let dz = (b[2] - z).max(z - b[3]).max(0.0);
        dx.hypot(dz) <= r
    }

    /// The loaded tiles within `r` of (x, z).
    pub fn tiles_near(&self, x: f64, z: f64, r: f64) -> Vec<std::sync::Arc<Tile>> {
        self.tiles.read().unwrap().values().filter(|t| self.within(t.cell, x, z, r)).cloned().collect()
    }
}

/// (An exact piece first, in its own metres and its heights raised by its lift; else the
/// tile.)
impl m7_physics::Terrain for WorldTerrain {
    fn height(&self, x: f64, z: f64) -> f64 {
        if let Some(e) = self.exact_at(x, z) {
            let [u, v] = e.own(x, z);
            return e.terrain.height(u, v) + e.lift;
        }
        self.tile_at(x, z).map_or(NO_GROUND, |t| t.terrain.height(x, z))
    }
    fn mu_scale(&self, x: f64, z: f64) -> f64 {
        if let Some(e) = self.exact_at(x, z) {
            let [u, v] = e.own(x, z);
            return e.terrain.mu_scale(u, v);
        }
        self.tile_at(x, z).map_or(1.0, |t| t.terrain.mu_scale(x, z))
    }
    /// A rectangle wholly on an exact piece: the piece's answer, raised; anywhere else none
    /// (the tiles say nothing of it).
    fn flat_region(&self, x0: f64, x1: f64, z0: f64, z1: f64) -> Option<f64> {
        let e = self.exact_at(x0, z0).filter(|e| e.holds(x1, z1))?;
        let ([u0, v0], [u1, v1]) = (e.own(x0, z0), e.own(x1, z1));
        e.terrain.flat_region(u0, u1, v0, v1).map(|h| h + e.lift)
    }
    fn height_near(&self, x: f64, z: f64, y: f64) -> f64 {
        if let Some(e) = self.exact_at(x, z) {
            let [u, v] = e.own(x, z);
            return e.terrain.height_near(u, v, y - e.lift) + e.lift;
        }
        self.tile_at(x, z).map_or(NO_GROUND, |t| t.terrain.height_near(x, z, y))
    }
    fn mu_near(&self, x: f64, z: f64, y: f64) -> f64 {
        if let Some(e) = self.exact_at(x, z) {
            let [u, v] = e.own(x, z);
            return e.terrain.mu_near(u, v, y - e.lift);
        }
        self.tile_at(x, z).map_or(1.0, |t| t.terrain.mu_near(x, z, y))
    }
    fn ground_near(&self, x: f64, z: f64, y: f64) -> m7_physics::Ground {
        if let Some(e) = self.exact_at(x, z) {
            let [u, v] = e.own(x, z);
            return e.terrain.ground_near(u, v, y - e.lift);
        }
        self.tile_at(x, z).map_or(m7_physics::Ground::rigid(1.0), |t| t.terrain.ground_near(x, z, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An exact piece answers inside its box and the pieces' box grows with each set; a
    /// point outside every box is not a piece's (and asks no lock).
    #[test]
    fn exact_pieces_answer_inside_their_box() {
        let t = WorldTerrain::new(S2Frame { p0: [0.0; 3], ex: [1.0, 0.0, 0.0], ez: [0.0, 0.0, 1.0] });
        assert!(t.exact_at(0.0, 0.0).is_none(), "none set");
        let piece = |key: u64, frame_box: [f64; 4]| Exact {
            key,
            name: format!("p{key}"),
            frame_box,
            offset: [frame_box[0], frame_box[2]],
            lift: 0.0,
            terrain: std::sync::Arc::new(m7_physics::terrain::Flat::default()),
        };
        t.set_exact(piece(1, [100.0, 200.0, -50.0, 50.0]));
        assert_eq!(t.exact_at(150.0, 0.0).map(|e| e.key), Some(1));
        assert!(t.exact_at(99.0, 0.0).is_none() && t.exact_at(150.0, 51.0).is_none());
        t.set_exact(piece(2, [-300.0, -250.0, 400.0, 500.0]));
        assert_eq!(t.exact_at(-260.0, 450.0).map(|e| e.key), Some(2));
        assert_eq!(t.exact_at(150.0, 0.0).map(|e| e.key), Some(1));
        // (inside the pieces' box, outside both pieces)
        assert!(t.exact_at(0.0, 200.0).is_none());
        assert!(t.exact_at(-301.0, 450.0).is_none() && t.exact_at(0.0, 501.0).is_none());
    }

    #[test]
    fn a_rebased_lattice_is_placed_back_as_it_was() {
        // (a brick's ground: 16-node blocks of an area's 128-node tiles, two of them partial
        // at the area's edge)
        let g = Lattice::new(-70_016.0, -33_024.0, 2.0, 300, 200, 128);
        let mut l = Lattice::new(g.x0, g.z0, g.cell, g.nx, g.nz, GROUND_BLOCK);
        for (ti, tk) in [(3, 2), (4, 2), (18, 12)] {
            l.add_tile(ti, tk);
            let (is, ks) = l.tile_nodes(ti, tk);
            for k in ks {
                for i in is.clone() {
                    l.set(i, k, (i * 7 + k) as f32 * 0.25);
                }
            }
        }
        let r = rebased(&l);
        assert_eq!((r.x0, r.z0), (g.x0 + 96.0, g.z0 + 64.0));
        let back = placed(&r, &g).expect("placed back");
        let shape = |l: &Lattice| (l.x0, l.z0, l.cell, l.nx, l.nz, l.tile, l.tiles().collect::<Vec<_>>());
        assert_eq!(shape(&back), shape(&l));
        for (ti, tk) in l.tiles() {
            let bits = |l: &Lattice| l.tile_values(ti, tk).map(|v| v.iter().map(|h| h.to_bits()).collect::<Vec<_>>());
            assert_eq!(bits(&back), bits(&l));
        }
        // (off the geometry's nodes, or before its origin: not placed)
        assert!(placed(&r, &Lattice::new(g.x0 + 2.0, g.z0, 2.0, 300, 200, 128)).is_none());
        assert!(placed(&r, &Lattice::new(g.x0 + 128.0, g.z0, 2.0, 300, 200, 128)).is_none());
    }

    #[test]
    fn outline_distances() {
        // A square turned by 30 degrees: inside, beside an edge, off a corner.
        let (s, c) = 30f64.to_radians().sin_cos();
        let k = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]].map(|p: [f64; 2]| [c * p[0] - s * p[1], s * p[0] + c * p[1]]);
        let o = Outline { k };
        let at = |x: f64, z: f64| [c * x - s * z, s * x + c * z];
        let p = at(5.0, 5.0);
        assert_eq!(o.dist(p[0], p[1]), 0.0);
        let p = at(5.0, -3.0);
        assert!((o.dist(p[0], p[1]) - 3.0).abs() < 1e-9);
        let p = at(13.0, 14.0);
        assert!((o.dist(p[0], p[1]) - 5.0).abs() < 1e-9);
        assert!(o.near(p[0], p[1], 5.0 + 1e-9) && !o.near(p[0], p[1], 4.9));
        // A box overlapping the square meets it; one 50 m off does not, a margin of 50 m
        // brings it in.
        assert!(o.meets_box([4.0, 6.0, 4.0, 6.0], 0.0));
        assert!(!o.meets_box([60.0, 62.0, 0.0, 2.0], 0.0));
        assert!(o.meets_box([60.0, 62.0, 0.0, 2.0], 60.0));
    }

    #[test]
    fn the_index_round_trips_sorted() {
        use crate::s2cell::Cell;
        let a = Cell::of_latlon(38.02, 14.137, 5);
        let b = Cell::of_latlon(45.885, 10.842, 5);
        let i = WorldIndex { dirs: vec![b, a, b] };
        let bytes = i.to_bytes();
        let mut want = vec![a, b];
        want.sort();
        assert_eq!(WorldIndex::from_bytes(&bytes).unwrap().dirs, want);
        assert!(WorldIndex::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        let mut bad = bytes.clone();
        bad[17] ^= 1;
        assert!(WorldIndex::from_bytes(&bad).is_err());
    }

    #[test]
    fn area_parts_round_trip_and_merge() {
        assert_eq!(version_folder(), "v10");
        assert!(is_version_folder("v10") && is_version_folder("v9"));
        assert!(!is_version_folder("v") && !is_version_folder("f1") && !is_version_folder("v1x") && !is_version_folder("world"));
        // (written sorted whatever the order given)
        let a = AreaParts { parts: vec![("tusa-cefalu".into(), vec![1, 2, 3]), ("busa".into(), vec![9; 40])] };
        let b = a.to_bytes();
        let back = AreaParts::from_bytes(&b).unwrap();
        assert_eq!(back.areas(), vec!["busa", "tusa-cefalu"]);
        assert_eq!(back.part("tusa-cefalu"), Some(&[1u8, 2, 3][..]));
        assert_eq!(back.to_bytes(), b);
        assert!(AreaParts::from_bytes(&b[..b.len() - 1]).is_err());
        let mut bad = b.clone();
        bad[30] ^= 1;
        assert!(AreaParts::from_bytes(&bad).is_err());
        assert!(AreaParts::from_bytes(b"M7TILE\0\0 and some more bytes here").is_err());
        // An area published again replaces its own part only; a new area is added.
        let again = AreaParts::one("busa", vec![7; 5]);
        let m = back.merged(&again);
        assert_eq!(m.areas(), vec!["busa", "tusa-cefalu"]);
        assert_eq!((m.part("busa"), m.part("tusa-cefalu")), (Some(&[7u8; 5][..]), Some(&[1u8, 2, 3][..])));
        let m = m.merged(&AreaParts::one("etna", vec![4]));
        assert_eq!(m.areas(), vec!["busa", "etna", "tusa-cefalu"]);
        assert_eq!(AreaParts::default().merged(&again), again);
    }

    #[test]
    fn objects_round_trip() {
        let file = b"M7SCENE\0 not really a scene, but bytes with a trailer 12345678".to_vec();
        let o = object_bytes(&file);
        assert_eq!(object_scene_file(&o).unwrap(), file);
        assert!(object_scene_file(&o[..o.len() - 4]).is_err());
        assert!(object_scene_file(b"M7SCENE\0............").is_err());
        let c = Cell { face: 2, level: 13, i: 147, j: 3097 };
        assert_eq!(object_path(c, &file), format!("13/47821724.{:016x}.m7t", u64::from_le_bytes(*b"12345678")));
    }
}
