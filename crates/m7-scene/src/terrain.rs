//! The roads of a baked scene as geometry: each ribbon a chain of cross-sections (centre,
//! unit right normal, height, gradient, widths, crossfall), located by inverting the ruled
//! quad between two sections, a uniform cell index giving the starting quad. What stands
//! where, and at what height, is the scene's one world (`one_world`), built from these.

use crate::format::{flags, Cover, CoverGrid, Grid, Patch, RoadKind, RoadSample, Scene, StructKind};
use m7_physics::{Ground, Moisture, SoilKind, Terrain};
use std::sync::atomic::{AtomicBool, Ordering};

/// Half width of the railway's formation (a road's embankment fades out before it) [m].
pub const RAIL_HALF: f64 = 3.5;
/// Shortest fade of a road's embankment beside the railway [m].
pub const RAIL_FADE: f64 = 6.0;
/// Rail top above the track's formation level (as `bake::railway::RAIL_TOP`) [m].
pub const RAIL_TOP: f64 = 0.60;
/// A level crossing: the track's centre line through it with the rails' tops' level
/// (x, y, z), extended `XING_EXT` m past the asphalt both ways; the road crossed, the
/// crossing's centre, the road's direction there, its asphalt half widths, bounding box
/// of its reach (x0, x1, z0, z1).
#[derive(Clone, Debug)]
pub struct Crossing {
    pub pts: Vec<[f64; 3]>,
    pub road: usize,
    pub centre: [f64; 2],
    pub road_dir: [f64; 2],
    pub hw: [f64; 2],
    pub bb: [f64; 4],
}

/// Within this distance of a tunnel portal a road whose embankment would fade over the
/// track is held by a vertical retaining wall at its formation edge instead [m].
/// How far a street's strips reach past its formation, and a road's banks [m].
pub const STREET_BLEND: f64 = 6.0;
pub const BLEND1: f64 = 24.0;
const XING_HALF: f64 = 3.0;
const XING_EXT: f64 = 6.0;
pub const PORTAL_APPROACH: f64 = 40.0;
/// Rounding of the crown (the |d| kink) [m].
const CROWN_ROUND: f64 = 0.5;
/// The gravel verge lies this much below the asphalt edge, reached over `VERGE_EDGE` m.
pub const VERGE_DROP: f64 = 0.04;
pub const VERGE_EDGE: f64 = 0.4;
/// Paint: edge and centre line width [m] and their friction.
pub const LINE_W: f64 = 0.15;
pub const PAINT_MU: f64 = 0.9;
pub const VERGE_MU: f64 = 0.6;
/// Centre-line dash pattern (Italian extra-urban roads: 4.5 m line, 7.5 m gap).
pub const DASH: f64 = 4.5;
pub const DASH_PERIOD: f64 = 12.0;
/// Kerb face width of raised islands [m] (a square kerb with rounded arrises).
pub const KERB_EDGE: f64 = 0.03;
/// Kerb of a pavement (`RoadSample::kerb`, `Patch::kerb`): its upstand above the asphalt
/// edge [m] and the width of its rounded arris [m] (the face rises over this with a
/// smoothstep: near vertical, finite slope for the tyre's enveloping contact).
pub const KERB_UP: f64 = 0.12;
pub const KERB_CHAMFER: f64 = 0.03;
/// Friction of stone setts / paving stones and of a pavement top, relative to dry asphalt.
pub const STONE_MU: f64 = 0.85;
pub const PAVEMENT_MU: f64 = 0.8;
/// A square's paving (`paint::SQUARE`, `PAVEMENT`, `SETTS`) starts this far past a street's
/// asphalt edge [m]: the junction surface is drawn so, and the tyres feel a square paved in
/// setts as stone from there.
pub const SQUARE_EDGE: f64 = 0.3;
/// Sett joints: depth [m] and spacing along / across the street [m].
pub const SETT_JOINT: f64 = 0.003;
pub const SETT_PITCH: [f64; 2] = [0.14, 0.11];
/// Most ribbons that can reach one point.
pub const MAX_HITS: usize = 8;
pub const NO_GAP: u16 = u16::MAX;
/// How far past its own ends a bridge group member's deck may reach (to the group's
/// common end lines, skewed against the member) [m].
const GROUP_SKEW: f64 = 12.0;
const NO_PATCH: u16 = u16::MAX;

/// Paved shoulder outside the edge line, from the asphalt half width.
pub fn shoulder(hw: f64) -> f64 {
    (hw - 3.6).clamp(0.25, 1.5)
}

#[inline]
fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    c0: [f64; 2],
    dc: [f64; 2],
    n0: [f64; 2],
    dn: [f64; 2],
    s0: f64,
    len: f64,
    /// Per-quad constants of `invert`: -cross(dc, dn) and cross(dc, n0).
    a: f64,
    k: f64,
}

#[inline]
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

impl Seg {
    fn new(c0: [f64; 2], dc: [f64; 2], n0: [f64; 2], dn: [f64; 2], s0: f64, len: f64) -> Seg {
        Seg { c0, dc, n0, dn, s0, len, a: -cross(dc, dn), k: cross(dc, n0) }
    }

    /// t of point `p` in this quad's ruled parameterisation (unbounded; d: `d_at`).
    #[inline]
    fn invert_t(&self, p: [f64; 2]) -> f64 {
        let q = [p[0] - self.c0[0], p[1] - self.c0[1]];
        let a = self.a;
        let b = cross(q, self.dn) - self.k;
        let c = cross(q, self.n0);
        let t = if a.abs() < 1e-12 * b.abs().max(1e-300) || a == 0.0 {
            if b.abs() < 1e-300 {
                0.0
            } else {
                -c / b
            }
        } else {
            let disc = b * b - 4.0 * a * c;
            if disc < 0.0 {
                -c / b
            } else {
                let r = disc.sqrt();
                let qq = -0.5 * (b + if b >= 0.0 { r } else { -r });
                let t1 = qq / a;
                let t2 = if qq != 0.0 { c / qq } else { t1 };
                if (t1 - 0.5).abs() <= (t2 - 0.5).abs() {
                    t1
                } else {
                    t2
                }
            }
        };
        t
    }

    #[inline]
    fn d_at(&self, p: [f64; 2], t: f64) -> f64 {
        let r = [p[0] - self.c0[0] - t * self.dc[0], p[1] - self.c0[1] - t * self.dc[1]];
        let n = [self.n0[0] + t * self.dn[0], self.n0[1] + t * self.dn[1]];
        (r[0] * n[0] + r[1] * n[1]) / (n[0] * n[0] + n[1] * n[1])
    }
}

/// Interpolated cross-section parameters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lateral {
    pub hw: [f64; 2],
    pub verge: f64,
    pub crown: f64,
    pub slope: f64,
    pub median: f64,
    pub flags: u8,
    /// Kerbed pavement widths left / right (0 = none) and the carriageway surface class.
    pub pave: [f64; 2],
    pub surf: u8,
    /// Distance from the centre line at which the embankment has faded out, per side
    /// (less than `BLEND1` past the formation on the inside of tight curves, where the
    /// cross-sections of neighbouring sections would otherwise cross).
    pub lim: [f64; 2],
}

impl Lateral {
    /// Formation half width (asphalt + verge or kerbed pavement) on the side of `d`.
    #[inline]
    pub fn formation(&self, d: f64) -> f64 {
        let k = if d < 0.0 { 0 } else { 1 };
        self.hw[k] + self.verge.max(self.pave[k])
    }
    /// Kerbed pavement width on the side of `d` (0 = none).
    #[inline]
    pub fn pavement(&self, d: f64) -> f64 {
        self.pave[if d < 0.0 { 0 } else { 1 }]
    }
    #[inline]
    pub fn asphalt(&self, d: f64) -> f64 {
        if d < 0.0 {
            self.hw[0]
        } else {
            self.hw[1]
        }
    }
    /// Height of the cross-section relative to the centre-line height.
    #[inline]
    pub fn offset(&self, d: f64) -> f64 {
        let a = d.abs() - self.asphalt(d);
        let drop = if a <= 0.0 {
            0.0
        } else if self.pavement(d) > 0.0 {
            -KERB_UP * smoothstep(a / KERB_CHAMFER)
        } else {
            VERGE_DROP * smoothstep(a / VERGE_EDGE)
        };
        -self.crown * ((d * d + CROWN_ROUND * CROWN_ROUND).sqrt() - CROWN_ROUND) + self.slope * d - drop
    }
    /// Retaining wall on the side of `d`.
    #[inline]
    pub fn wall(&self, d: f64) -> bool {
        self.flags & if d < 0.0 { flags::WALL_LEFT } else { flags::WALL_RIGHT } != 0
    }
}

/// A structure on a ribbon, as the runtime sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub s: [f64; 2],
    pub kind: StructKind,
    pub half: [f64; 2],
    pub height: f64,
    /// Index into `Scene::structures`.
    pub index: usize,
}

impl RoadRt {
    /// The first gap (in `gaps` order) with s[0] < s < s[1]: of the gaps starting before
    /// `s` (a prefix, sorted by start), the first whose end is past `s`, which is where the
    /// running maximum of the ends first passes `s`.
    #[inline]
    fn gap_at(&self, s: f64) -> Option<usize> {
        let n = self.gaps.partition_point(|g| g.s[0] < s);
        let k = self.gap_end[..n].partition_point(|&e| e <= s);
        (k < n && s < self.gaps[k].s[1]).then_some(k)
    }
}

struct RoadRt {
    samples: Vec<RoadSample>,
    segs: Vec<Seg>,
    /// Per section: `Lateral::lim`.
    lim: Vec<[f64; 2]>,
    /// Bridges and tunnels (culverts do not cut the formation), sorted by station.
    gaps: Vec<Gap>,
    /// Per gap: the largest end station of it and the gaps before it.
    gap_end: Vec<f64>,
    /// Largest formation half width plus the blend distance.
    reach: f64,
    /// A street of a drivable area (`RoadKind::Street`).
    street: bool,
    /// Per gap: for a member of a bridge group, the group deck's frame and end lines
    /// (origin, unit axis, first and last end line along it): a point is on the deck
    /// between the two common end lines, whatever station its projection has (a member's
    /// own end, square to it, is skewed against them).
    group_ends: Vec<Option<([f64; 2], [f64; 2], f64, f64)>>,
    /// The gaps with `group_ends` set, ascending (what a lookup outside every gap scans).
    grouped: Vec<u32>,
}

/// A point located on a road: segment, quad parameter, distance along, lateral offset,
/// distance beyond the road's end (0 unless past the first / last section or into a
/// bridge or tunnel; then `s` is that end), the cross-section there, and the structure
/// the raw station falls in (`gap`, with `raw` = (segment, t, station) unclamped).
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub road: usize,
    pub seg: usize,
    pub t: f64,
    pub s: f64,
    pub d: f64,
    pub beyond: f64,
    pub lat: Lateral,
    pub gap: u16,
    pub raw: (usize, f64, f64),
}

impl PartialEq for Hit {
    fn eq(&self, o: &Hit) -> bool {
        self.road == o.road && self.seg == o.seg && self.t == o.t && self.d == o.d && self.beyond == o.beyond
    }
}

/// A ribbon's edge-line pieces in its junction sections (`SceneTerrain::edge_paint`).
#[derive(Default)]
struct EdgePaint {
    /// Station where each piece starts (outside junction sections: one piece per section).
    start: Vec<f64>,
    /// Per side (left, right): whether the piece is painted.
    shown: [Vec<bool>; 2],
}

/// What the ground is at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Asphalt,
    Paint,
    Verge,
    /// Kerb or top of a raised island.
    Island,
    /// Stone setts / paving stones (a street's carriageway).
    Stone,
    /// Top of a kerbed pavement.
    Pavement,
    Ground(Cover),
}

impl Surface {
    /// The soil of this surface when it gives way under a tyre, wet or dry; `None` for
    /// ground taken as rigid. Beach sand is sand; scrub, woodland and orchards stand on a
    /// sandy loam; wetland on clay, deep mud when wet. Dry grass (meadows, bare earth,
    /// tracks: the bake's default land) is firm ground with its friction scale: car tyres
    /// on dry grass over hard ground slide at 0.36-0.38 of their load in published
    /// locked-wheel tests (see `Cover::mu`) and sink by millimetres, so it behaves as
    /// rubber on a firm surface with a peak and a lower sliding value, not as a tilled soil
    /// sheared to failure (on that loam the grip at a driver's slips came out at
    /// 0.13-0.37 of the load, snow's level). Wet grass is soaked ground and takes the wet
    /// loam, as before (a choice: the published wet values, 0.21-0.24, are for water
    /// sprayed on hard ground, not for a soaked field). Scrub, woodland and orchards stay
    /// on the loam (a choice, flagged: tilled orchard earth and the litter under scrub
    /// and trees are taken as soft; no car figure was found for them). Gravel and shingle
    /// (river beds, gravel roads), railway ballast, verges, rock and every paved surface
    /// are rigid with their friction scale: no Bekker values are tabled for coarse
    /// gravel, and a bed of crushed stone or shingle carries a car tyre's 150-250 kPa
    /// with a sinkage of millimetres, so its effect on a car is its friction (a
    /// choice, flagged). The open sea is left rigid as before.
    pub fn soil_of(self, m: Moisture) -> Option<SoilKind> {
        let wet = m == Moisture::Wet;
        match self {
            Surface::Ground(Cover::Sand) => Some(if wet { SoilKind::WetSand } else { SoilKind::DrySand }),
            Surface::Ground(Cover::Grass) => wet.then_some(SoilKind::WetLoam),
            Surface::Ground(Cover::Scrub | Cover::Trees | Cover::Orchard) => Some(if wet { SoilKind::WetLoam } else { SoilKind::SandyLoam }),
            Surface::Ground(Cover::Wetland) => Some(if wet { SoilKind::Mud } else { SoilKind::Clay }),
            _ => None,
        }
    }

    /// What a tyre meets on this surface, wet or dry: its friction and its soil.
    pub fn ground(self, m: Moisture) -> Ground {
        match self.soil_of(m) {
            Some(k) => Ground::loose(self.mu(), k.soil()),
            None => Ground::rigid(self.mu()),
        }
    }

    pub fn mu(self) -> f64 {
        match self {
            Surface::Asphalt => 1.0,
            Surface::Paint => PAINT_MU,
            Surface::Verge => VERGE_MU,
            Surface::Island => 0.5,
            Surface::Stone => STONE_MU,
            Surface::Pavement => PAVEMENT_MU,
            Surface::Ground(c) => c.mu(),
        }
    }
}

#[cfg(test)]
mod water_shore_tests {
    use super::*;

    /// Each cell takes the highest water within `WATER_SHORE` of it, none beyond.
    #[test]
    fn levels_spread_to_the_shore() {
        let (nx, nz) = (20, 12);
        let mut h = vec![0f32; nx * nz];
        h[5 * nx + 3] = 1.0;
        h[5 * nx + 12] = 2.0;
        let cells = crate::lattice::Dense { x0: 0.0, z0: 0.0, cell: 60.0, nx, nz, h };
        let waters = [crate::format::Water { name: "low".into(), level: 65.0 }, crate::format::Water { name: "high".into(), level: 570.0 }];
        let s = water_shore(&cells, &waters);
        let r = (WATER_SHORE / 60.0).round() as usize;
        assert_eq!(s[5 * nx + 3], 65.0);
        assert_eq!(s[(5 - r) * nx + 3 - r.min(3)], 65.0);
        assert!(s[(5 + r + 1) * nx + 3].is_nan());
        // Between the two, within reach of both: the higher one.
        assert_eq!(s[5 * nx + 8], 570.0);
        assert_eq!(s[5 * nx + 12 + r], 570.0);
        assert!(s[5 * nx + 12 + r + 1].is_nan());
        assert!(water_shore(&crate::lattice::Dense::default(), &waters).is_empty());
    }
}

struct PatchRt {
    p: Patch,
}

/// How far from a lake or reservoir its level still counts as the water nearby
/// (`SceneTerrain::water_near`) [m].
pub const WATER_SHORE: f64 = 240.0;

/// Per water cell the level of the highest water body within `WATER_SHORE` (NaN = none):
/// the levels spread over the cells around them, rows then columns (a square reach).
fn water_shore(cells: &crate::lattice::Dense, waters: &[crate::format::Water]) -> Vec<f32> {
    if cells.is_empty() {
        return Vec::new();
    }
    let (nx, nz) = (cells.nx, cells.nz);
    let r = (WATER_SHORE / cells.cell).round() as usize;
    let level = |id: f32| if id == 0.0 { f32::NAN } else { waters[id as usize - 1].level as f32 };
    let mut a: Vec<f32> = cells.h.iter().map(|&id| level(id)).collect();
    let mut b = vec![f32::NAN; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            b[k * nx + i] = (i.saturating_sub(r)..=(i + r).min(nx - 1)).map(|j| a[k * nx + j]).fold(f32::NAN, f32::max);
        }
    }
    for k in 0..nz {
        for i in 0..nx {
            a[k * nx + i] = (k.saturating_sub(r)..=(k + r).min(nz - 1)).map(|j| b[j * nx + i]).fold(f32::NAN, f32::max);
        }
    }
    a
}

/// The scene's things that stand in the world (`one_world::add_standing`).
pub struct Things {
    pub rails: Vec<crate::format::Line3>,
    pub barriers: Vec<crate::format::Line3>,
    pub railway: Vec<crate::format::Line3>,
    pub minor: Vec<crate::format::Line3>,
}

pub struct SceneTerrain {
    /// Level crossings (`Crossing`): the ground off the asphalt is kept at or below the
    /// rails' tops across the track's formation.
    xings: Vec<Crossing>,
    grid: Grid,
    cover: CoverGrid,
    roads: Vec<RoadRt>,
    patches: Vec<PatchRt>,
    /// Each road's own number and its whole road's ends (`road_piece`).
    pieces: Vec<crate::format::RoadPiece>,
    /// Per road, per sample: a junction section (`junction_sections`), made on first use.
    jsec: Vec<std::sync::OnceLock<Vec<bool>>>,
    /// Per road: its edge lines' 0.5 m pieces in junction sections (`edge_paint`), made on
    /// first use.
    epaint: Vec<std::sync::OnceLock<EdgePaint>>,
    sea_level: f64,
    waters: Vec<crate::format::Water>,
    /// Which water body lies where (`Scene::water`).
    water: crate::lattice::Dense,
    /// Per cell of `water`: the level of the highest water body within `WATER_SHORE` of
    /// it (NaN = none), made at load.
    water_shore: Vec<f32>,
    ix0: f64,
    iz0: f64,
    icell: f64,
    inx: usize,
    inz: usize,
    start: Vec<u32>,
    items: Vec<(u16, u32)>,
    cell_patch: Vec<u16>,
    /// The patch a cell held before `cell_patch` took it (two patches' rectangles in one
    /// index cell): looked at where the other does not reach.
    cell_patch2: Vec<u16>,
    /// Wet ground (see `set_moisture`).
    wet: AtomicBool,
    near: SampleIndex,
    /// What stands in the world (`one_world`): the scene's own lists.
    things: Things,
    /// The world's pieces (`one_world`).
    world: crate::one_world::World,
    /// Per structure: the index of its bridge group (`Scene::bridge_groups`), or `u32::MAX`.
    bridge_group: Vec<u32>,
}

impl std::fmt::Debug for SceneTerrain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SceneTerrain")
    }
}

/// Per road, a bounding-box tree over runs of consecutive open (not CLOSED) samples, for
/// exact nearest-sample queries: a query only opens the boxes that can still hold a
/// sample nearer than the best so far, whatever the distance to the road.
struct SampleIndex {
    roads: Vec<SampleTree>,
}

/// Nodes in depth-first order; a node's children are `k + 1` and `right`. Leaves cover
/// `open[lo..hi]` (at most `LEAF` samples).
struct SampleTree {
    open: Vec<u32>,
    pts: Vec<[f64; 2]>,
    nodes: Vec<SampleNode>,
}

#[derive(Clone, Copy)]
struct SampleNode {
    bb: [f64; 4],
    lo: u32,
    hi: u32,
    /// Second child (0 for a leaf).
    right: u32,
}

impl SampleTree {
    const LEAF: usize = 8;

    fn new(samples: &[RoadSample]) -> SampleTree {
        let open: Vec<u32> = (0..samples.len() as u32).filter(|&i| samples[i as usize].flags & flags::CLOSED == 0).collect();
        let pts: Vec<[f64; 2]> = open.iter().map(|&i| samples[i as usize].p).collect();
        let mut t = SampleTree { open, pts, nodes: Vec::new() };
        if !t.open.is_empty() {
            t.build(0, t.open.len());
        }
        t
    }

    fn build(&mut self, lo: usize, hi: usize) -> usize {
        let mut bb = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
        for p in &self.pts[lo..hi] {
            bb = [bb[0].min(p[0]), bb[1].max(p[0]), bb[2].min(p[1]), bb[3].max(p[1])];
        }
        let k = self.nodes.len();
        self.nodes.push(SampleNode { bb, lo: lo as u32, hi: hi as u32, right: 0 });
        if hi - lo > Self::LEAF {
            let mid = lo + (hi - lo) / 2;
            self.build(lo, mid);
            let r = self.build(mid, hi);
            self.nodes[k].right = r as u32;
        }
        k
    }

    /// Lower bound of the squared distance from (x, z) to the samples in node `k` (never
    /// above the distance computed for any of them: rounding is monotonic).
    #[inline]
    fn bound(&self, k: usize, x: f64, z: f64) -> f64 {
        let b = &self.nodes[k].bb;
        let dx = (b[0] - x).max(x - b[1]).max(0.0);
        let dz = (b[2] - z).max(z - b[3]).max(0.0);
        dx * dx + dz * dz
    }

    /// The nearest open sample to (x, z) within squared distance `limit` (inclusive):
    /// (d², sample index), the lowest index among equally near samples (as a linear scan).
    fn nearest(&self, x: f64, z: f64, limit: f64) -> Option<(f64, usize)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best: Option<(f64, usize)> = None;
        let mut stack = [0u32; 64];
        let mut n = 0;
        let bound0 = self.bound(0, x, z);
        if bound0 > limit {
            return None;
        }
        stack[0] = 0;
        n += 1;
        while n > 0 {
            n -= 1;
            let k = stack[n] as usize;
            let cut = best.map_or(limit, |b| b.0);
            if self.bound(k, x, z) > cut {
                continue;
            }
            let node = self.nodes[k];
            if node.right == 0 {
                for j in node.lo as usize..node.hi as usize {
                    let p = self.pts[j];
                    let d2 = (p[0] - x).powi(2) + (p[1] - z).powi(2);
                    let i = self.open[j] as usize;
                    if d2 <= limit && best.is_none_or(|b| d2 < b.0 || (d2 == b.0 && i < b.1)) {
                        best = Some((d2, i));
                    }
                }
                continue;
            }
            // Nearer child last (popped first).
            let (a, b) = (k + 1, node.right as usize);
            let (ba, bb) = (self.bound(a, x, z), self.bound(b, x, z));
            let (first, second) = if ba <= bb { (a, b) } else { (b, a) };
            stack[n] = second as u32;
            stack[n + 1] = first as u32;
            n += 2;
        }
        best
    }
}

impl SampleIndex {
    fn new(roads: &[RoadRt]) -> SampleIndex {
        SampleIndex { roads: roads.iter().map(|r| SampleTree::new(&r.samples)).collect() }
    }
}

impl SceneTerrain {
    pub fn new(scene: &Scene) -> SceneTerrain {
        let mut roads = Vec::new();
        // The railway's formation beside a road: the road's embankment fades out before it
        // (a road and the track side by side on the coast each keep their own level).
        // (each road's own number and the whole road's ends: a part's as its file has them, a
        // whole scene's worked out here, the same numbers)
        let pieces = if scene.world.roads.len() == scene.roads.len() { scene.world.roads.clone() } else { crate::world::whole_pieces(scene) };
        for (ri, r) in scene.roads.iter().enumerate() {
            let ss = &r.samples;
            let segs: Vec<Seg> = ss
                .windows(2)
                .map(|w| {
                    Seg::new(w[0].p, [w[1].p[0] - w[0].p[0], w[1].p[1] - w[0].p[1]], w[0].n, [w[1].n[0] - w[0].n[0], w[1].n[1] - w[0].n[1]], w[0].s, w[1].s - w[0].s)
                })
                .collect();
            let street = r.kind == RoadKind::Street;
            let form = |s: &RoadSample, k: usize| s.hw[k] + s.verge.max(s.kerb[k]);
            // (a part's road is a piece of a whole road: its widest formation and its first
            // section's length are the whole road's, `format::RoadPiece`, so the piece gets
            // the same surface)
            let reach = pieces[ri].half + if street { STREET_BLEND } else { BLEND1 };
            let mut lim = inner_limits(ss, pieces[ri].ds0);
            if street {
                for (l, s) in lim.iter_mut().zip(ss) {
                    for k in 0..2 {
                        l[k] = l[k].min(form(s, k) + STREET_BLEND);
                    }
                }
            }
            let mut gaps: Vec<Gap> = scene
                .structures
                .iter()
                .enumerate()
                .filter(|(_, st)| st.road as usize == ri && st.kind != StructKind::Culvert)
                .map(|(index, st)| Gap { s: [st.s[0].min(st.s[1]), st.s[0].max(st.s[1])], kind: st.kind, half: st.half, height: st.height, index })
                .collect();
            gaps.sort_by(|a, b| a.s[0].total_cmp(&b.s[0]));
            let gap_end = gaps.iter().scan(f64::NEG_INFINITY, |m, g| {
                *m = m.max(g.s[1]);
                Some(*m)
            }).collect();
            roads.push(RoadRt { lim, samples: ss.clone(), segs, group_ends: vec![None; gaps.len()], grouped: Vec::new(), gaps, gap_end, reach, street });
        }
        let patches: Vec<PatchRt> = scene.patches.iter().map(|p| PatchRt { p: p.clone() }).collect();
        // Cell index: for each cell, the segment of each road nearest the cell centre among
        // those whose reach overlaps the cell (at most MAX_HITS roads, nearest first).
        let icell = 8.0;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut boxes: Vec<(usize, usize, [f64; 4])> = Vec::new();
        for (ri, r) in roads.iter().enumerate() {
            let last = r.segs.len() - 1;
            for (i, s) in r.segs.iter().enumerate() {
                let e = r.reach;
                let mut xs = vec![s.c0[0], s.c0[0] + s.dc[0]];
                let mut zs = vec![s.c0[1], s.c0[1] + s.dc[1]];
                let c1 = [s.c0[0] + s.dc[0], s.c0[1] + s.dc[1]];
                let n1 = [s.n0[0] + s.dn[0], s.n0[1] + s.dn[1]];
                for (c, n) in [(s.c0, s.n0), (c1, n1)] {
                    for k in [-1.0, 1.0] {
                        xs.push(c[0] + k * e * n[0]);
                        zs.push(c[1] + k * e * n[1]);
                    }
                }
                // Past the ends the embankment continues for BLEND1 + formation.
                if i == 0 || i == last {
                    let (c, n, sign) = if i == 0 { (s.c0, s.n0, -1.0) } else { (c1, n1, 1.0) };
                    let tng = [n[1], -n[0]];
                    for k in [-1.0, 1.0] {
                        xs.push(c[0] + sign * e * tng[0] + k * e * n[0]);
                        zs.push(c[1] + sign * e * tng[1] + k * e * n[1]);
                    }
                }
                let bb = [
                    xs.iter().copied().fold(f64::INFINITY, f64::min),
                    xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    zs.iter().copied().fold(f64::INFINITY, f64::min),
                    zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                ];
                lo = [lo[0].min(bb[0]), lo[1].min(bb[2])];
                hi = [hi[0].max(bb[1]), hi[1].max(bb[3])];
                boxes.push((ri, i, bb));
            }
        }
        for p in &patches {
            lo = [lo[0].min(p.p.x0), lo[1].min(p.p.z0)];
            hi = [hi[0].max(p.p.x0 + p.p.cell * (p.p.nx - 1) as f64), hi[1].max(p.p.z0 + p.p.cell * (p.p.nz - 1) as f64)];
        }
        // (nothing to index; a world tile with no road may still hold a junction patch's
        // edge: then the index covers the patch)
        if boxes.is_empty() && patches.is_empty() {
            lo = [0.0, 0.0];
            hi = [1.0, 1.0];
        }
        // (in a world scene the cells lie on whole multiples of the cell in the frame, so
        // a tile's cells are the whole area's)
        if scene.world.frame.is_some() {
            lo = [(lo[0] / icell).floor() * icell, (lo[1] / icell).floor() * icell];
        }
        let inx = (((hi[0] - lo[0]) / icell).ceil() as usize).max(1);
        let inz = (((hi[1] - lo[1]) / icell).ceil() as usize).max(1);
        // Per cell: (road, segment, distance², last segment of the pass) best per road.
        let mut best: Vec<Vec<(u16, u32, f64, u32)>> = vec![Vec::new(); inx * inz];
        // Every covering segment first (see below).
        let mut street_raw: Vec<Vec<(u16, u32, f64)>> = vec![Vec::new(); inx * inz];
        for &(ri, i, bb) in &boxes {
            let s = &roads[ri].segs[i];
            let mid = [s.c0[0] + 0.5 * s.dc[0], s.c0[1] + 0.5 * s.dc[1]];
            let i0 = ((bb[0] - lo[0]) / icell).floor().max(0.0) as usize;
            let i1 = (((bb[1] - lo[0]) / icell).floor() as usize).min(inx - 1);
            let k0 = ((bb[2] - lo[1]) / icell).floor().max(0.0) as usize;
            let k1 = (((bb[3] - lo[1]) / icell).floor() as usize).min(inz - 1);
            for ix in i0..=i1 {
                for iz in k0..=k1 {
                    let cx = lo[0] + (ix as f64 + 0.5) * icell;
                    let cz = lo[1] + (iz as f64 + 0.5) * icell;
                    let d2 = (cx - mid[0]).powi(2) + (cz - mid[1]).powi(2);
                    street_raw[iz * inx + ix].push((ri as u16, i as u32, d2));
                }
            }
        }
        // A road may pass a cell more than once (a loop round a block, the two legs of a
        // hairpin): one entry per pass, its segment nearest the cell's centre, where a pass
        // is a local minimum of that distance along the road standing out by 3 m (or a
        // run of consecutive segments of its own). A walk from one leg of a hairpin can end
        // on that leg and miss the point on the other: the nearer of the passes found wins
        // at lookup. (With one entry per road and cell, the leg nearest the cell's centre
        // gave the ground between a hairpin's legs its embankment cell by cell: faces of up
        // to 5 m on the 8 m cell lines at the route's hairpin at km 1.)
        const PROMINENCE: f64 = 3.0;
        for (cell, raw) in best.iter_mut().zip(&street_raw) {
            let mut j = 0;
            while j < raw.len() {
                // One run: same road, consecutive segments.
                let mut k = j + 1;
                while k < raw.len() && raw[k].0 == raw[j].0 && raw[k].1 <= raw[k - 1].1 + 2 {
                    k += 1;
                }
                let run = &raw[j..k];
                let mut min = (f64::INFINITY, 0usize);
                let mut max = f64::NEG_INFINITY;
                let mut falling = true;
                for (q, e) in run.iter().enumerate() {
                    let d = e.2.sqrt();
                    if falling {
                        if d < min.0 {
                            min = (d, q);
                        } else if d > min.0 + PROMINENCE {
                            let m = run[min.1];
                            cell.push((m.0, m.1, m.2, m.1));
                            falling = false;
                            max = d;
                        }
                    } else if d > max {
                        max = d;
                    } else if d < max - PROMINENCE {
                        falling = true;
                        min = (d, q);
                    }
                }
                if falling {
                    let m = run[min.1];
                    cell.push((m.0, m.1, m.2, m.1));
                }
                j = k;
            }
        }
        let mut start = Vec::with_capacity(inx * inz + 1);
        let mut items = Vec::new();
        for cell in &mut best {
            start.push(items.len() as u32);
            // Priority order (road index), at most MAX_HITS of the nearest.
            if cell.len() > MAX_HITS {
                cell.sort_by(|a, b| a.2.total_cmp(&b.2));
                cell.truncate(MAX_HITS);
            }
            cell.sort_by_key(|e| (e.0, e.1));
            items.extend(cell.iter().map(|e| (e.0, e.1)));
        }
        start.push(items.len() as u32);
        let mut cell_patch = vec![NO_PATCH; inx * inz];
        let mut cell_patch2 = vec![NO_PATCH; inx * inz];
        for (pi, p) in patches.iter().enumerate() {
            let p = &p.p;
            let i0 = ((p.x0 - lo[0]) / icell).floor().max(0.0) as usize;
            let i1 = (((p.x0 + p.cell * (p.nx - 1) as f64 - lo[0]) / icell).floor() as usize).min(inx - 1);
            let k0 = ((p.z0 - lo[1]) / icell).floor().max(0.0) as usize;
            let k1 = (((p.z0 + p.cell * (p.nz - 1) as f64 - lo[1]) / icell).floor() as usize).min(inz - 1);
            for iz in k0..=k1 {
                for ix in i0..=i1 {
                    let c = iz * inx + ix;
                    if cell_patch[c] != NO_PATCH {
                        cell_patch2[c] = cell_patch[c];
                    }
                    cell_patch[c] = pi as u16;
                }
            }
        }
        let mut t = SceneTerrain {
            pieces,
            xings: Vec::new(),
            grid: scene.grid.clone(),
            cover: scene.cover.clone(),
            patches,
            jsec: (0..roads.len()).map(|_| std::sync::OnceLock::new()).collect(),
            epaint: (0..roads.len()).map(|_| std::sync::OnceLock::new()).collect(),
            sea_level: scene.sea_level,
            waters: scene.waters.clone(),
            water: scene.water.clone(),
            water_shore: water_shore(&scene.water, &scene.waters),
            ix0: lo[0],
            iz0: lo[1],
            icell,
            inx,
            inz,
            start,
            items,
            cell_patch,
            cell_patch2,
            wet: AtomicBool::new(false),
            near: SampleIndex::new(&roads),
            things: Things { rails: scene.rails.clone(), barriers: scene.barriers.clone(), railway: scene.railway.clone(), minor: scene.minor.clone() },
            world: {
                let l = &scene.grid.fine;
                crate::one_world::World::new(l.x0, l.x0 + l.cell * (l.nx - 1) as f64, l.z0, l.z0 + l.cell * (l.nz - 1) as f64, &scene.rails)
            },
            roads,
            bridge_group: {
                let mut v = vec![u32::MAX; scene.structures.len()];
                for (gi, g) in scene.bridge_groups.iter().enumerate() {
                    for &k in g {
                        if let Some(x) = v.get_mut(k as usize) {
                            *x = gi as u32;
                        }
                    }
                }
                v
            },
        };
        // The bridge groups' end lines (`RoadRt::group_ends`).
        for (gi, g) in scene.bridge_groups.iter().enumerate() {
            let g: Vec<usize> = g.iter().map(|&k| k as usize).collect();
            if g.iter().any(|&k| k >= scene.structures.len() || scene.structures[k].road as usize >= t.roads.len()) {
                continue;
            }
            let gd = crate::bake::structures::group_deck(&scene.roads, &scene.structures, &g);
            if gd.secs.len() < 2 {
                continue;
            }
            let (a0, a1) = (gd.secs[0].0 - 0.02, gd.secs[gd.secs.len() - 1].0 + 0.02);
            for r in t.roads.iter_mut() {
                for (k, gp) in r.gaps.iter().enumerate() {
                    if t.bridge_group.get(gp.index).is_some_and(|&x| x as usize == gi) {
                        r.group_ends[k] = Some((gd.o, gd.u, a0, a1));
                    }
                }
            }
        }
        for r in t.roads.iter_mut() {
            r.grouped = (0..r.gaps.len()).filter(|&k| r.group_ends[k].is_some()).map(|k| k as u32).collect();
        }
        t.xings = t.find_crossings(scene);
        t
    }

    /// The level crossings: runs of track points on a road's asphalt at grade (off any
    /// structure, more than 35 degrees to the road, the rails' tops within 0.25 m of its
    /// surface - as the baker holds them), each extended `XING_EXT` m both ways.
    fn find_crossings(&self, scene: &Scene) -> Vec<Crossing> {
        let mut out = Vec::new();
        for l in &scene.railway {
            let n = l.pts.len();
            let on: Vec<Option<(usize, [f64; 2], [f64; 2])>> = (0..n)
                .map(|i| {
                    let p = l.pts[i];
                    let (a, b) = (l.pts[i.saturating_sub(1)], l.pts[(i + 1).min(n - 1)]);
                    let dl = (b[0] - a[0]).hypot(b[2] - a[2]).max(1e-9);
                    let dir = [(b[0] - a[0]) / dl, (b[2] - a[2]) / dl];
                    self.hits(p[0], p[2]).into_iter().flatten().find_map(|h| {
                        let sn = self.roads[h.road].samples[h.seg].n;
                        let ok = h.beyond == 0.0
                            && h.gap == NO_GAP
                            && h.d.abs() < h.lat.asphalt(h.d)
                            && (sn[1] * dir[0] - sn[0] * dir[1]).abs() < 0.82
                            && (self.plane(&h) - (p[1] + RAIL_TOP)).abs() < 0.25;
                        ok.then_some((h.road, [sn[1], -sn[0]], h.lat.hw))
                    })
                })
                .collect();
            let mut i = 0;
            while i < n {
                let Some((road, road_dir, hw)) = on[i] else {
                    i += 1;
                    continue;
                };
                let mut j = i;
                while j + 1 < n && on[j + 1].is_some() {
                    j += 1;
                }
                let k = (XING_EXT / 2.0).ceil() as usize;
                let (a, b) = (i.saturating_sub(k), (j + k).min(n - 1));
                let pts: Vec<[f64; 3]> = l.pts[a..=b].iter().map(|p| [p[0], p[1] + RAIL_TOP, p[2]]).collect();
                let c = l.pts[(i + j) / 2];
                let r = XING_HALF + 8.0;
                let bb = [
                    pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min) - r,
                    pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max) + r,
                    pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min) - r,
                    pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max) + r,
                ];
                out.push(Crossing { pts, road, centre: [c[0], c[2]], road_dir, hw, bb });
                i = j + 1;
            }
        }
        out
    }

    /// The level crossings.
    pub fn crossings(&self) -> &[Crossing] {
        &self.xings
    }

    /// Dry (the default) or wet ground: picks the soils off the road (`soil_of`). Applies
    /// at once to every ground query. A replay is exact only with the moisture it was
    /// driven in.
    pub fn set_moisture(&self, m: Moisture) {
        self.wet.store(m == Moisture::Wet, Ordering::Relaxed);
    }
    pub fn moisture(&self) -> Moisture {
        if self.wet.load(Ordering::Relaxed) {
            Moisture::Wet
        } else {
            Moisture::Dry
        }
    }
    pub fn sea_level(&self) -> f64 {
        self.sea_level
    }
    /// Whether the scene has a sea (`format::NO_SEA`).
    pub fn has_sea(&self) -> bool {
        self.sea_level > crate::format::NO_SEA + 1.0
    }
    /// The scene's lakes and reservoirs.
    pub fn waters(&self) -> &[crate::format::Water] {
        &self.waters
    }
    /// Which water body lies where: per cell 0, or 1 + its index in `waters` (empty when
    /// there are none).
    pub fn water_cells(&self) -> &crate::lattice::Dense {
        &self.water
    }
    fn water_cell(&self, x: f64, z: f64) -> Option<usize> {
        let w = &self.water;
        if w.is_empty() {
            return None;
        }
        let (fi, fk) = (((x - w.x0) / w.cell).round(), ((z - w.z0) / w.cell).round());
        (fi >= 0.0 && fk >= 0.0 && (fi as usize) < w.nx && (fk as usize) < w.nz).then(|| fk as usize * w.nx + fi as usize)
    }
    /// The level of the lake or reservoir over (x, z), if its cell is under one (the
    /// cells are coarse: at a shore ask the land cover whether a point is in the water).
    pub fn water_at(&self, x: f64, z: f64) -> Option<f64> {
        let id = self.water.h[self.water_cell(x, z)?] as usize;
        (id != 0).then(|| self.waters[id - 1].level)
    }
    /// The level of the highest lake or reservoir within [`WATER_SHORE`] of (x, z): the
    /// water whose shore a point is on, or that it is in.
    pub fn water_near(&self, x: f64, z: f64) -> Option<f64> {
        let l = self.water_shore[self.water_cell(x, z)?];
        (!l.is_nan()).then_some(l as f64)
    }
    pub fn grid(&self) -> &Grid {
        &self.grid
    }
    pub fn road_count(&self) -> usize {
        self.roads.len()
    }
    pub fn samples(&self, road: usize) -> &[RoadSample] {
        &self.roads[road].samples
    }
    /// Road `road` as a piece of its whole road: the whole road's own number
    /// (`world::road_keys`, the seed of its looks and its roughness), its stations and the
    /// number of this piece's first sample along it. The same road says the same in a whole
    /// scene and in every scene brick, so what is drawn along it by these is the same too.
    pub fn road_piece(&self, road: usize) -> &crate::format::RoadPiece {
        &self.pieces[road]
    }
    /// The number along the whole road of sample `i` of road `road` (`road_piece`).
    pub fn sample_no(&self, road: usize, i: usize) -> usize {
        self.pieces[road].first as usize + i
    }
    pub fn road_length(&self, road: usize) -> f64 {
        let s = &self.roads[road].samples;
        s[s.len() - 1].s - s[0].s
    }
    /// The bridge group (`Scene::bridge_groups`) structure `index` belongs to, if any.
    pub fn bridge_group(&self, index: usize) -> Option<usize> {
        self.bridge_group.get(index).filter(|&&g| g != u32::MAX).map(|&g| g as usize)
    }

    pub fn gaps(&self, road: usize) -> &[Gap] {
        &self.roads[road].gaps
    }
    pub fn patches(&self) -> impl Iterator<Item = &Patch> {
        self.patches.iter().map(|p| &p.p)
    }

    pub fn cover_at(&self, x: f64, z: f64) -> Cover {
        self.cover.at(x, z)
    }

    /// Segment and quad parameter at station `s` (clamped).
    #[inline]
    pub fn seg_at(&self, ri: usize, s: f64) -> (usize, f64) {
        let r = &self.roads[ri];
        let n = r.segs.len();
        let s0 = r.samples[0].s;
        let step = (r.samples[n].s - s0) / n as f64;
        let mut i = (((s - s0) / step).floor().max(0.0) as usize).min(n - 1);
        while i > 0 && r.segs[i].s0 > s {
            i -= 1;
        }
        while i + 1 < n && r.segs[i + 1].s0 <= s {
            i += 1;
        }
        let sg = &r.segs[i];
        (i, ((s - sg.s0) / sg.len.max(1e-12)).clamp(0.0, 1.0))
    }

    /// Walk from segment `i` of road `ri` to the quad containing `p`; `limit` drops hits
    /// beyond the embankment reach.
    fn walk(&self, ri: usize, mut i: usize, p: [f64; 2], limit: bool) -> Option<Hit> {
        let r = &self.roads[ri];
        let last = r.segs.len() - 1;
        let mut dir = 0i32;
        let mut t;
        let mut n = 0;
        loop {
            t = r.segs[i].invert_t(p);
            n += 1;
            if n > 200 {
                break;
            }
            if t < 0.0 && i > 0 && dir <= 0 {
                i -= 1;
                dir = -1;
            } else if t > 1.0 && i < last && dir >= 0 {
                i += 1;
                dir = 1;
            } else {
                break;
            }
        }
        // A street's walk stuck between two segments (the point past where the sections of a
        // tight bend cross, seen from the far side of the bend): the segment within 15 that
        // holds the point with the smallest offset, if any.
        if r.street && (t < 0.0 || t > 1.0) && !((t < 0.0 && i == 0) || (t > 1.0 && i == last)) {
            let mut best: Option<(f64, usize, f64)> = None;
            for j in i.saturating_sub(15)..=(i + 15).min(last) {
                let tj = r.segs[j].invert_t(p);
                if (0.0..=1.0).contains(&tj) {
                    let dj = r.segs[j].d_at(p, tj).abs();
                    if best.is_none_or(|b| dj < b.0) {
                        best = Some((dj, j, tj));
                    }
                }
            }
            if let Some((_, j, tj)) = best {
                (i, t) = (j, tj);
            }
        }
        let seg = &r.segs[i];
        let mut beyond = 0.0;
        let d;
        if t < 0.0 || t > 1.0 {
            let tc = t.clamp(0.0, 1.0);
            let at_end = (t < 0.0 && i == 0) || (t > 1.0 && i == last);
            let c = [seg.c0[0] + tc * seg.dc[0], seg.c0[1] + tc * seg.dc[1]];
            let nn = [seg.n0[0] + tc * seg.dn[0], seg.n0[1] + tc * seg.dn[1]];
            let q = [p[0] - c[0], p[1] - c[1]];
            d = q[0] * nn[0] + q[1] * nn[1];
            if at_end {
                // (An end attached inside another road keeps its embankment cone: the
                // junction patch there replaces the composition anyway, and the cone keeps
                // the ground continuous across the end line.)
                let tng = [nn[1], -nn[0]];
                beyond = (q[0] * tng[0] + q[1] * tng[1]).abs();
            }
            t = tc;
        } else {
            d = seg.d_at(p, t);
        }
        let s = seg.s0 + t * seg.len;
        let raw = (i, t, s);
        let mut hit = Hit { road: ri, seg: i, t, s, d, beyond, lat: Lateral::default(), gap: NO_GAP, raw };
        // Inside a bridge or tunnel: the formation stops at the structure's ends.
        if !r.gaps.is_empty() {
            let mut gi = r.gap_at(s);
            // (a bridge group's member: on the deck between the group's common end lines)
            let between = |e: &([f64; 2], [f64; 2], f64, f64)| {
                let a = (p[0] - e.0[0]) * e.1[0] + (p[1] - e.0[1]) * e.1[1];
                a >= e.2 && a <= e.3
            };
            if let Some(g) = gi {
                if r.group_ends[g].as_ref().is_some_and(|e| !between(e)) {
                    gi = None;
                }
            } else if !r.grouped.is_empty() {
                // (the first such gap in index order, as a scan of all the gaps would find)
                gi = r.grouped.iter().map(|&g| g as usize).find(|&g| r.group_ends[g].as_ref().is_some_and(|e| s > r.gaps[g].s[0] - GROUP_SKEW && s < r.gaps[g].s[1] + GROUP_SKEW && between(e)));
            }
            if let Some(g) = gi {
                let gp = &r.gaps[g];
                let end = if s - gp.s[0] < gp.s[1] - s { gp.s[0] } else { gp.s[1] };
                let (si, st) = self.seg_at(ri, end);
                hit.seg = si;
                hit.t = st;
                hit.s = end;
                hit.beyond = hit.beyond.hypot(s - end);
                hit.gap = g as u16;
            }
        }
        if limit {
            // `lat.formation(d)` and `lat.fade(d).1` of the lateral below, without the rest.
            let side = if d < 0.0 { 0 } else { 1 };
            let (a, b) = (&r.samples[hit.seg], &r.samples[hit.seg + 1]);
            let l = |x: f64, y: f64| x + (y - x) * hit.t;
            let formation = l(a.hw[side], b.hw[side]) + l(a.verge, b.verge).max(l(a.kerb[side], b.kerb[side]));
            let u1 = (l(r.lim[hit.seg][side], r.lim[hit.seg + 1][side]) - formation).max(2.0).min(BLEND1);
            let u = (d.abs() - formation).max(0.0);
            // (hypot(u, 0) = u.)
            let out = if hit.beyond == 0.0 { u } else { u.hypot(hit.beyond) } > u1;
            let on_level = hit.gap != NO_GAP && d.abs() <= r.gaps[hit.gap as usize].half[(d >= 0.0) as usize];
            if out && !on_level {
                return None;
            }
        }
        hit.lat = self.lateral(ri, hit.seg, hit.t);
        Some(hit)
    }

    #[inline]
    fn cell(&self, x: f64, z: f64) -> Option<usize> {
        let fx = (x - self.ix0) / self.icell;
        let fz = (z - self.iz0) / self.icell;
        if fx < 0.0 || fz < 0.0 || fx >= self.inx as f64 || fz >= self.inz as f64 {
            return None;
        }
        Some(fz as usize * self.inx + fx as usize)
    }

    /// Locate (x, z) on every road whose reach covers it (priority order; at most
    /// `MAX_HITS`, None-padded).
    #[inline]
    pub fn hits(&self, x: f64, z: f64) -> [Option<Hit>; MAX_HITS] {
        let mut out = [None; MAX_HITS];
        if let Some(c) = self.cell(x, z) {
            self.hits_in(c, x, z, &mut out);
        }
        out
    }

    /// `hits` in cell `c` into `out` (all None on entry); written in place (a hit is large).
    #[inline]
    fn hits_in(&self, c: usize, x: f64, z: f64, out: &mut [Option<Hit>; MAX_HITS]) {
        let mut k = 0usize;
        let mut prev = u16::MAX;
        for &(ri, seg) in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
            let h = self.walk(ri as usize, seg as usize, [x, z], true);
            if ri == prev {
                // A second pass of the same street: keep the nearer.
                if let Some(h) = h {
                    let better = |a: &Hit, b: &Hit| {
                        let u = |q: &Hit| (q.d.abs() - q.lat.formation(q.d)).max(0.0).hypot(q.beyond);
                        u(a) < u(b) || (u(a) == u(b) && a.d.abs() < b.d.abs())
                    };
                    match k.checked_sub(1).and_then(|j| out[j].filter(|o| o.road == ri as usize).map(|o| (j, o))) {
                        Some((j, o)) => {
                            if better(&h, &o) {
                                out[j] = Some(h);
                            }
                        }
                        None => {
                            out[k] = Some(h);
                            k += 1;
                        }
                    }
                }
                continue;
            }
            prev = ri;
            out[k] = h;
            if out[k].is_some() {
                k += 1;
            }
        }
    }

    /// Locate (x, z) on one road (any distance within its reach).
    pub fn locate(&self, road: usize, x: f64, z: f64) -> Option<Hit> {
        self.hits(x, z).into_iter().flatten().find(|h| h.road == road)
    }

    /// Cross-section parameters at a quad parameter.
    #[inline]
    pub fn lateral(&self, ri: usize, seg: usize, t: f64) -> Lateral {
        let r = &self.roads[ri];
        let (a, b) = (&r.samples[seg], &r.samples[seg + 1]);
        let l = |x: f64, y: f64| x + (y - x) * t;
        Lateral {
            hw: [l(a.hw[0], b.hw[0]), l(a.hw[1], b.hw[1])],
            verge: l(a.verge, b.verge),
            crown: l(a.crown, b.crown),
            slope: l(a.slope, b.slope),
            median: l(a.median, b.median),
            flags: if t < 0.5 { a.flags } else { b.flags },
            pave: [l(a.kerb[0], b.kerb[0]), l(a.kerb[1], b.kerb[1])],
            surf: if t < 0.5 { a.surf } else { b.surf },
            lim: [l(r.lim[seg][0], r.lim[seg + 1][0]), l(r.lim[seg][1], r.lim[seg + 1][1])],
        }
    }

    /// Centre-line height (cubic Hermite between sections).
    #[inline]
    pub fn centre_y(&self, ri: usize, seg: usize, t: f64) -> f64 {
        let r = &self.roads[ri];
        let (a, b) = (&r.samples[seg], &r.samples[seg + 1]);
        let h = b.s - a.s;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * a.y + (t3 - 2.0 * t2 + t) * h * a.dy + (-2.0 * t3 + 3.0 * t2) * b.y + (t3 - t2) * h * b.dy
    }

    /// Point on road `ri` at quad (seg, t) and lateral offset d.
    #[inline]
    pub fn point(&self, ri: usize, seg: usize, t: f64, d: f64) -> [f64; 2] {
        let s = &self.roads[ri].segs[seg];
        [s.c0[0] + t * s.dc[0] + d * (s.n0[0] + t * s.dn[0]), s.c0[1] + t * s.dc[1] + d * (s.n0[1] + t * s.dn[1])]
    }

    /// The asphalt edges of the (non-street, open) ribbons near (x, z) at about height `y`
    /// (within 0.8 m; on a structure its level), other than `except`, whose edge passes within
    /// `reach` m of the point: each as a straight line `[a, b, c]` through the neighbourhood,
    /// `a x + b z + c <= 0` on the asphalt side. For cutting drawn cells exactly along the
    /// carriageways' edges. Rendering only.
    pub fn asphalt_edges(&self, x: f64, z: f64, y: f64, except: Option<usize>, reach: f64) -> Vec<[f64; 3]> {
        let hits = self.hits(x, z);
        let mut out: Vec<(usize, [f64; 3])> = Vec::new();
        for h in hits.iter().flatten() {
            if Some(h.road) == except || self.roads[h.road].street || (h.beyond > 0.0 && h.gap == NO_GAP) || out.iter().any(|o| o.0 == h.road) {
                continue;
            }
            let (seg, t, _) = h.raw;
            let lat = self.lateral(h.road, seg, t);
            if lat.flags & flags::CLOSED != 0 || (h.d.abs() - lat.asphalt(h.d)).abs() > reach {
                continue;
            }
            let yh = self.plane(h);
            if (yh - y).abs() > 0.8 {
                continue;
            }
            let side = if h.d < 0.0 { -1.0 } else { 1.0 };
            let e = side * lat.asphalt(h.d);
            let q = self.point(h.road, seg, t, e);
            let q2 = self.point(h.road, seg, t, e + side);
            let (nx, nz) = (q2[0] - q[0], q2[1] - q[1]);
            let l = nx.hypot(nz);
            if l < 1e-9 {
                continue;
            }
            let n = [nx / l, nz / l];
            out.push((h.road, [n[0], n[1], -(q[0] * n[0] + q[1] * n[1])]));
        }
        out.into_iter().map(|o| o.1).collect()
    }

    #[inline]
    fn patch_at(&self, c: usize, x: f64, z: f64) -> Option<usize> {
        // (an island or a kerb across the border of two patches: each part from the patch
        // whose rectangle holds it)
        [self.cell_patch[c], self.cell_patch2[c]]
            .into_iter()
            .find(|&pi| pi != NO_PATCH && self.patches[pi as usize].p.contains(x, z))
            .map(|pi| pi as usize)
    }

    /// Whether (x, z) lies on the asphalt of another (non-street, open) ribbon than `ri`
    /// within 0.8 m of the height of `ri`'s own asphalt there (lanes overlapping beside a
    /// node or on a shared deck; a ribbon passing over or under does not count). Rendering
    /// only.
    /// Per sample of ribbon `ri` (section i from sample i to i + 1): whether its
    /// carriageway overlaps another ribbon's asphalt at its height somewhere across its
    /// width (a junction area outside the baked patches: lanes fanning out beside a node
    /// or a deck), widened by 2 samples along the ribbon so the markings do not flicker
    /// on and off. There the ribbon's lane, centre and median markings are not painted, and
    /// its edge lines only where they lie on no other ribbon's asphalt (`paint_hidden`).
    pub fn junction_sections(&self, ri: usize) -> &[bool] {
        self.jsec[ri].get_or_init(|| {
            let ss = &self.roads[ri].samples;
            if self.roads[ri].street {
                return vec![false; ss.len()];
            }
            let raw: Vec<bool> = ss
                .iter()
                .map(|q| {
                    if q.flags & flags::CLOSED != 0 {
                        return false;
                    }
                    let (lo, hi) = (-q.hw[0] + 0.25, q.hw[1] - 0.25);
                    let n = ((hi - lo) / 1.0).ceil().max(1.0) as usize;
                    (0..=n).any(|k| {
                        let d = lo + (hi - lo) * k as f64 / n as f64;
                        let p = self.road_xy(ri, q.s, d);
                        self.on_other_asphalt(ri, p[0], p[1])
                    })
                })
                .collect();
            (0..ss.len()).map(|i| raw[i.saturating_sub(2)..(i + 3).min(ss.len())].iter().any(|&b| b)).collect()
        })
    }

    /// Whether a marking of ribbon `ri` at station `s` (an edge line with `edge`, else a
    /// lane, centre or median marking) through (x, z) is left unpainted: in a junction
    /// section, every lane / centre / median marking, and an edge line where it lies on
    /// another ribbon's asphalt. The one predicate for what is drawn and what the tyres
    /// feel as paint.
    pub fn paint_hidden(&self, ri: usize, s: f64, edge: bool, x: f64, z: f64) -> bool {
        let ss = &self.roads[ri].samples;
        let i = ss.partition_point(|q| q.s <= s).saturating_sub(1).min(ss.len().saturating_sub(1));
        if !self.junction_sections(ri).get(i).copied().unwrap_or(false) {
            return false;
        }
        if !edge {
            return true;
        }
        // (the side of the ribbon the point lies on)
        let (seg, t) = self.seg_at(ri, s);
        let (c, n) = (self.point(ri, seg, t, 0.0), self.point(ri, seg, t, 1.0));
        let side = ((x - c[0]) * (n[0] - c[0]) + (z - c[1]) * (n[1] - c[1]) >= 0.0) as usize;
        let ep = self.edge_paint(ri);
        let k = ep.start.partition_point(|&a| a <= s).saturating_sub(1);
        !ep.shown[side].get(k).copied().unwrap_or(true)
    }

    /// Ribbon `ri`'s edge lines in its junction sections, per 0.5 m piece (each section from
    /// sample to sample cut into equal pieces of at most 0.5 m, as drawn) and side: shown
    /// where the piece's middle lies on no other ribbon's asphalt at its height and no other
    /// ribbon owns the surface there (the outer edge of the carriageways' union), then gaps
    /// under `EDGE_GAP` between shown pieces closed and shown runs under `EDGE_STUB` between
    /// hidden ones (or a hidden run and the ribbon's end) dropped: where two ribbons run side
    /// by side their edges cross and part again, and the test alone left isolated stubs of
    /// edge line and short breaks in the outer edge (km 11.6).
    fn edge_paint(&self, ri: usize) -> &EdgePaint {
        const EDGE_GAP: f64 = 2.0;
        const EDGE_STUB: f64 = 3.0;
        self.epaint[ri].get_or_init(|| {
            let ss = &self.roads[ri].samples;
            let jn = self.junction_sections(ri);
            let mut ep = EdgePaint::default();
            let mut inj: Vec<bool> = Vec::new();
            let mut len: Vec<f64> = Vec::new();
            for i in 0..ss.len().saturating_sub(1) {
                let (s0, s1) = (ss[i].s, ss[i + 1].s);
                if !jn[i] {
                    ep.start.push(s0);
                    len.push(s1 - s0);
                    inj.push(false);
                    ep.shown[0].push(true);
                    ep.shown[1].push(true);
                    continue;
                }
                let n = ((s1 - s0) / 0.5).ceil().max(1.0) as usize;
                for k in 0..n {
                    let (sa, sb) = (s0 + (s1 - s0) * k as f64 / n as f64, s0 + (s1 - s0) * (k + 1) as f64 / n as f64);
                    ep.start.push(sa);
                    len.push(sb - sa);
                    inj.push(true);
                    for (side, sg) in [(0usize, -1.0), (1, 1.0)] {
                        let d = sg * (ss[i].hw[side] - shoulder(ss[i].hw[side]));
                        let p = self.road_xy(ri, 0.5 * (sa + sb), d);
                        let hidden = self.on_other_asphalt(ri, p[0], p[1]) || self.owner_road(p[0], p[1]).is_some_and(|o| o != ri);
                        ep.shown[side].push(!hidden);
                    }
                }
            }
            let m = ep.start.len();
            for v in ep.shown.iter_mut() {
                // Runs of equal state: (first, past the last).
                let runs = |v: &[bool]| {
                    let mut r = Vec::new();
                    let mut a = 0;
                    for b in 1..=m {
                        if b == m || v[b] != v[a] {
                            r.push((a, b));
                            a = b;
                        }
                    }
                    r
                };
                let rl = |a: usize, b: usize| len[a..b].iter().sum::<f64>();
                for (a, b) in runs(v) {
                    if !v[a] && a > 0 && b < m && rl(a, b) < EDGE_GAP {
                        v[a..b].iter_mut().for_each(|x| *x = true);
                    }
                }
                for (a, b) in runs(v) {
                    let bounded = (a == 0 || !v[a - 1]) && (b == m || !v[b]) && (a > 0 || b < m);
                    if v[a] && bounded && inj[a..b].iter().all(|&j| j) && rl(a, b) < EDGE_STUB {
                        v[a..b].iter_mut().for_each(|x| *x = false);
                    }
                }
            }
            ep
        })
    }

    pub fn on_other_asphalt(&self, ri: usize, x: f64, z: f64) -> bool {
        let hits = self.hits(x, z);
        let Some(y0) = hits.iter().flatten().filter(|h| h.road == ri).find_map(|h| self.asphalt_y(h, x, z)) else { return false };
        hits.iter().flatten().any(|o| o.road != ri && self.asphalt_y(o, x, z).is_some_and(|y| (y - y0).abs() < 0.8))
    }

    /// How many (non-street, open) ribbons have (x, z) on their asphalt within 0.8 m of the
    /// first one's height (2 or more: inside the union of overlapping carriageways).
    /// Rendering only.
    pub fn asphalt_ribbons(&self, x: f64, z: f64) -> usize {
        let hits = self.hits(x, z);
        let mut roads: Vec<usize> = Vec::new();
        let mut y0 = None;
        for o in hits.iter().flatten() {
            let Some(y) = self.asphalt_y(o, x, z) else { continue };
            if (y - *y0.get_or_insert(y)).abs() < 0.8 && !roads.contains(&o.road) {
                roads.push(o.road);
            }
        }
        roads.len()
    }

    /// Junction patch at (x, z) and its signed distance to the paved edge (negative paved),
    /// if the point is inside a patch.
    pub fn patch_sdf(&self, x: f64, z: f64) -> Option<(usize, f64)> {
        let c = self.cell(x, z)?;
        let pi = self.patch_at(c, x, z)?;
        let p = &self.patches[pi].p;
        Some((pi, p.sample(&p.sdf, x, z)))
    }

    /// Distance from (x, z) to the nearest road formation edge, negative inside a
    /// formation (in a junction patch: the paved edge plus a 1 m verge);
    /// `f64::INFINITY` away from every road (rendering: where the terrain mesh must stay
    /// below the road mesh).
    pub fn formation_gap(&self, x: f64, z: f64) -> f64 {
        let mut g = f64::INFINITY;
        for h in self.hits(x, z).iter().flatten() {
            if h.gap != NO_GAP {
                continue;
            }
            let u = h.d.abs() - h.lat.formation(h.d);
            let v = if h.beyond > 0.0 { u.max(0.0).hypot(h.beyond) } else { u };
            g = g.min(v);
        }
        if let Some((pi, sdf)) = self.patch_sdf(x, z) {
            let p = &self.patches[pi].p;
            let w = smoothstep(p.inset(x, z) / p.blend);
            let gp = sdf - 1.0;
            g = if g.is_finite() {
                g + (gp - g) * w
            } else if w > 0.5 {
                gp
            } else {
                g
            };
        }
        g
    }

    /// Whether road `ri` is a street of a drivable area.
    pub fn is_street(&self, ri: usize) -> bool {
        self.roads[ri].street
    }

    /// The plan point of road `road` at (s, d) (`road_point` without its height: asks
    /// nothing of the world).
    pub fn road_xy(&self, road: usize, s: f64, d: f64) -> [f64; 2] {
        let (seg, t) = self.seg_at(road, s);
        self.point(road, seg, t, d)
    }

    /// Point on a road at distance `s` (clamped) and lateral offset `d`, with the road's
    /// heading there (radians, game convention: 0 = +X, positive towards -Z) and the height
    /// of that road's own level there (the deck on a bridge, the floor in a tunnel).
    pub fn road_point(&self, road: usize, s: f64, d: f64) -> ([f64; 2], f64, f64) {
        let r = &self.roads[road];
        let (seg, t) = self.seg_at(road, s);
        let p = self.point(road, seg, t, d);
        let sg = &r.segs[seg];
        // Heading from the interpolated normal: continuous along the road.
        let n = [sg.n0[0] + t * sg.dn[0], sg.n0[1] + t * sg.dn[1]];
        let tng = [n[1], -n[0]];
        let yaw = (-tng[1]).atan2(tng[0]);
        let own = self.centre_y(road, seg, t) + self.lateral(road, seg, t).offset(d);
        (p, yaw, self.height_near_y(p[0], p[1], own + 0.3))
    }

    /// The road's own cross-section height at (s, d), without roughness, junction blending
    /// or embankments (the design surface).
    pub fn design_y(&self, road: usize, s: f64, d: f64) -> f64 {
        let (seg, t) = self.seg_at(road, s);
        self.centre_y(road, seg, t) + self.lateral(road, seg, t).offset(d)
    }

    /// Nearest open (not closed-off) section of road `ri` to (x, z): (s, lateral offset d,
    /// road heading yaw).
    pub fn nearest_on(&self, ri: usize, x: f64, z: f64) -> Option<(f64, f64, f64)> {
        let r = self.roads.get(ri)?;
        let (_, i) = self.near.roads[ri].nearest(x, z, f64::INFINITY)?;
        Some(Self::section_at(&r.samples[i], x, z))
    }

    fn section_at(s: &RoadSample, x: f64, z: f64) -> (f64, f64, f64) {
        let d = (x - s.p[0]) * s.n[0] + (z - s.p[1]) * s.n[1];
        let tng = [s.n[1], -s.n[0]];
        (s.s, d, (-tng[1]).atan2(tng[0]))
    }

    /// Linear-scan reference of [`nearest_on`] (tests).
    pub fn nearest_on_brute(&self, ri: usize, x: f64, z: f64) -> Option<(f64, f64, f64)> {
        let r = self.roads.get(ri)?;
        let mut best: Option<(f64, usize)> = None;
        for (i, s) in r.samples.iter().enumerate() {
            if s.flags & flags::CLOSED != 0 {
                continue;
            }
            let d2 = (s.p[0] - x).powi(2) + (s.p[1] - z).powi(2);
            if best.is_none_or(|b| d2 < b.0) {
                best = Some((d2, i));
            }
        }
        let (_, i) = best?;
        Some(Self::section_at(&r.samples[i], x, z))
    }

    /// Nearest road section to (x, z): (road, s, lateral offset d, road heading yaw). On a
    /// formation that road wins, else, of the roads passing within 60 m of the nearest
    /// open road point, the one with the smallest lateral offset at its nearest point.
    pub fn nearest_section(&self, x: f64, z: f64) -> Option<(usize, f64, f64, f64)> {
        if let Some(ri) = self.owner_road(x, z) {
            if let Some((s, d, yaw)) = self.nearest_on(ri, x, z) {
                return Some((ri, s, d, yaw));
            }
        }
        // The nearest open sample of any road (d0), then per road its nearest open sample
        // if within d0 + 60 m (d², index).
        let trees = &self.near.roads;
        let mut d02 = f64::INFINITY;
        for tr in trees {
            if let Some((d2, _)) = tr.nearest(x, z, d02) {
                d02 = d02.min(d2);
            }
        }
        let d0 = d02.sqrt();
        let reach = (d0 + 60.0) * (d0 + 60.0);
        // (Squared and rounded, `reach` may sit below a d² whose root is d0 + 60: widen it
        // a little and filter on the root as before.)
        let per: Vec<Option<(f64, usize)>> = trees.iter().map(|tr| tr.nearest(x, z, reach * (1.0 + 1e-9) + 1e-9)).collect();
        per.iter()
            .enumerate()
            .filter_map(|(ri, b)| b.filter(|b| b.0.sqrt() <= d0 + 60.0).map(|(_, i)| (ri, i)))
            .map(|(ri, i)| {
                let (s, d, yaw) = Self::section_at(&self.roads[ri].samples[i], x, z);
                (ri, s, d, yaw)
            })
            .min_by(|a, b| a.2.abs().total_cmp(&b.2.abs()))
    }
}

/// Per section and side, how far from the centre line the embankment may reach: 0.85 of
/// the radius on the inside of curves (the smallest within 30 m either side), unlimited
/// outside.
fn inner_limits(ss: &[RoadSample], ds0: f64) -> Vec<[f64; 2]> {
    let n = ss.len();
    let kappa: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b) = (&ss[i.saturating_sub(1)], &ss[(i + 1).min(n - 1)]);
            let ds = (b.s - a.s).max(1e-9);
            // Turning right (towards +n) rotates the normal clockwise in (x, z).
            let cross = a.n[0] * b.n[1] - a.n[1] * b.n[0];
            cross.asin() / ds
        })
        .collect();
    let lim_at = |i: usize, side: f64| {
        let k = side * kappa[i];
        if k > 1e-6 {
            0.85 / k
        } else {
            1e9
        }
    };
    let w = (30.0 / ds0.max(1e-9)).ceil() as usize;
    (0..n)
        .map(|i| {
            let r = i.saturating_sub(w)..(i + w + 1).min(n);
            let mut out = [1e9f64; 2];
            for j in r {
                out[0] = out[0].min(lim_at(j, -1.0));
                out[1] = out[1].min(lim_at(j, 1.0));
            }
            out
        })
        .collect()
}

impl SceneTerrain {
    /// Near a street (within its reach): the distance from (x, z) to the nearest street
    /// formation edge or, in a junction patch, the paved edge (negative inside); None away
    /// from every street. (Houses stand right at a street's edge; elsewhere
    /// `formation_gap` keeps things clear of the roads.)
    pub fn street_gap(&self, x: f64, z: f64) -> Option<f64> {
        let mut g: Option<f64> = None;
        for h in self.hits(x, z).iter().flatten() {
            if h.gap != NO_GAP || !self.roads[h.road].street {
                continue;
            }
            let u = h.d.abs() - h.lat.formation(h.d);
            let v = if h.beyond > 0.0 { u.max(0.0).hypot(h.beyond) } else { u };
            g = Some(g.map_or(v, |a| a.min(v)));
        }
        let g = g?;
        Some(match self.patch_sdf(x, z) {
            Some((_, sdf)) => g.min(sdf),
            None => g,
        })
    }

    /// The kerb height a junction patch adds at (x, z) (0 outside patches and kerbs).
    pub fn patch_kerb(&self, x: f64, z: f64) -> f64 {
        let Some(c) = self.cell(x, z) else { return 0.0 };
        let Some(pi) = self.patch_at(c, x, z) else { return 0.0 };
        let p = &self.patches[pi].p;
        if p.kerb.is_empty() {
            return 0.0;
        }
        let sdf = p.sample(&p.sdf, x, z);
        if sdf <= 0.0 {
            return 0.0;
        }
        p.sample(&p.kerb, x, z) * smoothstep(sdf / KERB_CHAMFER)
    }

    /// A road's own surface at a hit (its cross-section there).
    #[inline]
    pub fn plane(&self, h: &Hit) -> f64 {
        self.centre_y(h.road, h.seg, h.t) + h.lat.offset(h.d)
    }

    /// The road whose formation holds (x, z) (highest priority first).
    pub fn owner_road(&self, x: f64, z: f64) -> Option<usize> {
        self.hits(x, z).iter().flatten().find(|h| h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d)).map(|h| h.road)
    }

    /// Height of hit `h`'s asphalt if the point is on it (not beyond its ends).
    fn asphalt_y(&self, h: &Hit, _x: f64, _z: f64) -> Option<f64> {
        (h.beyond == 0.0 && h.d.abs() <= h.lat.asphalt(h.d) && !self.roads[h.road].street).then(|| self.plane(h))
    }

    /// The world's pieces.
    pub fn world(&self) -> &crate::one_world::World {
        &self.world
    }
    /// What stands in the world.
    pub fn things(&self) -> &Things {
        &self.things
    }
    /// How far road `ri`'s strips and banks reach from its centre line [m].
    pub fn road_reach(&self, ri: usize) -> f64 {
        self.roads[ri].reach
    }
    /// Whether station `s` of road `ri` is on a bridge or in a tunnel.
    pub fn in_structure(&self, ri: usize, s: f64) -> bool {
        self.roads[ri].gap_at(s).is_some()
    }

    /// The bridge or tunnel road `ri` is in at station `s`, if any.
    pub fn structure_at(&self, ri: usize, s: f64) -> Option<&Gap> {
        let r = &self.roads[ri];
        r.gap_at(s).map(|k| &r.gaps[k])
    }
}

impl Terrain for SceneTerrain {
    #[inline]
    fn height(&self, x: f64, z: f64) -> f64 {
        self.top(x, z)
    }
    fn mu_scale(&self, x: f64, z: f64) -> f64 {
        self.surface_at(x, z, f64::INFINITY).mu()
    }
    #[inline]
    fn height_near(&self, x: f64, z: f64, y: f64) -> f64 {
        self.height_near_y(x, z, y)
    }
    fn mu_near(&self, x: f64, z: f64, y: f64) -> f64 {
        self.surface_at(x, z, y).mu()
    }
    fn ground_near(&self, x: f64, z: f64, y: f64) -> Ground {
        self.surface_at(x, z, y).ground(self.moisture())
    }
}
