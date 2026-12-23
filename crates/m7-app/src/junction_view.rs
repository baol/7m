//! Junctions of a baked road scene on screen: the scene's paint list (junction lane and
//! edge lines, stop and give-way lines, hatched areas), on the world's surface. The
//! junction patches' paved surface is the world's (`m7_scene::one_world`).

use crate::meshes::MeshBuilder;
use crate::road_view::{v3, Tiles, PAINT};
use crate::scenery_view::{area2, clip, triangulate};
use bevy::prelude::*;
use m7_scene::format::{paint, Paint};
use m7_scene::{Scene, SceneTerrain};

/// Junction surface and islands.
pub(crate) const LAYER_JUNCTION: u8 = 7;
/// The scene's paint list.
pub(crate) const LAYER_JPAINT: u8 = 8;

/// Paint above the junction surface [m] (the surface mesh is linear between 0.5 m nodes,
/// the paint samples the exact surface).
const JLIFT: f64 = 0.016;
type P2 = [f64; 2];

/// Rectangles [x0, x1, z0, z1] of the junction patches.
pub(crate) fn patch_rects(t: &SceneTerrain) -> Vec<[f64; 4]> {
    t.patches()
        .map(|p| {
            [
                p.x0,
                p.x0 + p.cell * (p.nx - 1) as f64,
                p.z0,
                p.z0 + p.cell * (p.nz - 1) as f64,
            ]
        })
        .collect()
}

pub(crate) fn inside_any(rects: &[[f64; 4]], x: f64, z: f64) -> bool {
    rects
        .iter()
        .any(|r| x >= r[0] && x <= r[1] && z >= r[2] && z <= r[3])
}

/// The scene's paint list where it overlaps the kept region (the junctions' paved
/// surface and islands are the world's, `m7_scene::one_world`).
pub(crate) fn spawn_junctions(tiles: &mut Tiles, scene: &Scene, t: &SceneTerrain) {
    for p in scene
        .paint
        .iter()
        .filter(|p| !matches!(p.kind, paint::SQUARE | paint::PAVEMENT | paint::SETTS))
    {
        if tiles.overlaps(crate::road_view::bbox2(p.pts.iter().copied()), 4.0) {
            paint_item(tiles, t, p);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Patch surface
// ---------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------
// Islands
// ---------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------
// Paint
// ---------------------------------------------------------------------------------------

/// A polyline with arc length and mitred right-hand normals (`[-v.z, v.x]` for direction
/// `v`, the paint list's convention).
struct Line {
    p: Vec<P2>,
    cum: Vec<f64>,
    nrm: Vec<P2>,
}

impl Line {
    fn new(pts: &[P2]) -> Option<Line> {
        let mut p: Vec<P2> = Vec::with_capacity(pts.len());
        for &q in pts {
            if p.last()
                .is_none_or(|l: &P2| (l[0] - q[0]).hypot(l[1] - q[1]) > 1e-6)
            {
                p.push(q);
            }
        }
        if p.len() < 2 {
            return None;
        }
        let n = p.len();
        let seg_n: Vec<P2> = p
            .windows(2)
            .map(|w| {
                let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = dx.hypot(dz);
                [-dz / l, dx / l]
            })
            .collect();
        let mut cum = vec![0.0; n];
        for i in 1..n {
            cum[i] = cum[i - 1] + (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]);
        }
        let nrm = (0..n)
            .map(|i| {
                if i == 0 {
                    return seg_n[0];
                }
                if i == n - 1 {
                    return seg_n[n - 2];
                }
                let (a, b) = (seg_n[i - 1], seg_n[i]);
                let m = [a[0] + b[0], a[1] + b[1]];
                let l = m[0].hypot(m[1]);
                if l < 1e-6 {
                    return a;
                }
                let m = [m[0] / l, m[1] / l];
                let k = 1.0 / (m[0] * a[0] + m[1] * a[1]).max(0.5);
                [m[0] * k, m[1] * k]
            })
            .collect();
        Some(Line { p, cum, nrm })
    }

    fn len(&self) -> f64 {
        self.cum[self.cum.len() - 1]
    }

    /// Point and (mitred) normal at arc length `u` (clamped).
    fn at(&self, u: f64) -> (P2, P2) {
        let u = u.clamp(0.0, self.len());
        let i = match self.cum.binary_search_by(|c| c.total_cmp(&u)) {
            Ok(i) => i.min(self.p.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.p.len() - 2),
        };
        let l = (self.cum[i + 1] - self.cum[i]).max(1e-12);
        let f = ((u - self.cum[i]) / l).clamp(0.0, 1.0);
        let (a, b) = (self.p[i], self.p[i + 1]);
        let (na, nb) = (self.nrm[i], self.nrm[i + 1]);
        (
            [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])],
            [na[0] + f * (nb[0] - na[0]), na[1] + f * (nb[1] - na[1])],
        )
    }

    fn world(&self, u: f64, w: f64) -> P2 {
        let (p, n) = self.at(u);
        [p[0] + w * n[0], p[1] + w * n[1]]
    }

    /// Stations from u0 to u1: the vertices in between, pieces at most 1 m.
    fn stations(&self, u0: f64, u1: f64) -> Vec<f64> {
        let mut us = vec![u0];
        for &c in &self.cum {
            if c > u0 + 1e-6 && c < u1 - 1e-6 {
                us.push(c);
            }
        }
        us.push(u1);
        let mut out = vec![u0];
        for w in us.windows(2) {
            let k = ((w[1] - w[0]) / 1.0).ceil().max(1.0) as usize;
            for j in 1..=k {
                out.push(w[0] + (w[1] - w[0]) * j as f64 / k as f64);
            }
        }
        out
    }

    /// A strip from u0 to u1 between lateral offsets w0 and w1, draped.
    fn strip(
        &self,
        bld: &mut MeshBuilder,
        y: &dyn Fn(P2) -> f64,
        u0: f64,
        u1: f64,
        w0: f64,
        w1: f64,
    ) {
        if u1 <= u0 + 1e-4 {
            return;
        }
        let us = self.stations(u0, u1);
        let pt = |u: f64, w: f64| {
            let q = self.world(u, w);
            v3(q[0], y(q), q[1])
        };
        for s in us.windows(2) {
            let (a, b, c, d) = (pt(s[0], w0), pt(s[1], w0), pt(s[1], w1), pt(s[0], w1));
            bld.quad(a, b, c, d, Some((a + c) / 2.0 - Vec3::Y));
        }
    }
}

fn paint_item(tiles: &mut Tiles, t: &SceneTerrain, p: &Paint) {
    if p.pts.len() < 2 {
        return;
    }
    let c = p.pts[p.pts.len() / 2];
    let bld = tiles.at(c[0], c[1], LAYER_JPAINT);
    bld.colour = PAINT;
    let y = |q: P2| t.top(q[0], q[1]) + JLIFT;
    if p.kind == paint::HATCH && p.width <= 0.0 {
        hatch_polygon(bld, &y, p);
        return;
    }
    let Some(line) = Line::new(&p.pts) else {
        return;
    };
    let (len, hw) = (line.len(), 0.5 * p.width);
    match p.kind {
        paint::GIVE_WAY => {
            // Triangles with their base on the line, pointing back at the approaching
            // drivers (they travel along the right-hand normal).
            let (base, per) = (p.dash[0].max(0.1), p.dash[1].max(p.dash[0]).max(0.2));
            let count = ((len - base) / per).floor().max(0.0) as usize + 1;
            let start = 0.5 * (len - (count - 1) as f64 * per);
            for k in 0..count {
                let u = start + k as f64 * per;
                let (a, b, tip) = (
                    line.world(u - 0.5 * base, 0.0),
                    line.world(u + 0.5 * base, 0.0),
                    line.world(u, -p.width),
                );
                let (a, b, tip) = (
                    v3(a[0], y(a), a[1]),
                    v3(b[0], y(b), b[1]),
                    v3(tip[0], y(tip), tip[1]),
                );
                bld.tri(a, b, tip, Some((a + b + tip) / 3.0 - Vec3::Y));
            }
        }
        paint::HATCH => hatch_band(bld, &y, &line, p.width, p.dash[1].max(0.8)),
        _ => {
            let (dl, per) = (p.dash[0], p.dash[1]);
            // A lane or edge line is left out, in 0.5 m pieces, where it lies inside the
            // union of two or more ribbons' carriageways (where lanes fan out across each
            // other, only the union's outer edge keeps a line; before, every ribbon's lines
            // were drawn and crossed as a fan of curves in the middle of the asphalt).
            let lane = p.kind == paint::LINE && p.width < 0.5;
            let mut piece = |u0: f64, u1: f64| {
                if !lane {
                    line.strip(bld, &y, u0, u1, -hw, hw);
                    return;
                }
                let n = ((u1 - u0) / 0.5).ceil().max(1.0) as usize;
                for k in 0..n {
                    let (a, b) = (
                        u0 + (u1 - u0) * k as f64 / n as f64,
                        u0 + (u1 - u0) * (k + 1) as f64 / n as f64,
                    );
                    let m = line.world(0.5 * (a + b), 0.0);
                    if t.asphalt_ribbons(m[0], m[1]) < 2 {
                        line.strip(bld, &y, a, b, -hw, hw);
                    }
                }
            };
            if (p.kind == paint::LINE || p.kind == paint::ZEBRA)
                && per > 0.0
                && dl > 0.0
                && dl < per
            {
                // (A zebra: bars `dl` wide across the road, `width` deep along it.)
                let mut u = 0.0;
                while u < len {
                    piece(u, (u + dl).min(len));
                    u += per;
                }
            } else {
                piece(0.0, len);
            }
        }
    }
}

/// Hatched band along a line: outlines along both edges, diagonal stripes 0.5 m wide
/// every `per` m.
fn hatch_band(bld: &mut MeshBuilder, y: &dyn Fn(P2) -> f64, line: &Line, width: f64, per: f64) {
    let (len, hw) = (line.len(), 0.5 * width);
    let ow = 0.15f64.min(0.3 * hw);
    line.strip(bld, y, 0.0, len, -hw, -hw + ow);
    line.strip(bld, y, 0.0, len, hw - ow, hw);
    // Stripes at 45 degrees in the band's (u, w) frame, cut to the band.
    let sw = 0.5 * std::f64::consts::SQRT_2;
    let slabs = (width / 1.0).ceil().max(1.0) as usize;
    let mut u = -width;
    while u < len {
        let quad = vec![
            [u, -hw],
            [u + sw, -hw],
            [u + sw + width, hw],
            [u + width, hw],
        ];
        let mut q = clip(&quad, [-1.0, 0.0, 0.0]);
        if q.len() >= 3 {
            q = clip(&q, [1.0, 0.0, -len]);
        }
        for j in 0..slabs {
            if q.len() < 3 {
                break;
            }
            let (w0, w1) = (
                -hw + width * j as f64 / slabs as f64,
                -hw + width * (j + 1) as f64 / slabs as f64,
            );
            let mut s = clip(&q, [0.0, -1.0, w0]);
            if s.len() >= 3 {
                s = clip(&s, [0.0, 1.0, -w1]);
            }
            if s.len() < 3 {
                continue;
            }
            let v: Vec<Vec3> = s
                .iter()
                .map(|&uw| {
                    let p = line.world(uw[0], uw[1]);
                    v3(p[0], y(p), p[1])
                })
                .collect();
            let c = v.iter().copied().sum::<Vec3>() / v.len() as f32;
            for k in 1..v.len() - 1 {
                bld.tri(v[0], v[k], v[k + 1], Some(c - Vec3::Y));
            }
        }
        u += per;
    }
}

/// Hatched polygon: an outline just inside it, diagonal stripes 0.5 m wide every `dash[1]`
/// m at 45 degrees to its longest edge.
fn hatch_polygon(bld: &mut MeshBuilder, y: &dyn Fn(P2) -> f64, p: &Paint) {
    if p.pts.len() < 3 {
        return;
    }
    let ring: Vec<P2> = if area2(&p.pts) >= 0.0 {
        p.pts.clone()
    } else {
        p.pts.iter().rev().copied().collect()
    };
    let n = ring.len();
    let mut closed = ring.clone();
    closed.push(ring[0]);
    if let Some(line) = Line::new(&closed) {
        // Counter-clockwise ring: the right-hand normal points outwards.
        line.strip(bld, y, 0.0, line.len(), -0.15, 0.0);
    }
    let longest = (0..n)
        .max_by(|&i, &j| {
            let l = |k: usize| {
                (ring[(k + 1) % n][0] - ring[k][0]).hypot(ring[(k + 1) % n][1] - ring[k][1])
            };
            l(i).total_cmp(&l(j))
        })
        .unwrap_or(0);
    let e = [
        ring[(longest + 1) % n][0] - ring[longest][0],
        ring[(longest + 1) % n][1] - ring[longest][1],
    ];
    let el = e[0].hypot(e[1]).max(1e-9);
    let a = 0.25 * std::f64::consts::PI;
    let s = [
        (e[0] * a.cos() - e[1] * a.sin()) / el,
        (e[0] * a.sin() + e[1] * a.cos()) / el,
    ];
    let q = [-s[1], s[0]];
    let proj: Vec<f64> = ring.iter().map(|r| r[0] * q[0] + r[1] * q[1]).collect();
    let (lo, hi) = (
        proj.iter().copied().fold(f64::INFINITY, f64::min),
        proj.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let per = p.dash[1].max(0.8);
    let mut v = lo + 0.25;
    while v < hi {
        let mut r = clip(&ring, [-q[0], -q[1], v]);
        if r.len() >= 3 {
            r = clip(&r, [q[0], q[1], -(v + 0.5)]);
        }
        if r.len() >= 3 {
            for tri in triangulate(&r) {
                let w = tri.map(|j| v3(r[j][0], y(r[j]), r[j][1]));
                bld.tri(w[0], w[1], w[2], Some((w[0] + w[1] + w[2]) / 3.0 - Vec3::Y));
            }
        }
        v += per;
    }
}
