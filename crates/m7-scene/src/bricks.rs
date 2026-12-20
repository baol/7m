//! The world scene's bricks, format v11 (docs/superpowers/specs/2026-12-20-scene-bricks-v11.md):
//! the scene's own data cut to S2 cells, in two sets of files, one per licence, each object
//! compressed with zstd. This module holds the parts that do not depend on the frame the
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
//!   checksum, in its name), then the payload as one zstd frame (`ruzstd`'s encoder, about
//!   zstd's level 1, the same bytes on every machine). The payload is a list of sections,
//!   each a 4-byte tag, a `u64` length and its bytes. Named
//!   `<set>/<level>/<token>.<checksum>.<kind>.m7z` under `v11/`.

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A scene brick's map data and its carving (`osm/13`).
    Brick,
    /// The ground as measured, of a brick or a coarse cell (`open/`).
    Heights,
    /// A coarse cell's map data and carving (`osm/11`, `osm/9`).
    Coarse,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Brick, Kind::Heights, Kind::Coarse];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Brick => "brick",
            Kind::Heights => "heights",
            Kind::Coarse => "coarse",
        }
    }
    /// The set (folder, licence) an object of this kind is in.
    pub fn set(self) -> &'static str {
        match self {
            Kind::Heights => OPEN,
            _ => OSM,
        }
    }
    fn code(self) -> u8 {
        match self {
            Kind::Brick => 1,
            Kind::Heights => 2,
            Kind::Coarse => 3,
        }
    }
    fn of(code: u8) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.code() == code)
    }
    pub fn of_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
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

    fn payload(&self) -> Vec<u8> {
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
        b.extend_from_slice(&ruzstd::encoding::compress_to_vec(p.as_slice(), ruzstd::encoding::CompressionLevel::Fastest));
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
        let mut p = Vec::with_capacity(n);
        let mut dec = ruzstd::decoding::StreamingDecoder::new(&b[HEADER..]).map_err(|e| format!("brick: {e}"))?;
        std::io::Read::read_to_end(&mut dec, &mut p).map_err(|e| format!("brick: {e}"))?;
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
    /// become small numbers, which compress well).
    fn values(&mut self, v: &[i32], row: usize, diff: bool) {
        self.0.push(diff as u8);
        for (n, &x) in v.iter().enumerate() {
            let y = if diff && n % row.max(1) != 0 { x.wrapping_sub(v[n - 1]) } else { x };
            self.0.extend_from_slice(&y.to_le_bytes());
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
        let mut out: Vec<i32> = b.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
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

/// A rectangle of a dense grid's nodes, in the grid's own geometry (`x0`, `z0`, `cell`, `nx`
/// by `nz` nodes): a reader puts it back in place, so it samples as the grid did (a moved
/// origin would change bilinear interpolation in the last bits).
#[derive(Clone, Debug, PartialEq)]
pub struct Crop {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub nx: usize,
    pub nz: usize,
    pub i0: usize,
    pub k0: usize,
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
        let mut v = Vec::with_capacity(ni * nk);
        for k in k0..k0 + nk {
            for i in i0..i0 + ni {
                v.push(q(d.h[k * d.nx + i]));
            }
        }
        Crop { x0: d.x0, z0: d.z0, cell: d.cell, nx: d.nx, nz: d.nz, i0, k0, ni, nk, v }
    }

    /// Another crop of the same nodes, its values `f` of this one's and `o`'s.
    pub fn zip(&self, o: &Crop, f: impl Fn(i32, i32) -> i32) -> Result<Crop, String> {
        if (self.nx, self.nz, self.i0, self.k0, self.ni, self.nk) != (o.nx, o.nz, o.i0, o.k0, o.ni, o.nk) || [self.x0, self.z0, self.cell].map(f64::to_bits) != [o.x0, o.z0, o.cell].map(f64::to_bits) {
            return Err("brick: two grids of different nodes".into());
        }
        Ok(Crop { v: self.v.iter().zip(&o.v).map(|(&a, &b)| f(a, b)).collect(), ..self.clone() })
    }

    /// A dense grid of the crop's geometry holding nothing (zeros).
    pub fn empty_dense(&self) -> Dense {
        Dense { x0: self.x0, z0: self.z0, cell: self.cell, nx: self.nx, nz: self.nz, h: vec![0.0; self.nx * self.nz] }
    }

    /// Put the crop's nodes into `d` (of its geometry) through `q`.
    pub fn paste(&self, d: &mut Dense, q: impl Fn(i32) -> f32) -> Result<(), String> {
        if (d.nx, d.nz) != (self.nx, self.nz) || [d.x0, d.z0, d.cell].map(f64::to_bits) != [self.x0, self.z0, self.cell].map(f64::to_bits) {
            return Err("brick: a grid of another geometry".into());
        }
        for k in 0..self.nk {
            for i in 0..self.ni {
                d.h[(self.k0 + k) * self.nx + self.i0 + i] = q(self.v[k * self.ni + i]);
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self, diff: bool) -> Vec<u8> {
        let mut w = W(Vec::new());
        for v in [self.x0, self.z0, self.cell] {
            w.f64(v);
        }
        for v in [self.nx, self.nz, self.i0, self.k0, self.ni, self.nk] {
            w.u32(v);
        }
        w.values(&self.v, self.ni, diff);
        w.0
    }

    pub fn from_bytes(b: &[u8]) -> Result<Crop, String> {
        let mut r = R(b, 0);
        let (x0, z0, cell) = (r.f64()?, r.f64()?, r.f64()?);
        let (nx, nz, i0, k0, ni, nk) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        if i0 + ni > nx || k0 + nk > nz || nx.saturating_mul(nz) > 1 << 28 {
            return Err("brick: a grid's crop outside it".into());
        }
        let v = r.values(ni * nk, ni)?;
        r.end()?;
        Ok(Crop { x0, z0, cell, nx, nz, i0, k0, ni, nk, v })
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
        if !(2..=4096).contains(&tile) || n > 1 << 20 {
            return Err("brick: bad lattice".into());
        }
        let (tx, tz) = (nx.div_ceil(tile), nz.div_ceil(tile));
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
        let d = Dense { x0: -96.0, z0: 40.0, cell: 16.0, nx: 40, nz: 30, h };
        let b = [10.0, 200.0, 100.0, 300.0];
        let c = Crop::of(&d, b, whole);
        let back = Crop::from_bytes(&c.to_bytes(true)).unwrap();
        assert_eq!(back, c);
        let mut e = c.empty_dense();
        c.paste(&mut e, from_whole).unwrap();
        assert_eq!(e, crate::world::mask_dense(&d, b));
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
        let mut e = back.empty_dense();
        back.paste(&mut e, from_cm).unwrap();
        assert_eq!(e, df);
    }
}
