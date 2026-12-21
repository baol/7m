//! The world scene's bricks, format v11 (docs/superpowers/specs/2026-12-20-scene-bricks-v11.md):
//! the scene's own data cut to S2 cells, in two sets of files, one per licence, each object
//! compressed with deflate. This module holds the parts that do not depend on the frame the
//! bricks are kept in: the objects, their grids, and the ground as heights plus carving.
//!
//! - **Two sets**: `osm/` holds what comes from the map (everything but the heights, and
//!   the carving of the ground: per node, the change in height the baker made from the
//!   map, 0 where nothing was carved); `open/` holds the elevation data as measured, only
//!   resampled to the 2 m, 16 m and 60 m grids. The game adds the carving to the heights,
//!   which gives the baker's ground node for node: both are kept as whole centimetres (the
//!   panorama decimetres), as the scene file keeps them ([`cm`], [`dm`]).
//! - **An object**: `M7BRICK\0`, `u32` 1, `u8` its kind, the cell (`u8` face, `u8` level,
//!   `u32` i, `u32` j), `u64` the payload's length, `u64` the payload's FNV-1a 64 (its
//!   checksum, in its name), then the payload deflated (`miniz_oxide` at level 6, the
//!   same bytes on every machine; it reads back as fast as zstd at `ruzstd`'s level and is
//!   a fifth smaller, design note "How the ground is coded"). The payload is a list of sections,
//!   each a 4-byte tag, a `u64` length and its bytes. Named
//!   `<set>/<level>/<token>.<checksum>.<kind>.m7z` under `v11/`.
//! - **The brick lists** ([`List`]): one per level-5 cell, `osm/5/<token>.list`, a table of
//!   rows sorted by cell number (the cell, the kind, the checksum: the set is the kind's),
//!   one per object under that cell. A section (any cell) is one unbroken run of rows
//!   ([`List::split`]); two lists merge as sorted tables, the newer row winning
//!   ([`List::merge`]).
//! - **The index** (`index.m7i`, [`index_bytes`]): the level-5 cells that have a list.

use crate::format::H_BASE;
use crate::lattice::{Dense, Lattice};
use crate::s2cell::Cell;

/// The folder of this format.
pub const FOLDER: &str = "v11";
/// The map's set and the heights' set.
pub const OSM: &str = "osm";
pub const OPEN: &str = "open";

const MAGIC: &[u8; 8] = b"M7BRICK\0";
const HEADER: usize = 8 + 4 + 1 + 1 + 1 + 4 + 4 + 8 + 8;
/// A height (or level) with no value.
pub const NONE_Q: i32 = i32::MIN;

/// What an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A scene brick's map data and its carving (`osm/11`).
    Brick,
    /// A brick's 2 m ground as measured (`open/11`).
    Heights,
    /// A coarse cell's map data and carving (`osm/11`, `osm/9`).
    Coarse,
    /// A coarse cell's ground as measured (`open/11`, `open/9`).
    CoarseHeights,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Brick, Kind::Heights, Kind::Coarse, Kind::CoarseHeights];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Brick => "brick",
            Kind::Heights => "heights",
            Kind::Coarse => "coarse",
            Kind::CoarseHeights => "coarseheights",
        }
    }
    /// The set (folder, licence) an object of this kind is in.
    pub fn set(self) -> &'static str {
        match self {
            Kind::Heights | Kind::CoarseHeights => OPEN,
            _ => OSM,
        }
    }
    fn code(self) -> u8 {
        match self {
            Kind::Brick => 1,
            Kind::Heights => 2,
            Kind::Coarse => 3,
            Kind::CoarseHeights => 4,
        }
    }
    fn of(code: u8) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.code() == code)
    }
    pub fn of_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// How long `b` is deflated as an object's payload is.
pub fn deflated_len(b: &[u8]) -> usize {
    miniz_oxide::deflate::compress_to_vec(b, 6).len()
}

/// An object: its kind, its cell, its sections.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub kind: Kind,
    pub cell: Cell,
    pub sections: Vec<([u8; 4], Vec<u8>)>,
}

impl Object {
    pub fn new(kind: Kind, cell: Cell) -> Object {
        Object { kind, cell, sections: Vec::new() }
    }

    pub fn put(&mut self, tag: &[u8; 4], bytes: Vec<u8>) {
        self.sections.push((*tag, bytes));
    }

    pub fn get(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        self.sections.iter().find(|s| &s.0 == tag).map(|s| s.1.as_slice())
    }

    /// The payload before compression (its sections).
    pub fn payload(&self) -> Vec<u8> {
        let mut p = Vec::new();
        for (tag, b) in &self.sections {
            p.extend_from_slice(tag);
            p.extend_from_slice(&(b.len() as u64).to_le_bytes());
            p.extend_from_slice(b);
        }
        p
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let p = self.payload();
        let mut b = MAGIC.to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.push(self.kind.code());
        b.push(self.cell.face);
        b.push(self.cell.level);
        b.extend_from_slice(&self.cell.i.to_le_bytes());
        b.extend_from_slice(&self.cell.j.to_le_bytes());
        b.extend_from_slice(&(p.len() as u64).to_le_bytes());
        b.extend_from_slice(&crate::format::fnv1a(&p).to_le_bytes());
        b.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(&p, 6));
        b
    }

    /// The checksum in an object's header (its payload's FNV-1a 64; not checked here).
    pub fn checksum(b: &[u8]) -> u64 {
        b.get(HEADER - 8..HEADER).map_or(0, |s| u64::from_le_bytes(s.try_into().unwrap()))
    }

    /// An object from its bytes: whole (its payload of the length and checksum its header
    /// gives), of a kind this build knows.
    pub fn from_bytes(b: &[u8]) -> Result<Object, String> {
        if b.len() < HEADER || &b[..8] != MAGIC {
            return Err("not a 7m brick".into());
        }
        let v = u32::from_le_bytes(b[8..12].try_into().unwrap());
        if v != 1 {
            return Err(format!("brick version {v}, this build reads 1"));
        }
        let kind = Kind::of(b[12]).ok_or(format!("brick of unknown kind {}", b[12]))?;
        let cell = Cell { face: b[13], level: b[14], i: u32::from_le_bytes(b[15..19].try_into().unwrap()), j: u32::from_le_bytes(b[19..23].try_into().unwrap()) };
        let n = u64::from_le_bytes(b[23..31].try_into().unwrap()) as usize;
        let sum = u64::from_le_bytes(b[31..39].try_into().unwrap());
        if n > 1 << 30 {
            return Err("brick: too big".into());
        }
        let p = miniz_oxide::inflate::decompress_to_vec_with_limit(&b[HEADER..], n).map_err(|e| format!("brick: {e:?}"))?;
        if p.len() != n || crate::format::fnv1a(&p) != sum {
            return Err("brick: checksum mismatch (damaged or truncated)".into());
        }
        let mut sections = Vec::new();
        let mut at = 0;
        while at < p.len() {
            let short = || "brick: a section cut short".to_string();
            let tag: [u8; 4] = p.get(at..at + 4).ok_or_else(short)?.try_into().unwrap();
            let len = u64::from_le_bytes(p.get(at + 4..at + 12).ok_or_else(short)?.try_into().unwrap()) as usize;
            let body = p.get(at + 12..(at + 12).checked_add(len).ok_or_else(short)?).ok_or_else(short)?.to_vec();
            sections.push((tag, body));
            at += 12 + len;
        }
        Ok(Object { kind, cell, sections })
    }

    /// The object's path under the format's folder.
    pub fn path(&self, bytes: &[u8]) -> String {
        path(self.kind, self.cell, Object::checksum(bytes))
    }
}

/// The path of an object of `kind` of `cell` under checksum `sum`:
/// `<set>/<level>/<token>.<sum>.<kind>.m7z`.
pub fn path(kind: Kind, cell: Cell, sum: u64) -> String {
    format!("{}/{}/{}.{sum:016x}.{}.m7z", kind.set(), cell.level, cell.token(), kind.name())
}

/// An object's path read back: (kind, cell, checksum); None for anything else.
pub fn parse_path(rel: &str) -> Option<(Kind, Cell, u64)> {
    let mut it = rel.split('/');
    let (set, level, name) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() {
        return None;
    }
    let mut p = name.strip_suffix(".m7z")?.split('.');
    let (token, sum, kind) = (p.next()?, p.next()?, p.next()?);
    if p.next().is_some() || sum.len() != 16 {
        return None;
    }
    let kind = Kind::of_name(kind)?;
    let cell = Cell::from_token(token)?;
    let sum = u64::from_str_radix(sum, 16).ok()?;
    (kind.set() == set && level == cell.level.to_string()).then_some((kind, cell, sum))
}

// ---- Numbers -------------------------------------------------------------------------

/// A height as the scene file keeps it: whole centimetres above `H_BASE` ([`NONE_Q`]: none).
pub fn cm(v: f32) -> i32 {
    if v.is_nan() {
        NONE_Q
    } else {
        ((v as f64 - H_BASE) * 100.0).round() as i32
    }
}

/// The height of `q` centimetres, as the scene file reads it back (the same expression).
pub fn from_cm(q: i32) -> f32 {
    if q == NONE_Q {
        f32::NAN
    } else {
        (q as f64 / 100.0 + H_BASE) as f32
    }
}

/// A panorama height as the scene file keeps it: whole decimetres above `H_BASE`.
pub fn dm(v: f32) -> i32 {
    ((v as f64 - H_BASE) * 10.0).round() as i32
}

pub fn from_dm(q: i32) -> f32 {
    (q as f64 / 10.0 + H_BASE) as f32
}

/// A level or class kept as it is (water, cover).
pub fn whole(v: f32) -> i32 {
    if v.is_nan() {
        NONE_Q
    } else {
        v as i32
    }
}

pub fn from_whole(q: i32) -> f32 {
    if q == NONE_Q {
        f32::NAN
    } else {
        q as f32
    }
}

struct W(Vec<u8>);

impl W {
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: usize) {
        self.0.extend_from_slice(&(v as u32).to_le_bytes());
    }
    /// Values, with `diff` each less the one before it in its row of `row` (smooth heights
    /// become small numbers; integer adds read them back), zigzagged (small of either sign
    /// become small) and laid out as four byte planes (the high planes of small numbers are
    /// zeros, which compress to nothing). Measured against neighbour predictors and z-order
    /// in the design note ("How the ground is coded").
    fn values(&mut self, v: &[i32], row: usize, diff: bool) {
        self.0.push(diff as u8);
        let z: Vec<u32> = v
            .iter()
            .enumerate()
            .map(|(n, &x)| {
                let y = if diff && n % row.max(1) != 0 { x.wrapping_sub(v[n - 1]) } else { x };
                ((y << 1) ^ (y >> 31)) as u32
            })
            .collect();
        for plane in 0..4 {
            self.0.extend(z.iter().map(|x| (x >> (8 * plane)) as u8));
        }
    }
}

struct R<'a>(&'a [u8], usize);

impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.0.get(self.1..self.1.checked_add(n).ok_or("brick: bad length")?).ok_or("brick: a grid cut short")?;
        self.1 += n;
        Ok(s)
    }
    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    fn values(&mut self, n: usize, row: usize) -> Result<Vec<i32>, String> {
        let diff = self.take(1)?[0] != 0;
        let b = self.take(n.checked_mul(4).ok_or("brick: bad length")?)?;
        let mut out: Vec<i32> = (0..n)
            .map(|j| {
                let z = b[j] as u32 | (b[n + j] as u32) << 8 | (b[2 * n + j] as u32) << 16 | (b[3 * n + j] as u32) << 24;
                ((z >> 1) as i32) ^ -((z & 1) as i32)
            })
            .collect();
        if diff {
            for k in 1..out.len() {
                if k % row.max(1) != 0 {
                    out[k] = out[k].wrapping_add(out[k - 1]);
                }
            }
        }
        Ok(out)
    }
    fn end(&self) -> Result<(), String> {
        if self.1 == self.0.len() {
            Ok(())
        } else {
            Err("brick: bytes left after a grid".into())
        }
    }
}

/// The most nodes along a side of a grid's window that an object holds (`Crop`), and in
/// all: an area's 16 m far field and 60 m panorama up to about 64 km by 64 km of fine
/// ground, with the panorama's 32 km round it (an assumed bound on an area's size: the
/// coast road's is 30 km by 5 km). Larger numbers are damaged data.
pub const GRID_MAX_SIDE: usize = 1 << 13;
pub const GRID_MAX_NODES: usize = 1 << 24;
/// The same for a brick's 2 m lattice (`IntLattice`): its nodes along a side (131 km), and
/// its tiles or blocks in all (the blocks of a brick's cut are 32 m: 65 km by 65 km).
pub const LATTICE_MAX_SIDE: usize = 1 << 16;
pub const LATTICE_MAX_TILES: usize = 1 << 22;

/// A rectangle of a dense grid's nodes, `ni` by `nk` from its first node (`x0`, `z0`): the
/// window alone, not the grid it was taken from, so the same nodes give the same bytes
/// whichever area's grid held them (every area's grids lie on the frame's whole multiples
/// of `world::GRID_ANCHOR`). Sampled back on a grid of the window's nodes, it gives what the
/// grid gave wherever the cell is a power of two (2, 4, 16, 32 m) and the grid lies away
/// from the frame's centre, as an area's does (moving the origin by whole cells leaves
/// bilinear interpolation's numbers as they were: a point's distance from either origin
/// is then exact); the 60 m panorama's, and a grid's across the frame's centre, may
/// differ in the last bits.
#[derive(Clone, Debug, PartialEq)]
pub struct Crop {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub ni: usize,
    pub nk: usize,
    pub v: Vec<i32>,
}

impl Crop {
    /// The nodes of `d` within `b` grown by a cell and a half (the nodes
    /// `world::mask_dense` keeps), through `q`.
    pub fn of(d: &Dense, b: [f64; 4], q: impl Fn(f32) -> i32) -> Crop {
        let b = crate::world::grow(b, 1.5 * d.cell);
        let xs: Vec<usize> = (0..d.nx).filter(|&i| crate::world::inside(&[b[0], b[1], f64::NEG_INFINITY, f64::INFINITY], d.x0 + i as f64 * d.cell, 0.0)).collect();
        let zs: Vec<usize> = (0..d.nz).filter(|&k| crate::world::inside(&[f64::NEG_INFINITY, f64::INFINITY, b[2], b[3]], 0.0, d.z0 + k as f64 * d.cell)).collect();
        let (i0, ni) = (xs.first().copied().unwrap_or(0), xs.len());
        let (k0, nk) = (zs.first().copied().unwrap_or(0), zs.len());
        let (ni, nk) = if ni == 0 || nk == 0 { (0, 0) } else { (ni, nk) };
        let mut v = Vec::with_capacity(ni * nk);
        for k in k0..k0 + nk {
            for i in i0..i0 + ni {
                v.push(q(d.h[k * d.nx + i]));
            }
        }
        Crop { x0: d.x0 + i0 as f64 * d.cell, z0: d.z0 + k0 as f64 * d.cell, cell: d.cell, ni, nk, v }
    }

    /// Another crop of the same nodes, its values `f` of this one's and `o`'s.
    pub fn zip(&self, o: &Crop, f: impl Fn(i32, i32) -> i32) -> Result<Crop, String> {
        if (self.ni, self.nk) != (o.ni, o.nk) || [self.x0, self.z0, self.cell].map(f64::to_bits) != [o.x0, o.z0, o.cell].map(f64::to_bits) {
            return Err("brick: two grids of different nodes".into());
        }
        Ok(Crop { v: self.v.iter().zip(&o.v).map(|(&a, &b)| f(a, b)).collect(), ..self.clone() })
    }

    pub fn is_empty(&self) -> bool {
        self.ni == 0 || self.nk == 0
    }

    /// The window as a dense grid, through `q`.
    pub fn dense(&self, q: impl Fn(i32) -> f32) -> Dense {
        Dense { x0: self.x0, z0: self.z0, cell: self.cell, nx: self.ni, nz: self.nk, h: self.v.iter().map(|&v| q(v)).collect() }
    }

    /// Its nodes' first and last positions [x0, x1, z0, z1] (none when it holds none).
    fn span(&self) -> Option<[f64; 4]> {
        (!self.is_empty()).then(|| [self.x0, self.x0 + (self.ni - 1) as f64 * self.cell, self.z0, self.z0 + (self.nk - 1) as f64 * self.cell])
    }

    /// The value at node (i, k) of a grid of this one's cell starting at (x0, z0), if this
    /// window holds it.
    fn at(&self, x0: f64, z0: f64, i: usize, k: usize) -> Option<i32> {
        let (di, dk) = (((x0 - self.x0) / self.cell).round() as i64 + i as i64, ((z0 - self.z0) / self.cell).round() as i64 + k as i64);
        ((0..self.ni as i64).contains(&di) && (0..self.nk as i64).contains(&dk)).then(|| self.v[dk as usize * self.ni + di as usize])
    }

    pub fn to_bytes(&self, diff: bool) -> Vec<u8> {
        let mut w = W(Vec::new());
        for v in [self.x0, self.z0, self.cell] {
            w.f64(v);
        }
        for v in [self.ni, self.nk] {
            w.u32(v);
        }
        w.values(&self.v, self.ni, diff);
        w.0
    }

    pub fn from_bytes(b: &[u8]) -> Result<Crop, String> {
        let mut r = R(b, 0);
        let (x0, z0, cell) = (r.f64()?, r.f64()?, r.f64()?);
        let (ni, nk) = (r.u32()?, r.u32()?);
        // (an empty window, an area without water, has no cell)
        if ni > GRID_MAX_SIDE || nk > GRID_MAX_SIDE || ni * nk > GRID_MAX_NODES || (ni * nk > 0 && !(cell.is_finite() && cell > 0.0 && x0.is_finite() && z0.is_finite())) {
            return Err("brick: a grid's window larger than an area's".into());
        }
        let v = r.values(ni * nk, ni)?;
        r.end()?;
        Ok(Crop { x0, z0, cell, ni, nk, v })
    }
}

/// The span over the windows of `crops` that hold nodes, checked to be of one cell with
/// their nodes on the same places of the frame (`world::GRID_ANCHOR`): (x0, z0, cell, ni,
/// nk); none when none holds a node.
fn span_of<'a>(crops: impl IntoIterator<Item = &'a Crop>) -> Result<Option<(f64, f64, f64, usize, usize)>, String> {
    let mut b: Option<([f64; 4], &Crop)> = None;
    for c in crops {
        let Some(s) = c.span() else { continue };
        if let Some((_, first)) = b {
            let whole = |v: f64| (v / first.cell).fract() == 0.0;
            if c.cell.to_bits() != first.cell.to_bits() || !whole(c.x0 - first.x0) || !whole(c.z0 - first.z0) {
                return Err("brick: grids of two areas whose nodes do not meet".into());
            }
        }
        b = Some(match b {
            None => (s, c),
            Some((o, first)) => ([o[0].min(s[0]), o[1].max(s[1]), o[2].min(s[2]), o[3].max(s[3])], first),
        });
    }
    Ok(b.map(|(b, c)| (b[0], b[2], c.cell, ((b[1] - b[0]) / c.cell).round() as usize + 1, ((b[3] - b[2]) / c.cell).round() as usize + 1)))
}

/// Crops of one kind of grid put together through `q` on a grid spanning their nodes
/// (`span_of`), the later crop's value where two hold a node, NaN where none does. Empty
/// crops (an area without water) are left out; an empty grid when none holds a node; None
/// without crops.
pub fn put_together(crops: &[Crop], q: impl Fn(i32) -> f32) -> Result<Option<Dense>, String> {
    if crops.is_empty() {
        return Ok(None);
    }
    let Some((x0, z0, cell, nx, nz)) = span_of(crops)? else { return Ok(Some(Dense::default())) };
    let mut d = Dense { x0, z0, cell, nx, nz, h: vec![f32::NAN; nx * nz] };
    for c in crops.iter().filter(|c| !c.is_empty()) {
        let (di, dk) = (((c.x0 - x0) / cell).round() as usize, ((c.z0 - z0) / cell).round() as usize);
        for k in 0..c.nk {
            for i in 0..c.ni {
                d.h[(dk + k) * nx + di + i] = q(c.v[k * c.ni + i]);
            }
        }
    }
    Ok(Some(d))
}

/// Several areas' crops of one kind of grid in a coarse cell (`parts`: each area's fine
/// ground's box and its crop, in the order of the areas' names), joined on the span of their
/// windows: a node takes the value of the area whose box holds it, else of the area whose
/// box is nearest, of those whose window holds a value there (the first of them on a tie);
/// [`NONE_Q`] where none does. The grids of a set (a carving and its heights) are cut on the
/// same windows from far fields missing on the same nodes, so they choose alike; the result
/// does not depend on the order the areas were baked in.
pub fn join_areas(parts: &[([f64; 4], &Crop)]) -> Result<Crop, String> {
    let Some((x0, z0, cell, ni, nk)) = span_of(parts.iter().map(|p| p.1))? else { return Ok(parts.first().map_or_else(|| Crop { x0: 0.0, z0: 0.0, cell: 0.0, ni: 0, nk: 0, v: Vec::new() }, |p| p.1.clone())) };
    let off = |b: &[f64; 4], x: f64, z: f64| {
        let (dx, dz) = ((b[0] - x).max(x - b[1]).max(0.0), (b[2] - z).max(z - b[3]).max(0.0));
        dx * dx + dz * dz
    };
    let mut v = Vec::with_capacity(ni * nk);
    for k in 0..nk {
        for i in 0..ni {
            let (x, z) = (x0 + i as f64 * cell, z0 + k as f64 * cell);
            let mut best: Option<(f64, i32)> = None;
            for (own, c) in parts {
                if let Some(q) = c.at(x0, z0, i, k).filter(|&q| q != NONE_Q) {
                    let d = off(own, x, z);
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, q));
                    }
                }
            }
            v.push(best.map_or(NONE_Q, |b| b.1));
        }
    }
    Ok(Crop { x0, z0, cell, ni, nk, v })
}

/// An area's crop (`old`) with a region of it baked again (`new`): on the span of both
/// windows, a node inside box `region` [x0, x1, z0, z1] takes the new value, elsewhere the
/// old one (each the other's where it has none).
pub fn overlay(old: &Crop, new: &Crop, region: [f64; 4]) -> Result<Crop, String> {
    let Some((x0, z0, cell, ni, nk)) = span_of([old, new])? else { return Ok(new.clone()) };
    let mut v = Vec::with_capacity(ni * nk);
    for k in 0..nk {
        for i in 0..ni {
            let (x, z) = (x0 + i as f64 * cell, z0 + k as f64 * cell);
            let (o, n) = (old.at(x0, z0, i, k).filter(|&q| q != NONE_Q), new.at(x0, z0, i, k).filter(|&q| q != NONE_Q));
            let q = if crate::world::inside(&region, x, z) { n.or(o) } else { o.or(n) };
            v.push(q.unwrap_or(NONE_Q));
        }
    }
    Ok(Crop { x0, z0, cell, ni, nk, v })
}

/// One area's part of a coarse object: the area's name, its fine ground's box, and the
/// object's sections as that area's bake made them (none when it is the object's only area:
/// the object's own sections are then its). A bake of an area replaces its own part and
/// joins the object's sections from the parts (`join_areas`), so an area baked again leaves
/// nothing of its older bake, and the areas' order does not count.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub area: String,
    pub own: [f64; 4],
    pub sections: Vec<([u8; 4], Vec<u8>)>,
}

impl Source {
    pub fn list_bytes(list: &[Source]) -> Vec<u8> {
        let mut w = W(Vec::new());
        w.u32(list.len());
        for s in list {
            w.u32(s.area.len());
            w.0.extend_from_slice(s.area.as_bytes());
            for v in s.own {
                w.f64(v);
            }
            w.u32(s.sections.len());
            for (tag, b) in &s.sections {
                w.0.extend_from_slice(tag);
                w.u32(b.len());
                w.0.extend_from_slice(b);
            }
        }
        w.0
    }

    pub fn list_of(b: &[u8]) -> Result<Vec<Source>, String> {
        let mut r = R(b, 0);
        let n = r.u32()?;
        let mut out = Vec::new();
        for _ in 0..n {
            let len = r.u32()?;
            let area = String::from_utf8(r.take(len)?.to_vec()).map_err(|_| "brick: an area's name not in UTF-8")?;
            let own = [r.f64()?, r.f64()?, r.f64()?, r.f64()?];
            let ns = r.u32()?;
            let mut sections = Vec::new();
            for _ in 0..ns {
                let tag: [u8; 4] = r.take(4)?.try_into().unwrap();
                let len = r.u32()?;
                sections.push((tag, r.take(len)?.to_vec()));
            }
            out.push(Source { area, own, sections });
        }
        r.end()?;
        Ok(out)
    }
}

/// A sparse lattice's nodes as whole numbers: its geometry (x0, z0, cell, nx, nz, tile)
/// and its present tiles, sorted by (tile z, tile x).
#[derive(Clone, Debug, PartialEq)]
pub struct IntLattice {
    pub geometry: (f64, f64, f64, usize, usize, usize),
    /// (tile x, tile z, `tile`² values row by row).
    pub tiles: Vec<(usize, usize, Vec<i32>)>,
}

impl IntLattice {
    pub fn of(l: &Lattice, q: impl Fn(f32) -> i32) -> IntLattice {
        let mut t: Vec<(usize, usize)> = l.tiles().collect();
        t.sort_by_key(|&(i, k)| (k, i));
        IntLattice { geometry: (l.x0, l.z0, l.cell, l.nx, l.nz, l.tile), tiles: t.into_iter().map(|(ti, tk)| (ti, tk, l.tile_values(ti, tk).unwrap().iter().map(|&v| q(v)).collect())).collect() }
    }

    /// The lattice, its values `q` of these.
    pub fn lattice(&self, q: impl Fn(i32) -> f32) -> Lattice {
        let (x0, z0, cell, nx, nz, tile) = self.geometry;
        let mut l = Lattice::new(x0, z0, cell, nx, nz, tile);
        for (ti, tk, v) in &self.tiles {
            l.add_tile(*ti, *tk);
            for (o, &x) in l.tile_values_mut(*ti, *tk).unwrap().iter_mut().zip(v) {
                *o = q(x);
            }
        }
        l
    }

    pub fn same_nodes(&self, o: &IntLattice) -> bool {
        let g = |x: &IntLattice| (x.geometry.0.to_bits(), x.geometry.1.to_bits(), x.geometry.2.to_bits(), x.geometry.3, x.geometry.4, x.geometry.5);
        g(self) == g(o) && self.tiles.len() == o.tiles.len() && self.tiles.iter().zip(&o.tiles).all(|(a, b)| (a.0, a.1) == (b.0, b.1))
    }

    pub fn to_bytes(&self, diff: bool) -> Vec<u8> {
        let (x0, z0, cell, nx, nz, tile) = self.geometry;
        let mut w = W(Vec::new());
        for v in [x0, z0, cell] {
            w.f64(v);
        }
        for v in [nx, nz, tile, self.tiles.len()] {
            w.u32(v);
        }
        for (ti, tk, v) in &self.tiles {
            w.u32(*ti);
            w.u32(*tk);
            w.values(v, tile, diff);
        }
        w.0
    }

    pub fn from_bytes(b: &[u8]) -> Result<IntLattice, String> {
        let mut r = R(b, 0);
        let (x0, z0, cell) = (r.f64()?, r.f64()?, r.f64()?);
        let (nx, nz, tile, n) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        if !(2..=4096).contains(&tile) || !(cell.is_finite() && cell > 0.0) || nx > LATTICE_MAX_SIDE || nz > LATTICE_MAX_SIDE {
            return Err("brick: bad lattice".into());
        }
        let (tx, tz) = (nx.div_ceil(tile), nz.div_ceil(tile));
        if tx * tz > LATTICE_MAX_TILES || n > tx * tz {
            return Err("brick: a lattice larger than an area's".into());
        }
        let mut tiles = Vec::with_capacity(n);
        for _ in 0..n {
            let (ti, tk) = (r.u32()?, r.u32()?);
            if ti >= tx || tk >= tz {
                return Err("brick: a lattice tile outside it".into());
            }
            tiles.push((ti, tk, r.values(tile * tile, tile)?));
        }
        r.end()?;
        Ok(IntLattice { geometry: (x0, z0, cell, nx, nz, tile), tiles })
    }
}

/// Nodes whose final value is given whole, not as measured plus carving (where one of the
/// two has no value): (i, k, value).
pub type Overrides = Vec<(u32, u32, i32)>;

/// The ground as heights plus carving: the measured lattice `mes` (whole centimetres) and
/// the carving that turns it into the final one `fin` (the same nodes), with the nodes a
/// difference cannot say.
pub fn split_ground(fin: &Lattice, mes: &Lattice) -> Result<(IntLattice, IntLattice, Overrides), String> {
    let (f, m) = (IntLattice::of(fin, cm), IntLattice::of(mes, cm));
    if !f.same_nodes(&m) {
        return Err("the measured ground is not on the final ground's nodes".into());
    }
    let tile = f.geometry.5;
    let mut over = Vec::new();
    let tiles = f
        .tiles
        .iter()
        .zip(&m.tiles)
        .map(|(a, b)| {
            let v = b.2.iter().zip(&a.2).enumerate().map(|(n, (&mv, &fv))| {
                if mv == NONE_Q || fv == NONE_Q {
                    if mv != fv {
                        over.push(((a.0 * tile + n % tile) as u32, (a.1 * tile + n / tile) as u32, fv));
                    }
                    0
                } else {
                    fv.wrapping_sub(mv)
                }
            });
            (a.0, a.1, v.collect())
        })
        .collect();
    Ok((m, IntLattice { geometry: f.geometry, tiles }, over))
}

/// The final ground from the measured lattice and its carving (`split_ground`).
pub fn join_ground(mes: &IntLattice, carve: &IntLattice, over: &Overrides) -> Result<Lattice, String> {
    if !carve.same_nodes(mes) {
        return Err("the carving is not on the heights' nodes".into());
    }
    let fin = IntLattice { geometry: mes.geometry, tiles: mes.tiles.iter().zip(&carve.tiles).map(|(m, c)| (m.0, m.1, m.2.iter().zip(&c.2).map(|(&a, &d)| if a == NONE_Q { a } else { a.wrapping_add(d) }).collect())).collect() };
    let mut l = fin.lattice(from_cm);
    for &(i, k, v) in over {
        l.set(i as usize, k as usize, from_cm(v));
    }
    Ok(l)
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn read_varint(b: &[u8], at: &mut usize) -> Result<u64, String> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*at).ok_or("brick: carving cut short")?;
        *at += 1;
        v |= ((x & 0x7f) as u64) << shift;
        if x < 0x80 {
            return Ok(v);
        }
    }
    Err("brick: bad number in the carving".into())
}

/// The carving as zero runs (it is zero away from the roads: 0.5 % of the coast road's
/// nodes are carved): over its nodes in order (tiles as listed, each row by row), the
/// number of zeros before each carved node, then its value zigzagged, both as varints;
/// the zeros at the end last. Its nodes are the heights' (`same_nodes`).
pub fn carve_runs(c: &IntLattice) -> Vec<u8> {
    let mut out = Vec::new();
    let mut zeros = 0u64;
    for v in c.tiles.iter().flat_map(|t| t.2.iter()) {
        if *v == 0 {
            zeros += 1;
        } else {
            varint(&mut out, zeros);
            varint(&mut out, ((v << 1) ^ (v >> 31)) as u32 as u64);
            zeros = 0;
        }
    }
    varint(&mut out, zeros);
    out
}

/// The carving back from its runs, on the nodes of `like` (the heights).
pub fn carve_of_runs(b: &[u8], like: &IntLattice) -> Result<IntLattice, String> {
    let n: usize = like.tiles.iter().map(|t| t.2.len()).sum();
    let mut flat = Vec::with_capacity(n);
    let mut at = 0;
    loop {
        let zeros = usize::try_from(read_varint(b, &mut at)?).ok().and_then(|z| flat.len().checked_add(z)).filter(|&e| e <= n).ok_or("brick: carving longer than its ground")? - flat.len();
        flat.resize(flat.len() + zeros, 0i32);
        if at == b.len() {
            break;
        }
        let z = read_varint(b, &mut at)? as u32;
        flat.push(((z >> 1) as i32) ^ -((z & 1) as i32));
    }
    if flat.len() != n {
        return Err("brick: carving shorter than its ground".into());
    }
    let mut it = flat.into_iter();
    Ok(IntLattice { geometry: like.geometry, tiles: like.tiles.iter().map(|t| (t.0, t.1, it.by_ref().take(t.2.len()).collect())).collect() })
}

pub fn overrides_bytes(o: &Overrides) -> Vec<u8> {
    let mut b = Vec::with_capacity(4 + 12 * o.len());
    b.extend_from_slice(&(o.len() as u32).to_le_bytes());
    for &(i, k, v) in o {
        b.extend_from_slice(&i.to_le_bytes());
        b.extend_from_slice(&k.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

pub fn overrides_of(b: &[u8]) -> Result<Overrides, String> {
    let mut r = R(b, 0);
    let n = r.u32()?;
    let mut o = Vec::with_capacity(n.min(1 << 20));
    for _ in 0..n {
        o.push((r.u32()? as u32, r.u32()? as u32, r.u32()? as u32 as i32));
    }
    r.end()?;
    Ok(o)
}

/// A coarse dense grid as heights plus carving round box `b`: (the carving, final less
/// measured, and the measured), in units of `q`.
pub fn split_dense(fin: &Dense, mes: &Dense, b: [f64; 4], q: fn(f32) -> i32) -> Result<(Crop, Crop), String> {
    let (cf, m) = (Crop::of(fin, b, q), Crop::of(mes, b, q));
    Ok((cf.zip(&m, |f, m| if f == NONE_Q || m == NONE_Q { f } else { f.wrapping_sub(m) })?, m))
}

// ---- Lists ---------------------------------------------------------------------------

const LIST_MAGIC: &[u8; 8] = b"M7BLIST\0";
const INDEX_MAGIC: &[u8; 8] = b"M7BINDX\0";
/// The index's name under the format's folder.
pub const INDEX: &str = "index.m7i";
/// The level of the cells that have a list (about 300 km, the frames' cells).
pub const LIST_LEVEL: u8 = crate::geo::FRAME_LEVEL;

/// A row of a list: an object (its cell's number, its kind, its checksum).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row {
    pub id: u64,
    pub kind: Kind,
    pub sum: u64,
}

impl Row {
    pub fn cell(&self) -> Cell {
        Cell::from_id(self.id).expect("a list's rows are cells")
    }
    pub fn path(&self) -> String {
        path(self.kind, self.cell(), self.sum)
    }
}

/// The first and last leaf numbers under a cell: every cell inside it has its number in
/// this range, every other cell outside it (S2's `range_min`, `range_max`).
pub fn id_range(c: Cell) -> (u64, u64) {
    let id = c.id();
    let lsb = id & id.wrapping_neg();
    (id - (lsb - 1), id + (lsb - 1))
}

/// The objects under one level-5 cell, sorted by (cell number, kind).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub rows: Vec<Row>,
}

impl List {
    /// The path of `c`'s list (a level-5 cell).
    pub fn path(c: Cell) -> String {
        format!("{OSM}/{}/{}.list", c.level, c.token())
    }

    pub fn of(mut rows: Vec<Row>) -> List {
        rows.sort();
        rows.dedup_by_key(|r| (r.id, r.kind));
        List { rows }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = LIST_MAGIC.to_vec();
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&(self.rows.len() as u32).to_le_bytes());
        for r in &self.rows {
            b.extend_from_slice(&r.id.to_le_bytes());
            b.push(r.kind.code());
            b.extend_from_slice(&r.sum.to_le_bytes());
        }
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<List, String> {
        if b.len() < 16 || &b[..8] != LIST_MAGIC || u32::from_le_bytes(b[8..12].try_into().unwrap()) != 1 {
            return Err("not a 7m brick list".into());
        }
        let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
        if b.len() != 16 + 17 * n {
            return Err("brick list: cut short or too long".into());
        }
        let mut rows = Vec::with_capacity(n);
        for k in 0..n {
            let r = &b[16 + 17 * k..16 + 17 * (k + 1)];
            let id = u64::from_le_bytes(r[..8].try_into().unwrap());
            Cell::from_id(id).ok_or("brick list: a row of no cell")?;
            rows.push(Row { id, kind: Kind::of(r[8]).ok_or(format!("brick list: unknown kind {}", r[8]))?, sum: u64::from_le_bytes(r[9..17].try_into().unwrap()) });
        }
        if rows.windows(2).any(|w| (w[0].id, w[0].kind) >= (w[1].id, w[1].kind)) {
            return Err("brick list: rows out of order".into());
        }
        Ok(List { rows })
    }

    /// The rows of `c`'s section (every object in cell `c` or below it), and the rest: one
    /// unbroken run of the table and what is round it.
    pub fn split(&self, c: Cell) -> (List, List) {
        let (lo, hi) = id_range(c);
        let a = self.rows.partition_point(|r| r.id < lo);
        let b = self.rows.partition_point(|r| r.id <= hi);
        let mut rest = self.rows[..a].to_vec();
        rest.extend_from_slice(&self.rows[b..]);
        (List { rows: self.rows[a..b].to_vec() }, List { rows: rest })
    }

    /// Two sorted tables as one: where both have a row of the same cell and kind, `newer`'s.
    pub fn merge(&self, newer: &List) -> List {
        let mut out = Vec::with_capacity(self.rows.len() + newer.rows.len());
        let (mut a, mut b) = (self.rows.iter().peekable(), newer.rows.iter().peekable());
        loop {
            match (a.peek(), b.peek()) {
                (Some(x), Some(y)) => match (x.id, x.kind).cmp(&(y.id, y.kind)) {
                    std::cmp::Ordering::Less => out.push(*a.next().unwrap()),
                    std::cmp::Ordering::Greater => out.push(*b.next().unwrap()),
                    std::cmp::Ordering::Equal => {
                        a.next();
                        out.push(*b.next().unwrap());
                    }
                },
                (Some(_), None) => out.push(*a.next().unwrap()),
                (None, Some(_)) => out.push(*b.next().unwrap()),
                (None, None) => break,
            }
        }
        List { rows: out }
    }
}

/// The index: the level-5 cells that have a list, sorted.
pub fn index_bytes(cells: &[Cell]) -> Vec<u8> {
    let mut ids: Vec<u64> = cells.iter().map(|c| c.id()).collect();
    ids.sort();
    ids.dedup();
    let mut b = INDEX_MAGIC.to_vec();
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&(ids.len() as u32).to_le_bytes());
    for id in ids {
        b.extend_from_slice(&id.to_le_bytes());
    }
    b
}

pub fn index_of(b: &[u8]) -> Result<Vec<Cell>, String> {
    if b.len() < 16 || &b[..8] != INDEX_MAGIC || u32::from_le_bytes(b[8..12].try_into().unwrap()) != 1 {
        return Err("not a 7m brick index".into());
    }
    let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    if b.len() != 16 + 8 * n {
        return Err("brick index: cut short or too long".into());
    }
    b[16..].chunks_exact(8).map(|c| Cell::from_id(u64::from_le_bytes(c.try_into().unwrap())).ok_or("brick index: not a cell".to_string())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_round_trip_and_refuse_damage() {
        let c = Cell { face: 2, level: 13, i: 147, j: 3097 };
        let mut o = Object::new(Kind::Brick, c);
        o.put(b"SCEN", (0..5000u32).flat_map(|v| (v % 97).to_le_bytes()).collect());
        o.put(b"KIDS", vec![1, 2, 3]);
        let b = o.to_bytes();
        assert!(b.len() < 5000 * 4 / 2, "{}", b.len());
        let back = Object::from_bytes(&b).unwrap();
        assert_eq!(back, o);
        assert_eq!(back.to_bytes(), b);
        let p = o.path(&b);
        assert_eq!(parse_path(&p), Some((Kind::Brick, c, Object::checksum(&b))));
        assert!(p.starts_with("osm/13/"));
        assert_eq!(parse_path(&path(Kind::Heights, c, 7)).map(|x| x.0), Some(Kind::Heights));
        assert!(parse_path("open/13/47821724.0000000000000007.brick.m7z").is_none());
        assert!(Object::from_bytes(&b[..b.len() - 3]).is_err());
        let mut bad = b.clone();
        let n = bad.len();
        bad[n - 10] ^= 0x40;
        assert!(Object::from_bytes(&bad).is_err());
    }

    #[test]
    fn heights_keep_their_centimetres() {
        for v in [-49.99f32, 0.0, 12.34, 605.27, 1802.55, 3311.03] {
            let q = from_cm(cm(v));
            assert_eq!(from_cm(cm(q)).to_bits(), q.to_bits());
            assert_eq!(cm(q), cm(v));
            let p = from_dm(dm(v));
            assert_eq!(from_dm(dm(p)).to_bits(), p.to_bits());
        }
        assert!(from_cm(cm(f32::NAN)).is_nan());
    }

    #[test]
    fn a_crop_is_what_the_mask_keeps() {
        let h: Vec<f32> = (0..40 * 30).map(|n| ((n * 37) % 211) as f32).collect();
        // (a grid away from the frame's centre, as an area's is)
        let d = Dense { x0: -70_016.0, z0: 40.0, cell: 16.0, nx: 40, nz: 30, h };
        let b = [-69_910.0, -69_720.0, 100.0, 300.0];
        let c = Crop::of(&d, b, whole);
        let back = Crop::from_bytes(&c.to_bytes(true)).unwrap();
        assert_eq!(back, c);
        // (the window's nodes are the mask's, and sample as the grid does)
        let m = crate::world::mask_dense(&d, b);
        let e = c.dense(from_whole);
        for k in 0..e.nz {
            for i in 0..e.nx {
                let (x, z) = (e.x0 + i as f64 * e.cell, e.z0 + k as f64 * e.cell);
                assert_eq!(e.h[k * e.nx + i].to_bits(), (m.sample(x, z) as f32).to_bits(), "({x}, {z})");
                // (inside the window's cells; past its last node the window keeps its edge)
                if i + 1 < e.nx && k + 1 < e.nz {
                    assert_eq!(e.sample(x + 3.7, z + 5.1).to_bits(), m.sample(x + 3.7, z + 5.1).to_bits(), "({x}, {z}) + (3.7, 5.1)");
                }
            }
        }
        assert_eq!(m.h.iter().filter(|v| **v != 0.0).count(), e.h.iter().filter(|v| **v != 0.0).count());
    }

    #[test]
    fn crops_of_two_areas_go_together_and_an_empty_one_is_left_out() {
        let d = |x0: f64, v: f32| Dense { x0, z0: 0.0, cell: 16.0, nx: 10, nz: 10, h: vec![v; 100] };
        let (a, b) = (Crop::of(&d(0.0, 10.0), [0.0, 144.0, 0.0, 144.0], cm), Crop::of(&d(256.0, 20.0), [256.0, 400.0, 0.0, 144.0], cm));
        let none = Crop::of(&Dense::default(), [0.0, 1.0, 0.0, 1.0], cm);
        assert!(none.is_empty());
        let t = put_together(&[a.clone(), none.clone(), b.clone()], from_cm).unwrap().unwrap();
        assert_eq!((t.x0, t.nx), (0.0, 26));
        assert_eq!(t.sample(16.0, 16.0), from_cm(cm(10.0)) as f64);
        assert_eq!(t.sample(320.0, 16.0), from_cm(cm(20.0)) as f64);
        assert!(t.sample(200.0, 16.0).is_nan(), "between the two: nothing");
        assert_eq!(put_together(&[none.clone()], from_cm).unwrap().unwrap(), Dense::default());
        // (off the nodes of the other: refused)
        assert!(put_together(&[a.clone(), Crop::of(&d(8.0, 1.0), [8.0, 100.0, 0.0, 100.0], cm)], from_cm).is_err());
        // joined: each node the area's whose ground holds it, else the nearest's, in
        // either order
        let one = Crop::of(&d(0.0, 10.0), [0.0, 144.0, 0.0, 144.0], cm);
        let two = Crop::of(&d(64.0, 30.0), [64.0, 208.0, 0.0, 144.0], cm);
        let (b1, b2) = ([0.0, 90.0, 0.0, 144.0], [128.0, 208.0, 0.0, 144.0]);
        let j = join_areas(&[(b1, &one), (b2, &two)]).unwrap();
        let t = j.dense(from_cm);
        assert_eq!(t.sample(32.0, 16.0), from_cm(cm(10.0)) as f64, "the first's ground");
        assert_eq!(t.sample(96.0, 16.0), from_cm(cm(10.0)) as f64, "nearer the first's ground");
        assert_eq!(t.sample(112.0, 16.0), from_cm(cm(30.0)) as f64, "nearer the second's ground");
        assert_eq!(t.sample(160.0, 16.0), from_cm(cm(30.0)) as f64, "the second's ground");
        assert_eq!(t.sample(224.0, 16.0), from_cm(cm(30.0)) as f64, "the second's window alone");
        assert_eq!(join_areas(&[(b2, &two), (b1, &one)]).unwrap(), j, "the same in the other order");
        // (a nearer area without a value at a node: the next nearest's)
        let mut gap = one.clone();
        gap.v[5] = NONE_Q;
        let t = join_areas(&[(b1, &gap), (b2, &two)]).unwrap().dense(from_cm);
        assert_eq!(t.sample(80.0, 0.0), from_cm(cm(30.0)) as f64, "the farther area's value where the nearer has none");
        assert_eq!(t.sample(32.0, 0.0), from_cm(cm(10.0)) as f64);
        // (a region baked again: its values inside its box, the area's elsewhere)
        let o = overlay(&one, &Crop::of(&d(0.0, 40.0), [0.0, 144.0, 0.0, 144.0], cm), [40.0, 90.0, 0.0, 144.0]).unwrap().dense(from_cm);
        assert_eq!((o.sample(32.0, 16.0), o.sample(64.0, 16.0), o.sample(112.0, 16.0)), (from_cm(cm(10.0)) as f64, from_cm(cm(40.0)) as f64, from_cm(cm(10.0)) as f64));
        let list = vec![Source { area: "a".into(), own: b1, sections: vec![(*b"FCRV", one.to_bytes(false))] }, Source { area: "b".into(), own: b2, sections: Vec::new() }];
        assert_eq!(Source::list_of(&Source::list_bytes(&list)).unwrap(), list);
    }

    #[test]
    fn heights_and_carving_add_up_to_the_ground() {
        let h = |i: usize, k: usize| from_cm(1000 + ((k * 64 + i) as i32 * 13) % 900);
        let mut fin = Lattice::new(0.0, 0.0, 2.0, 64, 48, 16);
        let mut mes = Lattice::new(0.0, 0.0, 2.0, 64, 48, 16);
        for (ti, tk) in [(0, 0), (2, 1), (3, 2)] {
            fin.add_tile(ti, tk);
            mes.add_tile(ti, tk);
        }
        for k in 0..48 {
            for i in 0..64 {
                mes.set(i, k, h(i, k));
                let carved = if i % 7 == 0 { from_cm(cm(h(i, k)) - 250) } else { h(i, k) };
                fin.set(i, k, if (i, k) == (5, 5) { f32::NAN } else { carved });
            }
        }
        mes.set(50, 40, f32::NAN);
        let (m, c, over) = split_ground(&fin, &mes).unwrap();
        assert_eq!(over.len(), 2);
        let m2 = IntLattice::from_bytes(&m.to_bytes(true)).unwrap();
        let c2 = IntLattice::from_bytes(&c.to_bytes(false)).unwrap();
        let o2 = overrides_of(&overrides_bytes(&over)).unwrap();
        assert_eq!(join_ground(&m2, &c2, &o2).unwrap(), fin);
        // Dense grids likewise.
        let df = Dense { x0: 0.0, z0: 0.0, cell: 16.0, nx: 20, nz: 10, h: (0..200).map(|n| from_cm(5000 + n * 7 - if n % 5 == 0 { 300 } else { 0 })).collect() };
        let dm_ = Dense { h: (0..200).map(|n| from_cm(5000 + n * 7)).collect(), ..df.clone() };
        let (carve, meas) = split_dense(&df, &dm_, [0.0, 400.0, 0.0, 400.0], cm).unwrap();
        let back = meas.zip(&carve, |a, d| a.wrapping_add(d)).unwrap();
        assert_eq!(back.dense(from_cm), df);
    }

    #[test]
    fn lists_split_into_sections_and_merge_back() {
        let top = Cell::of_latlon(37.98, 14.23, LIST_LEVEL);
        // every level-13 cell of two level-9 cells, a brick and its heights each, and a
        // coarse object per level-11 cell
        let nines: Vec<Cell> = top.children(4).skip(100).take(2).collect();
        let mut rows = Vec::new();
        for (n, c9) in nines.iter().enumerate() {
            for c in c9.children(4) {
                rows.push(Row { id: c.id(), kind: Kind::Brick, sum: n as u64 + 1 });
                rows.push(Row { id: c.id(), kind: Kind::Heights, sum: 7 });
            }
            for c in c9.children(2) {
                rows.push(Row { id: c.id(), kind: Kind::Coarse, sum: 9 });
            }
        }
        rows.reverse();
        let list = List::of(rows);
        assert_eq!(List::from_bytes(&list.to_bytes()).unwrap(), list);
        // a section is one run of rows, and only its own
        let (a, rest) = list.split(nines[0]);
        assert_eq!(a.rows.len(), 2 * 256 + 16);
        assert!(a.rows.iter().all(|r| nines[0].contains(r.cell())));
        assert!(rest.rows.iter().all(|r| !nines[0].contains(r.cell())));
        assert_eq!(rest.merge(&a), list);
        assert_eq!(a.merge(&rest), list);
        // the newer bake's row wins, the rows it does not make stay
        let mut newer = a.clone();
        newer.rows[0].sum = 42;
        newer.rows.pop();
        let m = list.merge(&newer);
        assert_eq!(m.rows.len(), list.rows.len());
        assert_eq!(m.rows.iter().find(|r| (r.id, r.kind) == (newer.rows[0].id, newer.rows[0].kind)).unwrap().sum, 42);
        // damage is refused
        let mut b = list.to_bytes();
        b.truncate(b.len() - 1);
        assert!(List::from_bytes(&b).is_err());
        assert_eq!(index_of(&index_bytes(&[top, top])).unwrap(), vec![top]);
    }

    #[test]
    fn carving_runs_read_back() {
        let like = IntLattice { geometry: (0.0, 0.0, 2.0, 32, 32, 16), tiles: vec![(0, 0, vec![5; 256]), (1, 1, vec![7; 256])] };
        let mut c = like.clone();
        for t in &mut c.tiles {
            t.2.iter_mut().for_each(|v| *v = 0);
        }
        c.tiles[0].2[3] = -40;
        c.tiles[1].2[0] = 1189;
        c.tiles[1].2[255] = i32::MIN + 1;
        let b = carve_runs(&c);
        assert!(b.len() < 20, "{}", b.len());
        assert_eq!(carve_of_runs(&b, &like).unwrap(), c);
        assert!(carve_of_runs(&b[..b.len() - 1], &like).is_err());
    }
}
