//! The look of the lot's asphalt, made in code: tones
//! per vertex on fine grids, the way the real-road scenes colour their ground
//! (`road_view::hash`, `value_noise`, `shade`, `mix`; no textures, no images), and a few
//! thin pieces laid over them (repair patches, oil stains, tyre marks).
//!
//! A flat ground is an indexed grid (`Grid`): one vertex per node, the up normal, the
//! colours interpolated across each cell. Pieces with a hard edge (repairs, the pad under
//! the cone circle) are laid over it opaque; marks that fade in (oil stains, tyre marks,
//! sealed cracks) are a mesh of their own drawn blended, dark in the middle and clear at
//! the rim (vertex alpha), so where two cross both show.
//!
//! Every tone here is a look choice (an estimate by eye of how such ground looks in
//! daylight), not a measured figure. Nothing in this module touches the physics.

use crate::layout::bay_rows;
use crate::meshes::MeshBuilder;
use crate::road_view::{hash, mix, shade, smooth01, value_noise, ASPHALT};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Height of laid-over pieces above the ground they lie on [m] (under the paint's 4 mm).
const OVER: f32 = 0.0012;
/// Patches' seal lines and tyre marks, over the patches.
const OVER2: f32 = 0.0022;

/// `road_view::value_noise` on a lattice turned by an angle of its own per seed, so the
/// blots of different layers do not line up along the world's axes.
pub(crate) fn noise(x: f32, z: f32, cell: f64, seed: i64) -> f32 {
    let a = 0.45 + 0.71 * seed as f64;
    let (s, c) = a.sin_cos();
    let (x, z) = (x as f64, z as f64);
    value_noise(c * x - s * z, s * x + c * z, cell, seed)
}

fn gauss(d: f32, sigma: f32) -> f32 {
    (-0.5 * (d / sigma) * (d / sigma)).exp()
}

// ---- Grids --------------------------------------------------------------------------

/// A flat ground: nodes on the lines `xs` × `zs` (ascending), a colour at each.
pub struct Grid {
    pub xs: Vec<f32>,
    pub zs: Vec<f32>,
    col: Vec<[f32; 4]>,
}

/// Lines from `a` to `b` every `step` or closer, through both ends, with every `extra`
/// line in range, sorted and without near-duplicates.
pub fn lines(a: f32, b: f32, step: f32, extra: &[f32]) -> Vec<f32> {
    let n = ((b - a) / step).ceil().max(1.0) as usize;
    let mut v: Vec<f32> = (0..=n).map(|i| a + (b - a) * i as f32 / n as f32).collect();
    v.extend(extra.iter().copied().filter(|&x| x > a && x < b));
    v.sort_by(f32::total_cmp);
    v.dedup_by(|x, y| (*x - *y).abs() < 1e-3);
    v
}

/// Lines every `step` over [`c` − `half`, `c` + `half`] (refinement bands).
pub fn band(c: f32, half: f32, step: f32) -> Vec<f32> {
    let n = (2.0 * half / step).round() as usize;
    (0..=n).map(|i| c - half + i as f32 * step).collect()
}

impl Grid {
    pub fn new(xs: Vec<f32>, zs: Vec<f32>, colour: impl Fn(f32, f32) -> [f32; 4]) -> Grid {
        let mut col = Vec::with_capacity(xs.len() * zs.len());
        for &z in &zs {
            for &x in &xs {
                col.push(colour(x, z));
            }
        }
        Grid { xs, zs, col }
    }

    fn node(&self, i: usize, k: usize) -> [f32; 4] {
        self.col[k * self.xs.len() + i]
    }

    /// The colour the grid shows at (x, z): its cell's triangle interpolated as the GPU
    /// does (the cell split from (x0, z1) to (x1, z0)). Outside the grid: the nearest edge.
    pub fn colour_at(&self, x: f32, z: f32) -> [f32; 4] {
        let find = |v: &[f32], t: f32| -> (usize, f32) {
            let i = v.partition_point(|&q| q <= t).clamp(1, v.len() - 1) - 1;
            let f = ((t - v[i]) / (v[i + 1] - v[i])).clamp(0.0, 1.0);
            (i, f)
        };
        let (i, u) = find(&self.xs, x);
        let (k, v) = find(&self.zs, z);
        let (a, b, c, d) = (
            self.node(i, k),
            self.node(i, k + 1),
            self.node(i + 1, k),
            self.node(i + 1, k + 1),
        );
        let mut out = [1.0; 4];
        for j in 0..3 {
            out[j] = if u + v <= 1.0 {
                a[j] + (c[j] - a[j]) * u + (b[j] - a[j]) * v
            } else {
                d[j] + (b[j] - d[j]) * (1.0 - u) + (c[j] - d[j]) * (1.0 - v)
            };
        }
        out
    }

    /// Its cells whose centre `keep` accepts, at height `y`, into `out`.
    pub fn emit(&self, out: &mut FlatMesh, y: f32, keep: impl Fn(f32, f32) -> bool) {
        let (nx, nz) = (self.xs.len(), self.zs.len());
        let base = out.pos.len() as u32;
        for (k, &z) in self.zs.iter().enumerate() {
            for (i, &x) in self.xs.iter().enumerate() {
                out.pos.push([x, y, z]);
                out.col.push(self.node(i, k));
            }
        }
        let id = |i: usize, k: usize| base + (k * nx + i) as u32;
        for k in 0..nz - 1 {
            for i in 0..nx - 1 {
                let (xm, zm) = (
                    0.5 * (self.xs[i] + self.xs[i + 1]),
                    0.5 * (self.zs[k] + self.zs[k + 1]),
                );
                if !keep(xm, zm) {
                    continue;
                }
                let (a, b, c, d) = (id(i, k), id(i, k + 1), id(i + 1, k), id(i + 1, k + 1));
                out.idx.extend([a, b, c, c, b, d]);
            }
        }
    }
}

/// Flat ground as one indexed mesh, every normal up (vertices shared between cells).
#[derive(Default)]
pub struct FlatMesh {
    pub pos: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

impl FlatMesh {
    pub fn triangles(&self) -> usize {
        self.idx.len() / 3
    }

    pub fn build(self) -> Mesh {
        // (sRGB colours to linear vertex colours, as `MeshBuilder::build`.)
        let col: Vec<[f32; 4]> = self
            .col
            .iter()
            .map(|c| {
                let l = Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
                [l.red, l.green, l.blue, l.alpha]
            })
            .collect();
        let nor = vec![[0.0, 1.0, 0.0]; self.pos.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// A triangle with a colour per vertex and the normal `n` (unit; the winding as given).
fn tri3(b: &mut MeshBuilder, p: [Vec3; 3], c: [[f32; 4]; 3], n: Vec3) {
    for j in 0..3 {
        b.pos.push(p[j].into());
        b.nor.push(n.into());
        b.col.push(c[j]);
    }
}

/// A triangle lying on the ground, wound so its normal is up, a colour per vertex.
fn tri_up(b: &mut MeshBuilder, p: [Vec3; 3], c: [[f32; 4]; 3]) {
    if (p[1] - p[0]).cross(p[2] - p[0]).y >= 0.0 {
        tri3(b, p, c, Vec3::Y);
    } else {
        tri3(b, [p[0], p[2], p[1]], [c[0], c[2], c[1]], Vec3::Y);
    }
}

/// A soft blot: a ring of `segs` points round `c` (radius `r(angle)`), `dark` at
/// `strength` (alpha) in the middle, clear at the rim. For the blended marks mesh.
fn blot(
    out: &mut MeshBuilder,
    c: Vec2,
    y: f32,
    r: &dyn Fn(f32) -> f32,
    dark: [f32; 4],
    strength: f32,
    segs: usize,
) {
    let at = |v: Vec2| Vec3::new(v.x, y, v.y);
    let ring = |f: f32| -> Vec<Vec2> {
        (0..segs)
            .map(|k| {
                let a = k as f32 / segs as f32 * std::f32::consts::TAU;
                c + Vec2::new(a.cos(), a.sin()) * r(a) * f
            })
            .collect()
    };
    let (inner, outer) = (ring(0.55), ring(1.0));
    let tone = |s: f32| [dark[0], dark[1], dark[2], s];
    let (mid, ci, co) = (tone(strength), tone(0.8 * strength), tone(0.0));
    for k in 0..segs {
        let k1 = (k + 1) % segs;
        let (i0, i1, o0, o1) = (inner[k], inner[k1], outer[k], outer[k1]);
        tri_up(out, [at(c), at(i1), at(i0)], [mid, ci, ci]);
        tri_up(out, [at(i0), at(i1), at(o1)], [ci, ci, co]);
        tri_up(out, [at(i0), at(o1), at(o0)], [ci, co, co]);
    }
}

/// A soft streak along the points `path` (each with its strength, the alpha down its
/// middle), `w` wide, clear at both edges. For the blended marks mesh.
fn streak(out: &mut MeshBuilder, path: &[(Vec2, f32)], w: f32, y: f32, dark: [f32; 4]) {
    let at = |v: Vec2| Vec3::new(v.x, y, v.y);
    let tone = |s: f32| [dark[0], dark[1], dark[2], s];
    let clear = tone(0.0);
    for j in 0..path.len().saturating_sub(1) {
        let (p0, s0) = path[j];
        let (p1, s1) = path[j + 1];
        let d = (p1 - p0).normalize_or_zero();
        let side = Vec2::new(-d.y, d.x) * (0.5 * w);
        let (l0, r0, l1, r1) = (p0 - side, p0 + side, p1 - side, p1 + side);
        let (c0, c1) = (tone(s0), tone(s1));
        // Two strips: left edge to middle, middle to right edge.
        for (a, ca, b, cb, e, ce, f, cf) in [
            (l0, clear, l1, clear, p0, c0, p1, c1),
            (p0, c0, p1, c1, r0, clear, r1, clear),
        ] {
            tri_up(out, [at(a), at(b), at(e)], [ca, cb, ce]);
            tri_up(out, [at(e), at(b), at(f)], [ce, cb, cf]);
        }
    }
}

// ---- The lot's asphalt --------------------------------------------------------------

/// Pale grey of the stone in the asphalt, showing where the binder has weathered off.
const AGGREGATE: [f32; 4] = [0.47, 0.46, 0.44, 1.0];
/// Rubber and oil laid down in the wheel paths.
const POLISHED: [f32; 4] = [0.15, 0.15, 0.17, 1.0];
/// Engine oil soaked into the asphalt.
const OIL: [f32; 4] = [0.10, 0.10, 0.11, 1.0];
/// Fresh black rubber of tyre marks.
const RUBBER: [f32; 4] = [0.07, 0.07, 0.08, 1.0];
/// Bitumen seal along a patch's joints.
const SEAL: [f32; 4] = [0.09, 0.09, 0.10, 1.0];

/// The lot's one-way loops (one each side of the centre line): the centre of the drive
/// line is a stadium (`STADIUM_X` the half length of its straight, `STADIUM_R` the
/// radius of its ends) round z = ±`STADIUM_Z`, so its straights run down the aisle
/// between the wall bays and the island (z = ±48) and down the lane inside the island's
/// bays (z = ±22), as the painted arrows send the traffic.
const STADIUM_X: f32 = 80.0;
const STADIUM_Z: f32 = 35.0;
const STADIUM_R: f32 = 13.0;
/// Half the track of a car (wheel path to the drive line) [m]: about the period cars'.
const HALF_TRACK: f32 = 0.70;

/// Signed distance from the drive line of the lot's loops (0 on it).
fn drive_line(x: f32, z: f32) -> f32 {
    let zc = STADIUM_Z * z.signum();
    let dx = (x.abs() - STADIUM_X).max(0.0);
    (dx * dx + (z - zc) * (z - zc)).sqrt() - STADIUM_R
}

/// How dark the wheel paths are at (x, z), 0 to 1: two sharp lines a half track either
/// side of the drive line, a wider spread of passes round them, and a faint oil band
/// down the middle. (The loops only: the open middle of the lot is driven every way.)
fn wheel_paths(x: f32, z: f32) -> f32 {
    let d = drive_line(x, z).abs();
    if d > 3.0 {
        return 0.0;
    }
    let vary = 0.75 + 0.5 * noise(x, z, 9.0, 41);
    let lines = gauss(d - HALF_TRACK, 0.30);
    let spread = 0.45 * gauss(d - HALF_TRACK, 0.85);
    let oil = 0.30 * gauss(d, 0.32);
    (vary * (lines + spread) + oil).min(1.0)
}

/// How much of a bay (where cars stand, not drive) (x, z) is, 0 to 1, fading in over
/// the half metre inside the bay's mouth.
fn bay_share(x: f32, z: f32) -> f32 {
    static ROWS: std::sync::OnceLock<Vec<(f64, f64, f64, f64)>> = std::sync::OnceLock::new();
    let mut best: f32 = 0.0;
    for &(mouth, back, x0, x1) in ROWS.get_or_init(bay_rows) {
        let (mouth, back, x0, x1) = (mouth as f32, back as f32, x0 as f32, x1 as f32);
        if x < x0 - 0.3 || x > x1 + 0.3 {
            continue;
        }
        let dir = (back - mouth).signum();
        let into = (z - mouth) * dir;
        let depth = (back - mouth).abs();
        if into < -0.3 || into > depth + 0.3 {
            continue;
        }
        let w =
            smooth01(into / 0.8) * smooth01((x - x0 + 0.3) / 0.6) * smooth01((x1 + 0.3 - x) / 0.6);
        best = best.max(w);
    }
    best
}

/// Old asphalt laid in one go: the scenes' tone, broad patches a few per cent lighter or
/// darker, a fine mottle; bleached and its stone showing in the bays, which cars stand
/// on but do not drive over; dark wheel paths down the aisles.
pub fn lot_asphalt(x: f32, z: f32) -> [f32; 4] {
    let (c, mid, fine, grain) = asphalt_tone(x, z);
    let bay = bay_share(x, z);
    let c = mix(
        c,
        shade(AGGREGATE, 0.90 + 0.18 * grain),
        bay * (0.28 + 0.30 * mid),
    );
    mix(c, POLISHED, 0.42 * wheel_paths(x, z) * (0.8 + 0.4 * fine))
}

/// A newer repair or pad of asphalt: darker and more even than the old, and polished in
/// the wheel paths like it.
pub fn new_asphalt(x: f32, z: f32) -> [f32; 4] {
    let mid = noise(x, z, 5.0, 311);
    let grain = noise(x, z, 0.6, 312);
    let c = shade(ASPHALT, 0.86 + 0.06 * mid + 0.08 * (grain - 0.5));
    mix(c, POLISHED, 0.35 * wheel_paths(x, z))
}

/// Repairs in the lot's asphalt (x0, x1, z0, z1): a trench reinstatement down part of
/// each long aisle, and patches where the old surface broke up, all clear of the bays'
/// markings, the bumps, the kerb strips and the platform.
const PATCHES: [[f32; 4]; 10] = [
    [-66.0, -26.0, 50.3, 51.5],
    [26.0, 58.0, -46.1, -44.9],
    [-4.0, -0.5, 43.0, 45.2],
    [36.0, 39.5, -53.0, -50.6],
    [-74.0, -71.5, -23.5, -21.0],
    [58.0, 61.5, 21.0, 23.4],
    [-33.0, -31.0, -47.5, -45.9],
    [77.0, 82.0, -6.0, -2.5],
    [-12.0, -9.0, 6.0, 8.5],
    [93.0, 96.5, 30.0, 33.0],
];

/// Old asphalt's tone at (x, z) without any wear (the lot's asphalt), and its mid,
/// fine and grain noises.
fn asphalt_tone(x: f32, z: f32) -> ([f32; 4], f32, f32, f32) {
    let big = noise(x, z, 26.0, 301);
    let mid = noise(x, z, 6.5, 302);
    let fine = noise(x, z, 1.7, 303);
    let grain = noise(x, z, 0.75, 304);
    let c = shade(
        ASPHALT,
        0.93 + 0.14 * big + 0.12 * (mid - 0.5) + 0.14 * (fine - 0.5) + 0.16 * (grain - 0.5),
    );
    (c, mid, fine, grain)
}

/// The lot's asphalt as a grid (nodes every 0.75 m, closer across the straight wheel
/// paths so their lines stay sharp; `coarse`, the `low` preset's lighter geometry: every
/// 1.5 m, no closer lines).
pub fn lot_grid(hx: f32, hz: f32, coarse: bool) -> Grid {
    if coarse {
        return Grid::new(
            lines(-hx, hx, 1.5, &[]),
            lines(-hz, hz, 1.5, &[]),
            lot_asphalt,
        );
    }
    let mut zx = Vec::new();
    for s in [-1.0f32, 1.0] {
        for zc in [STADIUM_Z - STADIUM_R, STADIUM_Z + STADIUM_R] {
            for o in [-HALF_TRACK, HALF_TRACK] {
                zx.extend(band(s * zc + o, 0.6, 0.15));
            }
        }
    }
    Grid::new(
        lines(-hx, hx, 0.75, &[]),
        lines(-hz, hz, 0.75, &zx),
        lot_asphalt,
    )
}

/// The pad under the cone circle reaches this far past the cones [m].
pub const PAD_MARGIN: f32 = 6.0;

/// The colour of the lot's ground at (x, z) as drawn: the pad under the cone circle and
/// the repairs where they lie, else the grid (`circle`: the cone circle's centre and
/// radius).
pub fn lot_under(grid: &Grid, circle: (Vec2, f32), x: f32, z: f32) -> [f32; 4] {
    let p = Vec2::new(x, z);
    if p.distance(circle.0) < circle.1 + PAD_MARGIN {
        return new_asphalt(x, z);
    }
    for (j, r) in PATCHES.iter().enumerate() {
        if x > r[0] && x < r[1] && z > r[2] && z < r[3] {
            return patch_asphalt(j, x, z);
        }
    }
    grid.colour_at(x, z)
}

/// The tone of repair `j` (`PATCHES`) at (x, z).
fn patch_asphalt(j: usize, x: f32, z: f32) -> [f32; 4] {
    shade(new_asphalt(x, z), 0.97 + 0.06 * hash(j as i64, 5))
}

/// Everything laid over the lot's asphalt: opaque, the repairs with their sealed joints
/// and the newer pad under the cone circle; blended (the second mesh, vertex alpha),
/// oil stains in the bays, sealed cracks, and black tyre marks round the circle, through
/// the slalom and where cars have braked hard. `circle` is the cone circle's centre and
/// radius, `slalom` its cones.
pub fn lot_details(circle: (Vec2, f32), slalom: &[Vec2]) -> (MeshBuilder, MeshBuilder) {
    let mut b = MeshBuilder::new();
    // Repairs: sharp-edged, their own tone, a seal line round each.
    for (j, r) in PATCHES.iter().enumerate() {
        let [x0, x1, z0, z1] = *r;
        let sub = Grid::new(lines(x0, x1, 0.6, &[]), lines(z0, z1, 0.6, &[]), |x, z| {
            patch_asphalt(j, x, z)
        });
        let mut m = FlatMesh::default();
        sub.emit(&mut m, OVER, |_, _| true);
        for t in m.idx.chunks(3) {
            let t = [t[0] as usize, t[1] as usize, t[2] as usize];
            tri_up(&mut b, t.map(|i| Vec3::from(m.pos[i])), t.map(|i| m.col[i]));
        }
        b.colour = mix(SEAL, new_asphalt(x0, z0), 0.35);
        let w = 0.025;
        for (a, c) in [
            ([x0, z0], [x1, z0]),
            ([x1, z0], [x1, z1]),
            ([x1, z1], [x0, z1]),
            ([x0, z1], [x0, z0]),
        ] {
            let (a, c) = (Vec2::from(a), Vec2::from(c));
            let d = (c - a).normalize();
            let n = Vec2::new(-d.y, d.x) * w;
            let p = |v: Vec2| Vec3::new(v.x, OVER2, v.y);
            let (a, c) = (a - d * w, c + d * w);
            b.quad(
                p(a - n),
                p(c - n),
                p(c + n),
                p(a + n),
                Some(Vec3::new(a.x, -1.0, a.y)),
            );
        }
    }
    // The pad under the cone circle: newer asphalt in rings.
    let (cc, cr) = circle;
    let rr = cr + PAD_MARGIN;
    let ring_n = 64;
    let rings = (rr / 1.0).ceil() as usize;
    let pad = |p: Vec2| new_asphalt(p.x, p.y);
    for i in 0..rings {
        let (r0, r1) = (
            rr * i as f32 / rings as f32,
            rr * (i + 1) as f32 / rings as f32,
        );
        for k in 0..ring_n {
            let a0 = k as f32 / ring_n as f32 * std::f32::consts::TAU;
            let a1 = (k + 1) as f32 / ring_n as f32 * std::f32::consts::TAU;
            let v = |r: f32, a: f32| cc + Vec2::new(a.cos(), a.sin()) * r;
            let at = |v: Vec2| Vec3::new(v.x, OVER, v.y);
            let (p00, p01, p10, p11) = (v(r0, a0), v(r0, a1), v(r1, a0), v(r1, a1));
            tri_up(
                &mut b,
                [at(p00), at(p10), at(p11)],
                [pad(p00), pad(p10), pad(p11)],
            );
            if i > 0 {
                tri_up(
                    &mut b,
                    [at(p00), at(p11), at(p01)],
                    [pad(p00), pad(p11), pad(p01)],
                );
            }
        }
    }
    // The marks, blended over all that.
    let mut b = (b, MeshBuilder::new());
    // Tyre marks round the circle: arcs of a car circling inside and outside the cones,
    // pairs a track apart, slowly widening or tightening, faded in and out at the ends.
    for j in 0..12 {
        let h = |k: i64| hash(j as i64 + 900, k);
        let r0 = if h(1) < 0.45 {
            4.5 + 3.5 * h(2)
        } else {
            cr + 1.0 + 3.0 * h(2)
        };
        let a0 = h(3) * std::f32::consts::TAU;
        let span = (0.35 + 0.9 * h(4)) * std::f32::consts::TAU;
        let dr = (h(5) - 0.5) * 3.0;
        let centre = cc + Vec2::new(h(6) - 0.5, h(7) - 0.5) * 4.0;
        let strength = 0.30 + 0.45 * h(8);
        for side in [0.0, 2.0 * HALF_TRACK] {
            let n = (span * (r0 + side) / 0.5).ceil() as usize;
            let path: Vec<(Vec2, f32)> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let a = a0 + span * t;
                    let r = r0 + side + dr * t;
                    let fade = smooth01(t / 0.15) * smooth01((1.0 - t) / 0.2);
                    let patchy = 0.55 + 0.9 * noise(a * r, r, 3.0, 90 + j as i64);
                    (
                        centre + Vec2::new(a.cos(), a.sin()) * r,
                        (strength * fade * patchy).min(0.85),
                    )
                })
                .collect();
            streak(&mut b.1, &path, 0.20, OVER2, RUBBER);
        }
    }
    // Through the slalom: faint weaving lines where the tyres slid, either side of a
    // line that passes each cone on alternate sides.
    if slalom.len() >= 2 && (slalom[1].x - slalom[0].x).abs() > 0.1 {
        let (x0, x1) = (slalom[0].x - 6.0, slalom[slalom.len() - 1].x + 6.0);
        let gap = (slalom[1].x - slalom[0].x).abs();
        let z0 = slalom[0].y;
        for pass in 0..3 {
            let amp = 1.5 + 0.35 * pass as f32;
            let phase = 0.15 * pass as f32;
            for side in [-HALF_TRACK, HALF_TRACK] {
                let n = ((x1 - x0) / 0.5) as usize;
                let path: Vec<(Vec2, f32)> = (0..=n)
                    .map(|i| {
                        let x = x0 + (x1 - x0) * i as f32 / n as f32;
                        let ph = std::f32::consts::PI * ((x - slalom[0].x) / gap + 0.5 + phase);
                        let z = z0 + amp * ph.sin() + side;
                        // (marks where the car changes direction hardest: past each cone)
                        let s = 0.35
                            * smooth01((ph.sin().abs() - 0.55) / 0.4)
                            * (0.6 + 0.8 * noise(x, z, 4.0, 77 + pass));
                        (Vec2::new(x, z), s.min(0.5))
                    })
                    .collect();
                streak(&mut b.1, &path, 0.18, OVER2, RUBBER);
            }
        }
    }
    // Hard stops in the open middle: straight pairs of black streaks, darkest where the
    // wheels locked last.
    for j in 0..14 {
        let h = |k: i64| hash(j as i64 + 700, k);
        let start = Vec2::new(-70.0 + 95.0 * h(1), -8.0 + 16.0 * h(2));
        if start.distance(cc) < rr + 2.0 {
            continue;
        }
        let heading = if h(3) < 0.5 {
            0.0f32
        } else {
            std::f32::consts::PI
        } + (h(4) - 0.5) * 0.3;
        let d = Vec2::new(heading.cos(), heading.sin());
        let side = Vec2::new(-d.y, d.x) * HALF_TRACK;
        let len = 6.0 + 12.0 * h(5);
        let strength = 0.5 + 0.35 * h(6);
        for s in [-1.0f32, 1.0] {
            let n = (len / 0.5).ceil() as usize;
            let path: Vec<(Vec2, f32)> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let wob = side.normalize() * 0.08 * (t * 7.0 + j as f32).sin();
                    (
                        start + d * len * t + side * s + wob,
                        strength * smooth01(t / 0.6) * smooth01((1.0 - t) / 0.04),
                    )
                })
                .collect();
            streak(&mut b.1, &path, 0.19, OVER2, RUBBER);
        }
    }
    // Cracks sealed with bitumen: thin black lines wandering a few metres, where the old
    // surface has cracked (in the open middle and down the aisles).
    for j in 0..60 {
        let h = |k: i64| hash(j as i64 + 1300, k);
        let mut p = Vec2::new(-95.0 + 190.0 * h(1), -58.0 + 116.0 * h(2));
        let in_patch = PATCHES
            .iter()
            .any(|r| p.x > r[0] - 0.5 && p.x < r[1] + 0.5 && p.y > r[2] - 0.5 && p.y < r[3] + 0.5);
        if bay_share(p.x, p.y) > 0.0 || p.distance(cc) < rr || in_patch {
            continue;
        }
        let mut a = h(3) * std::f32::consts::TAU;
        let n = 6 + (h(4) * 26.0) as usize;
        let mut path = vec![(p, 0.0)];
        for i in 0..n {
            a += (hash(j as i64 + 1300, 10 + i as i64) - 0.5) * 1.1;
            p += Vec2::new(a.cos(), a.sin()) * 0.45;
            if p.x.abs() > 99.0 || p.y.abs() > 59.0 || p.distance(cc) < rr {
                break;
            }
            path.push((p, 0.85));
        }
        if let Some(last) = path.last_mut() {
            last.1 = 0.0;
        }
        streak(&mut b.1, &path, 0.07, OVER2, SEAL);
    }
    // Oil stains in about half the bays: under the engine of a car parked nose-in, a
    // metre or so in from the back of the bay, now and then a smaller drip beside it.
    for (ri, (mouth, back, x0, x1)) in bay_rows().into_iter().enumerate() {
        let (mouth, back, x0, x1) = (mouth as f32, back as f32, x0 as f32, x1 as f32);
        let n = ((x1 - x0) / crate::layout::BAY_WIDTH as f32).round() as usize;
        let dir = (back - mouth).signum();
        for k in 0..n {
            let h = |q: i64| hash((ri * 1000 + k) as i64, q + 40);
            if h(0) > 0.55 {
                continue;
            }
            let bw = crate::layout::BAY_WIDTH as f32;
            let x = x0 + (k as f32 + 0.5) * bw + (h(1) - 0.5) * 0.6;
            let z = back - dir * (0.9 + 0.9 * h(2));
            let r = 0.28 + 0.38 * h(3);
            let seed = (ri * 1000 + k) as i64;
            let shape = move |a: f32| r * (0.75 + 0.5 * hash(seed, ((a * 1.9) as i64) + 3));
            blot(
                &mut b.1,
                Vec2::new(x, z),
                OVER2,
                &shape,
                OIL,
                0.55 + 0.3 * h(4),
                10,
            );
            if h(5) < 0.4 {
                let c2 = Vec2::new(x + (h(6) - 0.5) * 0.8, z - dir * (0.5 + 0.4 * h(7)));
                let r2 = 0.12 + 0.12 * h(8);
                blot(&mut b.1, c2, OVER2, &move |_| r2, OIL, 0.5, 8);
            }
        }
    }
    b
}

/// A painted line's colour at (x, z) on the lot: the paint worn thin in places (broad
/// patches, worst in the wheel paths) so the asphalt (`under`) shows through.
pub fn worn_paint(paint: [f32; 4], under: [f32; 4], x: f32, z: f32) -> [f32; 4] {
    let wear = 0.12 + 0.45 * noise(x, z, 3.0, 321) + 0.15 * noise(x, z, 0.7, 322);
    let wear = wear + 0.45 * wheel_paths(x, z);
    mix(paint, under, wear.min(0.85))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_colour_at_matches_nodes_and_cells() {
        let g = Grid::new(vec![0.0, 1.0, 3.0], vec![0.0, 2.0], |x, z| {
            [x, z, x * z, 1.0]
        });
        let c = g.colour_at(3.0, 2.0);
        assert!((c[2] - 6.0).abs() < 1e-5, "{c:?}");
        // Middle of the first cell's diagonal: the mean of its ends.
        let c = g.colour_at(0.5, 1.0);
        assert!(
            (c[0] - 0.5).abs() < 1e-5 && (c[1] - 1.0).abs() < 1e-5,
            "{c:?}"
        );
    }
}
