//! No gap along a cut: the surface that is cut takes the height of the surface that cuts it.
//!
//! The cut leaves every part of the ground on the plane it was made on. Here the parts of
//! neighbouring cells get their corners in common (`Node`), a side takes every corner that
//! lies on it, and at each corner the highest rank gives the height (the higher one of a
//! rank): a surface that cuts keeps its own, the ones under it come up or down to it. Parts
//! of one rank whose heights differ keep each their own.
//!
//! Where a surface runs on into a standing one at the same place and height (`runs_on`) it
//! has no edge, and gives no height there: the ground beyond keeps its own. At the two ends
//! of such a line this wins over the edges that meet it there.

use super::*;
use std::collections::HashSet;

/// A corner the parts around it have in common.
struct Node {
    /// (x, z), of the part that came first.
    at: [f64; 2],
    /// The highest rank that gives a height here, and that height.
    rank: u8,
    y: f64,
    /// The height at which a surface runs on here, where one does.
    on: Option<f64>,
}

/// Every node, and per cell those in it or on its border.
struct Nodes {
    cells: Cells,
    all: Vec<Node>,
    of: Vec<Vec<u32>>,
}

/// Two heights that are one (`EDGE_MERGE`: a corner may be that far from where a part had it).
fn level(a: f64, b: f64) -> bool {
    (a - b).abs() <= EDGE_MERGE
}

/// How far along a -> b (0 to 1) the point of it nearest `q` is, and its distance from `q`.
fn beside(a: [f64; 2], b: [f64; 2], q: [f64; 2]) -> (f64, f64) {
    let (d, e) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-18);
    let u = ((d[0] * e[0] + d[1] * e[1]) / l2).clamp(0.0, 1.0);
    (u, (e[0] - u * d[0]).hypot(e[1] - u * d[1]))
}

impl Nodes {
    /// The cells that meet the box `b`.
    fn over(&self, b: [f64; 4]) -> impl Iterator<Item = usize> {
        let c = self.cells;
        let on = |lo: f64, hi: f64, o: f64, n: usize| {
            let to = |v: f64| ((v - o) / CELL).floor();
            let end = (to(hi) + 1.0).clamp(0.0, n as f64) as usize;
            (to(lo).max(0.0) as usize).min(end)..end
        };
        let i = on(b[0], b[1], c.x0, c.nx);
        on(b[2], b[3], c.z0, c.nz).flat_map(move |k| i.clone().map(move |i| k * c.nx + i))
    }

    /// The node of a corner at `q` in cell `c`: the first within `EDGE_MERGE`, or a new one.
    fn node(&mut self, c: usize, q: [f64; 2]) -> u32 {
        for &n in &self.of[c] {
            let a = self.all[n as usize].at;
            if (a[0] - q[0]).hypot(a[1] - q[1]) <= EDGE_MERGE {
                return n;
            }
        }
        let n = self.all.len() as u32;
        self.all.push(Node {
            at: q,
            rank: 0,
            y: f64::NEG_INFINITY,
            on: None,
        });
        // (known to every cell that can ask for it: within the merge of the common line)
        let g = 2.0 * EDGE_MERGE;
        for c in self.over([q[0] - g, q[0] + g, q[1] - g, q[1] + g]) {
            self.of[c].push(n);
        }
        n
    }

    /// The nodes of cell `c` on the side a -> b between its ends, in order. The same ones for
    /// b -> a, and for the cell on the other side.
    fn between(&self, c: usize, a: u32, b: u32, out: &mut Vec<u32>) {
        let at = |n: u32| self.all[n as usize].at;
        let (p, q) = (at(a.min(b)), at(a.max(b)));
        let d = [q[0] - p[0], q[1] - p[1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        let on = |n: &u32| {
            let e = [at(*n)[0] - p[0], at(*n)[1] - p[1]];
            let cross = d[0] * e[1] - d[1] * e[0];
            // (nearer to both ends than they are to each other: each half is shorter)
            let u = e[0] * e[0] + e[1] * e[1];
            let v = (e[0] - d[0]).powi(2) + (e[1] - d[1]).powi(2);
            let near = cross * cross <= EDGE_MERGE * EDGE_MERGE * l2;
            *n != a && *n != b && near && u < l2 && v < l2
        };
        if let Some(n) = self.of[c].iter().copied().find(on) {
            self.between(c, a, n, out);
            out.push(n);
            self.between(c, n, b, out);
        }
    }

    /// A part of rank `rank` has its corner `n` at height `y`.
    fn touch(&mut self, n: u32, rank: u8, y: f64) {
        let n = &mut self.all[n as usize];
        if n.on.is_some_and(|on| level(on, y)) {
            return;
        }
        if (rank, y) > (n.rank, n.y) {
            (n.rank, n.y) = (rank, y);
        }
    }

    /// The height at node `n` of a part of rank `rank` that has it at `y`.
    fn height(&self, n: u32, rank: u8, y: f64) -> f64 {
        let n = &self.all[n as usize];
        match n.on {
            Some(on) if level(on, y) => on,
            _ if rank < n.rank || level(n.y, y) => n.y,
            _ => y,
        }
    }
}

/// The sides, to the bit, that a cutting surface has in common with a standing one that is
/// ground to a wheel (solid, looking up): there the surface runs on, whatever the two are.
pub(super) fn runs_on(src: &[Src]) -> Vec<[[f64; 3]; 2]> {
    let sides = |s: &Src| [0, 1, 2].map(|e| [s.p[e], s.p[(e + 1) % 3]]);
    let name = |s: [[f64; 3]; 2]| {
        let [a, b] = s.map(|v| v.map(f64::to_bits));
        [a.min(b), a.max(b)]
    };
    let mut floors = HashSet::new();
    for s in src {
        let stands = s.rank == STANDS && s.solid && !s.down && s.bend.is_none();
        if stands && !plane_of(&s.p)[0].is_nan() {
            floors.extend(sides(s).map(name));
        }
    }
    if floors.is_empty() {
        return Vec::new();
    }
    src.iter()
        .filter(|s| s.rank > 0 && s.rank < STANDS)
        .flat_map(sides)
        .filter(|&s| floors.contains(&name(s)))
        .collect()
}

/// `ring[from..]` (node, height) without the corners it only goes to and comes back from: a
/// part thinner than the merge has none left.
fn trim(ring: &mut Vec<(u32, f64)>, from: usize) {
    let mut n = from;
    for i in from..ring.len() {
        let v = ring[i];
        if n >= from + 2 && ring[n - 2].0 == v.0 {
            n -= 1;
        } else if n == from || ring[n - 1].0 != v.0 {
            ring[n] = v;
            n += 1;
        }
    }
    // (the same across its start)
    let mut a = from;
    while n - a >= 3 {
        if ring[a].0 == ring[n - 1].0 || ring[a].0 == ring[n - 2].0 {
            n -= 1;
        } else if ring[a + 1].0 == ring[n - 1].0 {
            a += 1;
        } else {
            break;
        }
    }
    if n - a < 3 {
        ring.truncate(from);
    } else {
        ring.truncate(n);
        ring.drain(from..a);
    }
}

/// Closes the parts `made` of `cells` (cell c's are `start[c]..start[c + 1]`) along their
/// cuts; a part with nothing left has no corners. `busy`: the cells where something cuts: the
/// parts of the others change only where they meet one.
pub(super) fn close(cells: Cells, src: &[Src], made: &mut [Cut], start: &[usize], busy: &[bool]) {
    let Cells { nx, nz, .. } = cells;
    let near = |c: &usize| {
        let (i, k) = (c % nx, c / nx);
        let (i, k) = (
            i.saturating_sub(1)..(i + 2).min(nx),
            k.saturating_sub(1)..(k + 2).min(nz),
        );
        k.into_iter().any(|k| i.clone().any(|i| busy[k * nx + i]))
    };
    let mut nodes = Nodes {
        cells,
        all: Vec::new(),
        of: vec![Vec::new(); nx * nz],
    };
    // Each part's corners as nodes, all of them before a side is asked what lies on it.
    let mut parts: Vec<(usize, usize, std::ops::Range<usize>)> = Vec::new();
    let mut corners: Vec<(u32, f64)> = Vec::new();
    for c in (0..nx * nz).filter(near) {
        for j in start[c]..start[c + 1] {
            let Cut::Part { p, .. } = &made[j] else {
                continue;
            };
            let from = corners.len();
            for v in p {
                corners.push((nodes.node(c, [v[0], v[2]]), v[1]));
            }
            parts.push((j, c, from..corners.len()));
        }
    }
    // Each side with what lies on it, at the height the part has there.
    let mut rings: Vec<(u32, f64)> = Vec::with_capacity(2 * corners.len());
    let mut mid = Vec::new();
    for (_, c, at) in &mut parts {
        let from = rings.len();
        let ring = &corners[at.clone()];
        for (i, &u) in ring.iter().enumerate() {
            let v = ring[(i + 1) % ring.len()];
            rings.push(u);
            if u.0 == v.0 {
                continue;
            }
            mid.clear();
            nodes.between(*c, u.0, v.0, &mut mid);
            let [a, b] = [u.0, v.0].map(|n| nodes.all[n as usize].at);
            for &n in &mid {
                let (s, _) = beside(a, b, nodes.all[n as usize].at);
                rings.push((n, u.1 + s * (v.1 - u.1)));
            }
        }
        trim(&mut rings, from);
        *at = from..rings.len();
    }
    for [a, b] in runs_on(src) {
        let (p, q, g) = ([a[0], a[2]], [b[0], b[2]], EDGE_MERGE);
        let bb = bbox(&[p, q]);
        for c in nodes.over([bb[0] - g, bb[1] + g, bb[2] - g, bb[3] + g]) {
            for &n in &nodes.of[c] {
                let (s, off) = beside(p, q, nodes.all[n as usize].at);
                if off <= g {
                    nodes.all[n as usize].on = Some(a[1] + s * (b[1] - a[1]));
                }
            }
        }
    }
    let rank = |c: &Cut| match c {
        Cut::Part { of, .. } => src[*of].rank,
        _ => 0,
    };
    for (j, _, at) in &parts {
        for &(n, y) in &rings[at.clone()] {
            nodes.touch(n, rank(&made[*j]), y);
        }
    }
    for (j, _, at) in parts {
        let r = rank(&made[j]);
        let Cut::Part { p, .. } = &mut made[j] else {
            continue;
        };
        p.clear();
        p.extend(rings[at].iter().map(|&(n, y)| {
            let q = nodes.all[n as usize].at;
            [q[0], nodes.height(n, r, y), q[1]]
        }));
    }
}
