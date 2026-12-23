//! A baked real-road scene on screen, in the game's flat-shaded vertex-colour style:
//! terrain (fine near the road, coarse away from it), the road ribbons with their
//! markings, guard rails, end barriers, the railway, minor roads, trees and the sea.
//!
//! Every height comes from the same `SceneTerrain` the physics uses, so the drawn road is
//! the driven road. Meshes are cut into 128 m tiles so Bevy can cull what is off screen.

use crate::meshes::{cylinder, MeshBuilder};
use crate::scene::RoadScene;
use crate::world::WorldEntity;
use bevy::prelude::*;
use m7_scene::format::flags;
use m7_scene::terrain::{shoulder, DASH, DASH_PERIOD, LINE_W};
use m7_scene::{Cover, SceneTerrain};
use std::collections::BTreeMap;

const TILE: f64 = 128.0;
pub(crate) const PAINT_LIFT: f64 = 0.012;

pub(crate) const ASPHALT: [f32; 4] = [0.27, 0.28, 0.31, 1.0];
pub(crate) const VERGE: [f32; 4] = [0.55, 0.50, 0.42, 1.0];
pub(crate) const SKIRT: [f32; 4] = [0.42, 0.36, 0.28, 1.0];
pub(crate) const PAINT: [f32; 4] = [0.95, 0.95, 0.92, 1.0];
/// Stone setts and pavement slabs.
pub(crate) const STONE: [f32; 4] = [0.47, 0.46, 0.43, 1.0];
pub(crate) const PAVEMENT: [f32; 4] = [0.66, 0.64, 0.60, 1.0];
const POST: [f32; 4] = [0.45, 0.47, 0.50, 1.0];
/// Open sea: deep navy (Sentinel-2 true colour, 2025-04-11, 1-1.4 km off the coast here:
/// about (5, 19, 39) of 255 - the hue kept, brightened for the game's sun).
pub(crate) const SEA: [f32; 4] = [0.07, 0.29, 0.52, 1.0];
/// Layer (and draw group, alpha-blended over the sea plane) of the shallow-water band.
pub(crate) const LAYER_WATER: u8 = 12;

/// Layer of the roadside detail (grass tufts, small shrubs, delineator posts): drawn
/// near the car only, casts no shadow, none on `low`.
pub(crate) const LAYER_VERGE: u8 = 13;
/// Thin things drawn as open panels on purpose (guard rails, the contact wire, level
/// crossing signs and booms): drawn with layer 2 (`stream::layer_group`); a group of its
/// own only for the hole detector, which does not flag their back faces.
pub(crate) const LAYER_THIN: u8 = 17;
/// The minor roads' strip (`minor_road`): a group of its own (`stream::layer_group`) only
/// so that it casts no shadow (`stream::chunk_casts`). It is a mesh of its own in every
/// chunk already (indexed, `stream::merge_groups`), so the group adds no draw; lying 12 mm
/// on the drawn terrain, its shadow fell under the terrain's own, and casting it drew one
/// more mesh into every shadow cascade of every chunk with a track. Its own group also gives
/// it its own draw range: 200 m on `low` with the town work's look (`quality::Preset::range`),
/// which the old town's `low` triangle budget counts on.
pub(crate) const LAYER_MINOR: u8 = 18;
/// The minor roads' strip where it lies on the earth behind a wall (`minor_strip`): drawn
/// with the walls' range (`quality::Preset::range`), measured from the centre of its chunk's
/// walls' box (`stream::walls_centred`), so it is dropped with the earth of its own chunk
/// and no strip hangs there where the earth is not drawn (the strip on the terrain under
/// it, `LAYER_MINOR`, shows instead). Not exact where a segment's strip reaches onto the
/// earth of the next chunk (it is built with the chunk the segment starts in): that part
/// goes with the first chunk's walls, at a distance up to a chunk's width apart from its
/// own earth's. A group of its own (`stream::layer_group`): the walls' group casts
/// shadows, this one does not (`stream::chunk_casts`), as the rest of the strip. One more
/// mesh, indexed, in a chunk whose tracks cross such earth.
pub(crate) const LAYER_MINOR_EARTH: u8 = 19;

/// Whether a layer is one of the minor roads' strips (indexed, `build_chunk`).
pub(crate) fn is_minor_layer(layer: u8) -> bool {
    layer == LAYER_MINOR || layer == LAYER_MINOR_EARTH
}

/// Meshes by tile, one builder per (tile, layer). With `keep` set (building one streamed
/// chunk [x0, x1, z0, z1]) only geometry anchored inside it is kept, one builder per layer;
/// the rest goes to a scratch builder that is thrown away. With `split` too (the world
/// scene's picture bake, `world_bake`), what is kept goes to a builder per (S2 cell of its
/// anchor, layer), and the ground's triangles (`ground`) to a builder per layer, to be
/// clipped to the cells afterwards.
///
/// In split mode the terrain's plain grid triangles are kept as records, not triangles
/// (`take_grids`): the picture bake stores them so, and the game draws them with the same
/// function.
#[derive(Default)]
pub(crate) struct Tiles {
    map: BTreeMap<(i32, i32, u8), MeshBuilder>,
    keep: Option<[f64; 4]>,
    sink: MeshBuilder,
    split: Option<Split>,
    ground: BTreeMap<u8, MeshBuilder>,
    grids: Vec<GridPiece>,
}

/// `Tiles`' split mode: the frame's cells of `level` (all on `face`).
pub(crate) struct Split {
    pub frame: m7_scene::s2frame::S2Frame,
    pub face: u8,
    pub level: u8,
}

impl Tiles {
    pub(crate) fn chunk(keep: [f64; 4]) -> Tiles {
        Tiles {
            keep: Some(keep),
            ..Default::default()
        }
    }

    /// A chunk's square [x0, x1, z0, z1] built for the picture bake (see the type).
    pub(crate) fn split(keep: [f64; 4], split: Split) -> Tiles {
        Tiles {
            keep: Some(keep),
            split: Some(split),
            ..Default::default()
        }
    }

    /// The builder for the ground's own triangles (the terrain mesh, the shallow-water
    /// band) anchored at (x, z): `at` but in the split mode, where they are kept apart.
    pub(crate) fn ground(&mut self, x: f64, z: f64, layer: u8) -> &mut MeshBuilder {
        if self.split.is_none() {
            return self.at(x, z, layer);
        }
        let r = self.keep.expect("split mode has a square");
        if x < r[0] || x >= r[1] || z < r[2] || z >= r[3] {
            if self.sink.pos.len() > 30_000 {
                self.sink = MeshBuilder::new();
            }
            return &mut self.sink;
        }
        self.ground.entry(layer).or_insert_with(MeshBuilder::new)
    }

    /// The split mode's ground builders, by layer.
    pub(crate) fn take_ground(&mut self) -> BTreeMap<u8, MeshBuilder> {
        std::mem::take(&mut self.ground)
    }

    pub(crate) fn take_grids(&mut self) -> Vec<GridPiece> {
        std::mem::take(&mut self.grids)
    }

    pub(crate) fn at(&mut self, x: f64, z: f64, layer: u8) -> &mut MeshBuilder {
        // (debug: `M7_HIDE_LAYERS=1,13` draws nothing of those layers)
        static HIDDEN: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        if HIDDEN
            .get_or_init(|| {
                std::env::var("M7_HIDE_LAYERS")
                    .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
                    .unwrap_or_default()
            })
            .contains(&layer)
        {
            if self.sink.pos.len() > 30_000 {
                self.sink = MeshBuilder::new();
            }
            return &mut self.sink;
        }
        let k = match self.keep {
            Some(r) => {
                if x < r[0] || x >= r[1] || z < r[2] || z >= r[3] {
                    if self.sink.pos.len() > 30_000 {
                        self.sink = MeshBuilder::new();
                    }
                    return &mut self.sink;
                }
                match &self.split {
                    None => (0, 0, layer),
                    Some(sp) => {
                        let c = sp.frame.cell(x, z, sp.level);
                        assert_eq!(c.face, sp.face, "the picture bake handles one cube face");
                        (c.i as i32, c.j as i32, layer)
                    }
                }
            }
            None => ((x / TILE).floor() as i32, (z / TILE).floor() as i32, layer),
        };
        self.map.entry(k).or_insert_with(MeshBuilder::new)
    }

    /// Whether (x, z) is within `m` of the kept region (always without one).
    #[inline]
    pub(crate) fn near(&self, x: f64, z: f64, m: f64) -> bool {
        self.keep
            .is_none_or(|r| x >= r[0] - m && x < r[1] + m && z >= r[2] - m && z < r[3] + m)
    }

    /// Whether the box [x0, x1, z0, z1] comes within `m` of the kept region.
    #[inline]
    pub(crate) fn overlaps(&self, bb: [f64; 4], m: f64) -> bool {
        self.keep.is_none_or(|r| {
            bb[0] < r[1] + m && bb[1] >= r[0] - m && bb[2] < r[3] + m && bb[3] >= r[2] - m
        })
    }

    pub(crate) fn into_layers(self) -> impl Iterator<Item = ((i32, i32, u8), MeshBuilder)> {
        self.map.into_iter()
    }
}

/// The side of a stored terrain grid record's piece [m] (old picture bakes' `GridPiece`).
pub(crate) const PIECE_32: f64 = 32.0;

/// A terrain piece's grid triangles as an older picture bake stored them (no chunk makes
/// them now: the world's ground is drawn as triangles, `world_ground`): the piece's
/// corner, resolution and vertex heights, per triangle drawn its number and colour, and
/// its skirts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GridPiece {
    pub ax: f64,
    pub az: f64,
    pub res: f64,
    pub n: usize,
    pub hs: Vec<f32>,
    pub tris: Vec<(u32, [f32; 4])>,
    pub skirts: Vec<(u32, f32)>,
}

impl GridPiece {
    /// Triangle `idx`'s corners (world, f32) as the terrain mesh makes them.
    pub(crate) fn corners(&self, idx: u32) -> [Vec3; 3] {
        let (n, idx) = (self.n, idx as usize);
        let (cell, sub) = (idx / 2, idx % 2);
        let (i, k) = (cell % n, cell / n);
        let p = |i: usize, k: usize| v3(self.ax + i as f64 * self.res, self.hs[k * (n + 1) + i] as f64, self.az + k as f64 * self.res);
        let (a, bb, cc, d) = (p(i, k), p(i + 1, k), p(i + 1, k + 1), p(i, k + 1));
        if sub == 0 {
            [a, bb, cc]
        } else {
            [a, cc, d]
        }
    }

    /// One triangle, as `terrain_mesh_on` draws it.
    pub(crate) fn draw_one(&self, b: &mut MeshBuilder, idx: u32, colour: [f32; 4]) {
        let tri = self.corners(idx);
        let centre = (tri[0] + tri[1] + tri[2]) / 3.0;
        b.colour = colour;
        b.tri(tri[0], tri[1], tri[2], Some(centre - Vec3::Y));
    }

    /// The piece's skirts, as `terrain_mesh_on` draws them.
    pub(crate) fn draw_skirts(&self, b: &mut MeshBuilder) {
        let n = self.n;
        let p = |i: usize, k: usize| v3(self.ax + i as f64 * self.res, self.hs[k * (n + 1) + i] as f64, self.az + k as f64 * self.res);
        let c = [self.ax + 0.5 * PIECE_32, self.az + 0.5 * PIECE_32];
        let inside = v3(c[0], self.hs[(n / 2) * (n + 1) + n / 2] as f64 + 50.0, c[1]);
        b.colour = SKIRT;
        for &(seg, depth) in &self.skirts {
            let (k, e) = (seg as usize / n, seg as usize % n);
            let (pa, pb) = [(p(e, 0), p(e + 1, 0)), (p(e, n), p(e + 1, n)), (p(0, e), p(0, e + 1)), (p(n, e), p(n, e + 1))][k];
            let down = Vec3::Y * depth;
            b.quad(pa, pb, pb - down, pa - down, Some(inside));
        }
    }

    #[cfg(test)]
    pub(crate) fn draw(&self, b: &mut MeshBuilder) {
        for &(idx, c) in &self.tris {
            self.draw_one(b, idx, c);
        }
        self.draw_skirts(b);
    }
}


/// Bounding box [x0, x1, z0, z1] of 2-D points.
pub(crate) fn bbox2(pts: impl Iterator<Item = [f64; 2]>) -> [f64; 4] {
    pts.fold(
        [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].max(p[0]),
                b[2].min(p[1]),
                b[3].max(p[1]),
            ]
        },
    )
}

/// A world point as a mesh's vertex, measured from the thread's origin
/// (`meshes::origin`: the world's, except for a scene brick's pictures).
pub(crate) fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    let o = crate::meshes::origin();
    Vec3::new((x - o[0]) as f32, y as f32, (z - o[1]) as f32)
}

/// Small deterministic hash -> [0, 1).
pub(crate) fn hash(a: i64, b: i64) -> f32 {
    let mut h = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

pub(crate) fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        1.0,
    ]
}

pub(crate) fn shade(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, 1.0]
}

/// Colour of a terrain face (or of the ground strip beside a formation) with centre `c`:
/// the cover's ground colour and hillside detail; on a gore island enclosed by paving the
/// island's grass (like the verges and patch cells around it); in a hole or narrow seam
/// of the paving the paving.
pub(crate) fn terrain_colour(
    t: &SceneTerrain,
    scene: &m7_scene::Scene,
    c: Vec3,
    slope: f32,
    jit: f32,
    ylo: f32,
    yhi: f32,
) -> [f32; 4] {
    let (x, z) = (crate::meshes::wx(c.x), crate::meshes::wz(c.z));
    let base = cover_blend(&scene.cover, x, z);
    let c0 = hillside_detail(
        ground_colour(base, slope, c.y, jit),
        base,
        slope,
        x,
        z,
        ylo,
        yhi,
    );
    // A darker wet band on the beaches at the waterline (up to about 0.6 m over the sea).
    let beach = 1.0 - (dist3(base, cover_rgb(Cover::Sand)).min(dist3(base, cover_rgb(Cover::Ballast))) / 0.12).min(1.0);
    let above = c.y - water_level(t, x, z) as f32;
    let wet = beach * (1.0 - smooth01((above - 0.25) / 0.45)) * smooth01((above + 0.5) / 0.4);
    if wet > 0.0 {
        return mix(c0, [0.46, 0.43, 0.38, 1.0], 0.75 * wet);
    }
    c0
}

fn dist3(a: [f32; 4], b: [f32; 4]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Base colour of a ground cover.
pub(crate) fn cover_rgb(cover: Cover) -> [f32; 4] {
    match cover {
        Cover::Sea => [0.72, 0.66, 0.50, 1.0],
        // (The pebble beaches: very pale, nearly white, a little warm, as the owner's photos
        // of the beach west of Castel di Tusa's headland show.)
        Cover::Sand => [0.80, 0.77, 0.70, 1.0],
        // (Greens: darker and less yellow, towards the olive and forest greens of the
        // Sentinel-2 view of this coast - hillsides there about (37-47, 59-68, 33-34) of 255.)
        Cover::Grass => [0.52, 0.48, 0.33, 1.0],
        Cover::Scrub => [0.38, 0.40, 0.25, 1.0],
        Cover::Trees => [0.26, 0.39, 0.19, 1.0],
        // (Grey limestone and the dark rocks at the points.)
        Cover::Rock => [0.50, 0.49, 0.46, 1.0],
        // (Pale concrete and stone: yards, the seafront, car parks.)
        Cover::Paved => [0.62, 0.61, 0.58, 1.0],
        // (Also the coarse grey-brown sand low on the fishing beach below the castle.)
        Cover::Ballast => [0.52, 0.47, 0.42, 1.0],
        Cover::Orchard => [0.42, 0.48, 0.28, 1.0],
        Cover::Wetland => [0.38, 0.46, 0.30, 1.0],
        Cover::Gravel => [0.76, 0.73, 0.66, 1.0],
    }
}

/// Cover colour blended bilinearly between the 4 m cover cells (no blocky patches).
pub(crate) fn cover_blend(cg: &m7_scene::format::CoverGrid, x: f64, z: f64) -> [f32; 4] {
    let fx = (x - cg.x0) / cg.cell - 0.5;
    let fz = (z - cg.z0) / cg.cell - 0.5;
    let (i, k) = (fx.floor(), fz.floor());
    let (u, v) = ((fx - i) as f32, (fz - k) as f32);
    let at = |di: f64, dk: f64| {
        let (ii, kk) = (i + di, k + dk);
        let c = if ii < 0.0 || kk < 0.0 || ii >= cg.nx as f64 || kk >= cg.nz as f64 {
            Cover::Scrub
        } else {
            cg.class(ii as usize, kk as usize).unwrap_or_else(|| {
                cg.far_at(
                    cg.x0 + (ii as f64 + 0.5) * cg.cell,
                    cg.z0 + (kk as f64 + 0.5) * cg.cell,
                )
            })
        };
        cover_rgb(c)
    };
    let top = mix(at(0.0, 0.0), at(1.0, 0.0), u);
    let bot = mix(at(0.0, 1.0), at(1.0, 1.0), u);
    mix(top, bot, v)
}

/// Darker olive-and-scrub green of the hillsides (see `ground_colour`).
const HILL_GREEN: [f32; 4] = [0.26, 0.31, 0.18, 1.0];

/// How green a cover colour is (grass, scrub, orchard, wood: 1; sand, rock, paving: 0).
fn greenness(base: [f32; 4]) -> f32 {
    ((base[1] - base[2] - 0.10) / 0.12).clamp(0.0, 1.0)
}

pub(crate) fn smooth01(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How much of a hillside a face of a green cover is: 0 on flat ground (fields and the
/// coastal strip by the road keep their lighter colour) to 1 from about 30 % up.
fn hillness(base: [f32; 4], slope: f32) -> f32 {
    greenness(base) * smooth01((slope - 0.06) / 0.24)
}

/// Ground colour from a base colour, steepness and height.
pub(crate) fn ground_colour(base: [f32; 4], slope: f32, y: f32, jitter: f32) -> [f32; 4] {
    // Green covers on slopes: the darker, denser Mediterranean green of the hills (olive
    // groves, scrub) instead of the pale yellow-green of the flat fields.
    let c = mix(base, HILL_GREEN, 0.8 * hillness(base, slope));
    // Steep ground shows bare rock and earth; high ground gets a little drier.
    let rocky = ((slope - 0.7) / 0.8).clamp(0.0, 0.8);
    let c = mix(c, [0.56, 0.52, 0.46, 1.0], rocky);
    let c = mix(
        c,
        [0.58, 0.55, 0.40, 1.0],
        ((y - 150.0) / 500.0).clamp(0.0, 0.18),
    );
    shade(c, 0.93 + 0.14 * jitter)
}

/// Smooth value noise in [0, 1) on a `cell` m lattice (bilinear between hashed nodes).
pub(crate) fn value_noise(x: f64, z: f64, cell: f64, seed: i64) -> f32 {
    let (fx, fz) = (x / cell, z / cell);
    let (i, k) = (fx.floor(), fz.floor());
    let (u, v) = (smooth01((fx - i) as f32), smooth01((fz - k) as f32));
    let (i, k) = (i as i64, k as i64);
    let h = |a: i64, b: i64| hash(a * 7919 + seed, b * 104_729 - seed);
    let top = h(i, k) + (h(i + 1, k) - h(i, k)) * u;
    let bot = h(i, k + 1) + (h(i + 1, k + 1) - h(i, k + 1)) * u;
    top + (bot - top) * v
}

/// Terrace height step on the hillsides [m] and the share of it shown as a pale
/// dry-stone band.
const TERRACE_STEP: f32 = 3.6;
const TERRACE_BAND: f32 = 0.24;

/// Near-terrain detail on a hillside face (`ground_colour` already applied as `c`):
/// patches of dry ochre ground and darker scrub (40-60 m value noise), and on slopes of
/// about 15-45 % horizontal terracing, pale dry-stone bands every `TERRACE_STEP` of height
/// (the share of the face's height range inside a band, so faces of any size give the
/// same mean tint and no aliasing; with `y_hi` NaN, as the far field calls it, that mean
/// tint alone).
pub(crate) fn hillside_detail(
    c: [f32; 4],
    base: [f32; 4],
    slope: f32,
    x: f64,
    z: f64,
    y_lo: f32,
    y_hi: f32,
) -> [f32; 4] {
    let hill = hillness(base, slope);
    if hill <= 0.0 {
        return c;
    }
    let n = value_noise(x, z, 46.0, 11);
    let mut c = c;
    if n > 0.62 {
        c = mix(
            c,
            [0.55, 0.49, 0.31, 1.0],
            hill * 0.55 * smooth01((n - 0.62) / 0.14),
        );
    } else if n < 0.34 {
        c = shade(c, 1.0 - hill * 0.16 * smooth01((0.34 - n) / 0.12));
    }
    // Terraces where the slope suits them (and not everywhere: a 70 m noise picks them).
    let tw = smooth01((slope - 0.12) / 0.06) * (1.0 - smooth01((slope - 0.42) / 0.12));
    let pick = smooth01((value_noise(x, z, 70.0, 23) - 0.35) / 0.15);
    let w = hill * tw * pick;
    if w > 0.0 {
        // Coverage of the periodic band [0, band) in [y_lo, y_hi].
        if y_hi.is_nan() {
            // (far field: the mean tint of the bands, no stripes)
            return mix(c, [0.63, 0.59, 0.49, 1.0], w * 0.45 * TERRACE_BAND);
        }
        let (p, bw) = (TERRACE_STEP, TERRACE_STEP * TERRACE_BAND);
        let cum = |y: f32| (y / p).floor() * bw + ((y / p).fract() * p).min(bw);
        let cov = if y_hi - y_lo > 0.05 {
            (cum(y_hi) - cum(y_lo)) / (y_hi - y_lo)
        } else if ((y_lo / p).fract()) < TERRACE_BAND {
            1.0
        } else {
            0.0
        };
        c = mix(c, [0.63, 0.59, 0.49, 1.0], w * 0.45 * cov);
        // (the tread just above a band a little darker: the wall's shadow line)
        let cov2 = {
            let cum2 = |y: f32| cum(y - bw);
            if y_hi - y_lo > 0.05 {
                (cum2(y_hi) - cum2(y_lo)) / (y_hi - y_lo)
            } else {
                0.0
            }
        };
        c = shade(c, 1.0 - w * 0.10 * cov2);
    }
    c
}

/// Scene-wide data the chunk builders share (built once per scene).
pub(crate) struct Shared {
    rects: Vec<[f64; 4]>,
}

pub(crate) fn shared(t: &SceneTerrain, _scene: &m7_scene::Scene) -> Shared {
    Shared { rects: crate::junction_view::patch_rects(t) }
}

/// `low` geometry: the quality preset's switch for the hillside cover.
pub(crate) static LOW_GEOMETRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn low_geometry() -> bool {
    #[cfg(test)]
    if LOW_HERE.with(|c| c.get()) {
        return true;
    }
    if let Some(v) = LOW_SET.with(|c| c.get()) {
        return v;
    }
    LOW_GEOMETRY.load(std::sync::atomic::Ordering::Relaxed)
}

thread_local! {
    /// `low_geometry` on this thread while drawing a baked chunk's records (`with_low`).
    static LOW_SET: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Run `f` with `low_geometry` answering `low` on this thread.
pub(crate) fn with_low<R>(low: bool, f: impl FnOnce() -> R) -> R {
    let before = LOW_SET.with(|c| c.replace(Some(low)));
    let r = f();
    LOW_SET.with(|c| c.set(before));
    r
}

#[cfg(test)]
thread_local! {
    /// `LOW_GEOMETRY` for the current test thread only (other tests share the process).
    pub(crate) static LOW_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Size of a streamed chunk [m] (the world's piece, `m7_scene::one_world`).
pub const CHUNK: f64 = m7_scene::one_world::PIECE;

/// Layers whose entities get a visibility range (trees, buildings, walls, props).
pub(crate) fn layer_range(layer: u8) -> Option<f32> {
    match layer {
        3 => Some(650.0),
        6 | crate::parking::LAYER_VEHICLES | crate::parking::LAYER_VEHICLE_GLASS => Some(350.0),
        LAYER_VERGE => Some(160.0),
        crate::scenery_view::LAYER_MASONRY => Some(220.0),
        4 | 5 => Some(1100.0),
        _ => None,
    }
}

/// All meshes of chunk `key` (world [key.0 * CHUNK, +CHUNK) x [key.1 * CHUNK, +CHUNK)):
/// (layer, mesh with vertices relative to the chunk's corner, triangles).
///
/// Measured from the middle of the scene (`scene_origin`) while it is built.
pub(crate) fn build_chunk(
    road: &RoadScene,
    sh: &Shared,
    key: (i32, i32),
) -> Vec<(u8, Mesh, usize)> {
    crate::meshes::with_origin(scene_origin(road), || build_chunk_here(road, sh, key))
}

/// Where a scene's chunks and its far ground are built from (`meshes::with_origin`): the
/// middle of its fine ground, on a corner of the chunks' squares. A scene lies up to about
/// 200 km from the centre of its frame, a level-5 cell's, where an f32 number steps by
/// 16 mm; from here every one is within about 15 km (1 mm). One origin for the whole
/// scene, so a point two meshes share comes out the same in both.
pub(crate) fn scene_origin(road: &RoadScene) -> [f64; 2] {
    let g = road.terrain.grid();
    [(0.5 * (g.x0 + g.x_max()) / CHUNK).round() * CHUNK, (0.5 * (g.z0 + g.z_max()) / CHUNK).round() * CHUNK]
}

fn build_chunk_here(road: &RoadScene, sh: &Shared, key: (i32, i32)) -> Vec<(u8, Mesh, usize)> {
    let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let tiles = chunk_tiles(road, sh, key, Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]));
    let off = crate::meshes::to_f32(x0, z0);
    let off = Vec3::new(off[0], 0.0, off[1]);
    let mut out = Vec::new();
    // (debug: `M7_LAYER_TINT=1` draws each layer in a colour of its own, its own colours'
    // brightness kept: which mesh a face belongs to)
    static TINT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let tint = *TINT.get_or_init(|| std::env::var("M7_LAYER_TINT").is_ok_and(|v| v.trim() == "1"));
    // (the minor roads' layers last, indexed)
    let (minor, rest): (Vec<_>, Vec<_>) = tiles.into_layers().partition(|((_, _, layer), _)| is_minor_layer(*layer));
    for ((_, _, layer), mut b) in rest.into_iter().chain(minor) {
        if b.pos.is_empty() {
            continue;
        }
        if tint {
            tint_layer(&mut b, layer);
        }
        for p in &mut b.pos {
            p[0] -= off.x;
            p[2] -= off.z;
        }
        let n = b.pos.len() / 3;
        if is_minor_layer(layer) {
            out.push((layer, crate::meshes::indexed(&b, 0..n, None).0, n));
        } else {
            out.push((layer, b.build(), n));
        }
    }
    out
}

/// `M7_LAYER_TINT=1`: each layer in a colour of its own, its own colours' brightness kept.
fn tint_layer(b: &mut MeshBuilder, layer: u8) {
    const TINTS: [[f32; 3]; 8] = [
        [0.9, 0.2, 0.2],
        [0.2, 0.4, 0.95],
        [0.95, 0.9, 0.2],
        [0.2, 0.9, 0.3],
        [0.9, 0.3, 0.9],
        [0.2, 0.9, 0.9],
        [1.0, 0.6, 0.1],
        [0.6, 0.3, 0.1],
    ];
    let k = match layer {
        0 => 0,
        1 => 1,
        crate::junction_view::LAYER_JUNCTION => 2,
        crate::structures_view::LAYER_STRUCTURES => 3,
        crate::scenery_view::LAYER_WALLS => 4,
        crate::scenery_view::LAYER_MASONRY => 5,
        crate::scenery_view::LAYER_BUILDINGS => 6,
        _ => 7,
    };
    for c in &mut b.col {
        let l = 0.4 + 0.6 * (0.3 * c[0] + 0.6 * c[1] + 0.1 * c[2]);
        *c = [TINTS[k][0] * l, TINTS[k][1] * l, TINTS[k][2] * l, 1.0];
    }
}

/// Everything of chunk `key` drawn into `tiles` (world coordinates; `tiles` keeps what is
/// anchored in the chunk's square).
pub(crate) fn chunk_tiles(road: &RoadScene, sh: &Shared, key: (i32, i32), mut tiles: Tiles) -> Tiles {
    let t = road.terrain.as_ref();
    let scene = &road.scene;
    world_ground(&mut tiles, t, scene, key);
    for ri in 0..t.road_count() {
        paint(&mut tiles, t, ri, &sh.rects);
        if scene.roads.get(ri).is_some_and(|r| r.oneway) && t.is_street(ri) {
            oneway_arrows(&mut tiles, t, ri, &sh.rects);
        }
    }
    crate::junction_view::spawn_junctions(&mut tiles, scene, t);
    crate::structures_view::spawn_structures(&mut tiles, scene, t);
    let line_box = |pts: &[[f64; 3]]| bbox2(pts.iter().map(|p| [p[0], p[2]]));
    // (the guard rails are the world's faces that bend: `bent_view`)
    for l in &scene.barriers {
        if tiles.overlaps(line_box(&l.pts), 4.0) {
            barrier(&mut tiles, &l.pts);
        }
    }
    crate::course_view::draw(&mut tiles, road);
    tiles
}

/// The world's ground triangles of piece `key` as it holds them (`m7_scene::one_world`):
/// every triangle the piece draws that is not a thing standing on it, coloured by its
/// surface (the ground's by its cover, slope and height).
fn world_ground(tiles: &mut Tiles, t: &SceneTerrain, scene: &m7_scene::Scene, key: (i32, i32)) {
    use m7_scene::terrain::Surface;
    let Some(p) = t.piece(key) else { return };
    let (x0, z0) = (p.x0, p.z0);
    for q in p.tris.iter().filter(|q| q.own && !q.stands) {
        let v = q.p.map(|c| v3(c[0] as f64 + x0, c[1] as f64, c[2] as f64 + z0));
        let c = (v[0] + v[1] + v[2]) / 3.0;
        let (cx, cz) = (crate::meshes::wx(c.x), crate::meshes::wz(c.z));
        let jit = hash((cx * 2.0) as i64, (cz * 2.0) as i64);
        let slope = if q.plane[0].is_nan() { 9.0 } else { q.plane[0].hypot(q.plane[1]) };
        let colour = match q.surface {
            Surface::Asphalt | Surface::Paint => shade(ASPHALT, 0.97 + 0.06 * jit),
            Surface::Verge => shade(VERGE, 0.95 + 0.1 * jit),
            Surface::Island | Surface::Pavement => shade(PAVEMENT, 0.96 + 0.08 * jit),
            Surface::Stone => shade(STONE, 0.95 + 0.1 * jit),
            Surface::Ground(_) => {
                let ylo = v[0].y.min(v[1].y).min(v[2].y);
                let yhi = v[0].y.max(v[1].y).max(v[2].y);
                terrain_colour(t, scene, c, slope, jit, ylo, yhi)
            }
        };
        let b = tiles.ground(cx, cz, 0);
        b.colour = colour;
        if q.plane[0].is_nan() {
            // (an upright face, a step's: seen from both sides)
            b.tri(v[0], v[1], v[2], None);
            b.tri(v[0], v[2], v[1], None);
        } else {
            b.tri(v[0], v[1], v[2], Some(c - Vec3::Y));
        }
    }
}

/// The level of the water a point is by: the lake or reservoir within
/// `m7_scene::terrain::WATER_SHORE` of it, else the sea (far below everything in a scene
/// with none).
pub(crate) fn water_level(t: &SceneTerrain, x: f64, z: f64) -> f64 {
    t.water_near(x, z).unwrap_or(t.sea_level())
}

/// The surfaces of the scene's lakes and reservoirs, each flat at its own level, as
/// quads: inside the scene's grid over the land cover's water cells (4 m) and the cells
/// round them, outside it over the coarse water cells (`Scene::water`, 60 m). The quads
/// reach a cell past the water: the shore is where the ground rises through them. Inside
/// the grid's box, where the ground has no data (between two areas of scene bricks: the
/// grid of their joined header spans both) the coarse cells draw them, as outside it.
pub(crate) fn lake_quads(road: &RoadScene, sea: &mut MeshBuilder) -> usize {
    let t = road.terrain.as_ref();
    if t.waters().is_empty() {
        return 0;
    }
    let before = sea.pos.len();
    let mut run = |x0: f64, x1: f64, z0: f64, z1: f64, y: f64| {
        sea.quad(v3(x0, y, z0), v3(x1, y, z0), v3(x1, y, z1), v3(x0, y, z1), Some(v3(0.5 * (x0 + x1), y - 1.0, 0.5 * (z0 + z1))));
    };
    // Rows of cells: a run is the cells in a row with the same level, one after another.
    let mut rows = |x0: f64, z0: f64, cell: f64, nx: usize, nz: usize, level: &dyn Fn(usize, usize) -> f32| {
        for k in 0..nz {
            let mut i = 0;
            while i < nx {
                let l = level(i, k);
                if l.is_nan() {
                    i += 1;
                    continue;
                }
                let a = i;
                while i < nx && level(i, k) == l {
                    i += 1;
                }
                run(x0 + a as f64 * cell, x0 + i as f64 * cell, z0 + k as f64 * cell, z0 + (k + 1) as f64 * cell, l as f64);
            }
        }
    };
    // Inside the grid: the cover's water cells by a lake, and the cells touching them.
    let cg = &road.scene.cover;
    let g = t.grid();
    let (cell, nx, nz) = (cg.cells.cell, cg.cells.nx, cg.cells.nz);
    let (cx0, cz0) = (cg.cells.x0, cg.cells.z0);
    let mut lv = vec![f32::NAN; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let (x, z) = (cx0 + (i as f64 + 0.5) * cell, cz0 + (k as f64 + 0.5) * cell);
            if cg.at(x, z) == Cover::Sea && !g.sample(x, z).is_nan() {
                if let Some(l) = t.water_near(x, z) {
                    lv[k * nx + i] = l as f32;
                }
            }
        }
    }
    let grown: Vec<f32> = (0..nx * nz)
        .map(|j| {
            let (i, k) = (j % nx, j / nx);
            let mut l = lv[j];
            for kk in k.saturating_sub(1)..=(k + 1).min(nz - 1) {
                for ii in i.saturating_sub(1)..=(i + 1).min(nx - 1) {
                    l = l.max(lv[kk * nx + ii]);
                }
            }
            l
        })
        .collect();
    rows(cx0, cz0, cell, nx, nz, &|i, k| grown[k * nx + i]);
    // Outside it: the coarse cells, each a square round its node.
    let w = t.water_cells();
    let inside = |x: f64, z: f64| x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max() && !g.sample(x, z).is_nan();
    rows(w.x0 - 0.5 * w.cell, w.z0 - 0.5 * w.cell, w.cell, w.nx, w.nz, &|i, k| {
        let id = w.h[k * w.nx + i] as usize;
        if id == 0 || inside(w.x0 + i as f64 * w.cell, w.z0 + k as f64 * w.cell) {
            f32::NAN
        } else {
            t.waters()[id - 1].level as f32
        }
    });
    (sea.pos.len() - before) / 6
}

/// Height of road `ri`'s own level at (s, d) and its point (x, z): the deck on a bridge,
/// the floor in a tunnel, the surface elsewhere (the world's, nearest the design height).
fn road_y(t: &SceneTerrain, ri: usize, s: f64, d: f64, x: f64, z: f64) -> f64 {
    t.height_near_y(x, z, t.design_y(ri, s, d) + 0.3)
}


/// The scene's static, always-present meshes: the sea plane and the lakes' surfaces
/// (render-space, rebased).
pub fn spawn_road(
    commands: &mut Commands,
    road: &RoadScene,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // (measured from the scene's middle: the frame's centre may lie 200 km off)
    let from = scene_origin(road);
    let (mesh, lakes) = crate::meshes::with_origin(from, || sea_mesh(road));
    if lakes > 0 {
        info!("{} lakes and reservoirs: {} surface quads", road.terrain.waters().len(), lakes);
    }
    let o = crate::origin::get();
    commands.spawn((
        WorldEntity,
        crate::origin::Rebased,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.25,
            reflectance: 0.3,
            ..default()
        })),
        Transform::from_translation(Vec3::new((from[0] - o[0]) as f32, 0.0, (from[1] - o[1]) as f32)),
        bevy::light::NotShadowCaster,
    ));
    info!(
        "road scene '{}' from {}: streamed in {} m chunks",
        road.scene.name,
        road.path.display(),
        CHUNK
    );
}

/// Where the sea's sheet lies in plan [x0, x1, z0, z1]: 60 km each way from the scene's
/// middle, past the horizon of a camera 200 m up (50 km).
fn sea_reach(road: &RoadScene) -> [f64; 4] {
    const REACH: f64 = 60_000.0;
    let o = scene_origin(road);
    [o[0] - REACH, o[0] + REACH, o[1] - REACH, o[1] + REACH]
}

/// The sea's sheet and the lakes' surfaces, and how many quads are lakes.
pub(crate) fn sea_mesh(road: &RoadScene) -> (Mesh, usize) {
    let t = road.terrain.as_ref();
    let mut sea = MeshBuilder::new();
    sea.colour = SEA;
    let sl = t.sea_level();
    let [ax, bx, az, bz] = sea_reach(road);
    let lakes = lake_quads(road, &mut sea);
    if !t.has_sea() {
        // (a scene with no sea: the lakes' surfaces only)
    } else if crate::world::hole_check() > 0 {
        // (the hole detector: no sea under land - the plane showed through every hole in the
        // ground as water; over the scene's grid 32 m cells where any of their corners or
        // their centre lies less than 0.5 m above the sea, the plane outside the grid)
        let g = t.grid();
        let (x0, x1, z0, z1) = (g.x0, g.x_max(), g.z0, g.z_max());
        let up = Some(v3(0.5 * (ax + bx), sl - 1.0, 0.5 * (az + bz)));
        for (qa, qb, qc, qd) in [
            (ax, x0, az, bz),
            (x1, bx, az, bz),
            (x0, x1, az, z0),
            (x0, x1, z1, bz),
        ] {
            sea.quad(
                v3(qa, sl, qc),
                v3(qb, sl, qc),
                v3(qb, sl, qd),
                v3(qa, sl, qd),
                up,
            );
        }
        const C: f64 = 32.0;
        let mut z = z0;
        while z < z1 {
            let mut x = x0;
            while x < x1 {
                let (xb, zb) = ((x + C).min(x1), (z + C).min(z1));
                let wet = [
                    (x, z),
                    (xb, z),
                    (x, zb),
                    (xb, zb),
                    (0.5 * (x + xb), 0.5 * (z + zb)),
                ]
                .iter()
                .any(|&(px, pz)| t.top(px, pz) < sl + 0.5);
                if wet {
                    sea.quad(
                        v3(x, sl, z),
                        v3(xb, sl, z),
                        v3(xb, sl, zb),
                        v3(x, sl, zb),
                        up,
                    );
                }
                x += C;
            }
            z += C;
        }
    } else {
        sea.quad(
            v3(ax, sl, az),
            v3(bx, sl, az),
            v3(bx, sl, bz),
            v3(ax, sl, bz),
            Some(v3(0.5 * (ax + bx), sl - 1.0, 0.5 * (az + bz))),
        );
    }
    (sea.build(), lakes)
}

/// A painted strip on road `ri` from s0 to s1 at lateral offset d (width w), 0.5 m pieces
/// (none inside junction patches: their paint is in the scene's paint list).
fn stripe(
    bld: &mut MeshBuilder,
    t: &SceneTerrain,
    rects: &[[f64; 4]],
    ri: usize,
    s0: f64,
    s1: f64,
    d: f64,
    w: f64,
    lift: f64,
) {
    let n = ((s1 - s0) / 0.5).ceil().max(1.0) as usize;
    // (On the surface as driven and drawn (`road_y`): where overlapping ribbons share one
    // blended surface, the ribbon's own design height floats over or sinks under it.)
    let at = |s: f64, dd: f64| {
        let p = t.road_xy(ri, s, dd);
        v3(p[0], road_y(t, ri, s, dd, p[0], p[1]) + lift, p[1])
    };
    for k in 0..n {
        let (sa, sb) = (
            s0 + (s1 - s0) * k as f64 / n as f64,
            s0 + (s1 - s0) * (k + 1) as f64 / n as f64,
        );
        // (each 0.5 m piece only where this ribbon owns the surface: where another ribbon's
        // surface is drawn - lanes overlapping beside a node or a deck, a junction mouth -
        // its markings, not this one's, laid over each other in ragged fragments)
        let pm = t.road_xy(ri, 0.5 * (sa + sb), d);
        if t.owner_road(pm[0], pm[1]).is_some_and(|o| o != ri) {
            continue;
        }
        let (a, b, c, e) = (
            at(sa, d - 0.5 * w),
            at(sb, d - 0.5 * w),
            at(sb, d + 0.5 * w),
            at(sa, d + 0.5 * w),
        );
        let m = (a + c) / 2.0;
        if crate::junction_view::inside_any(rects, crate::meshes::wx(m.x), crate::meshes::wz(m.z)) {
            continue;
        }
        bld.quad(a, b, c, e, Some(m - Vec3::Y));
    }
}

/// An edge line in a junction section: `stripe`'s pieces, less those lying on another
/// ribbon's asphalt (inside the union of the carriageways).
/// (`SceneTerrain::paint_hidden` decides each piece, whoever owns the surface there: it
/// closes short breaks in the outer edge and drops short stubs, see `edge_paint`.)
fn stripe_outer(
    bld: &mut MeshBuilder,
    t: &SceneTerrain,
    rects: &[[f64; 4]],
    ri: usize,
    s0: f64,
    s1: f64,
    d: f64,
) {
    let n = ((s1 - s0) / 0.5).ceil().max(1.0) as usize;
    let at = |s: f64, dd: f64| {
        let p = t.road_xy(ri, s, dd);
        v3(p[0], road_y(t, ri, s, dd, p[0], p[1]) + PAINT_LIFT, p[1])
    };
    let w = LINE_W;
    for k in 0..n {
        let (sa, sb) = (
            s0 + (s1 - s0) * k as f64 / n as f64,
            s0 + (s1 - s0) * (k + 1) as f64 / n as f64,
        );
        let pm = t.road_xy(ri, 0.5 * (sa + sb), d);
        if t.paint_hidden(ri, 0.5 * (sa + sb), true, pm[0], pm[1]) {
            continue;
        }
        let (a, b, c, e) = (
            at(sa, d - 0.5 * w),
            at(sb, d - 0.5 * w),
            at(sb, d + 0.5 * w),
            at(sa, d + 0.5 * w),
        );
        let m = (a + c) / 2.0;
        if crate::junction_view::inside_any(rects, crate::meshes::wx(m.x), crate::meshes::wz(m.z)) {
            continue;
        }
        bld.quad(a, b, c, e, Some(m - Vec3::Y));
    }
}

/// Direction arrows painted on a one-way street (direction of increasing s): one 8 m in
/// from the street's first end and every 35 m on, off junction patches where it can
/// (`arrow_stations`); 4 m long, draped on the street.
fn oneway_arrows(tiles: &mut Tiles, t: &SceneTerrain, ri: usize, rects: &[[f64; 4]]) {
    for s in arrow_stations(t, ri, rects) {
        let c = t.road_xy(ri, s, 0.0);
        if !tiles.near(c[0], c[1], 4.0) {
            continue;
        }
        // (On the surface as driven: the street's, or a junction patch's.)
        let at = |u: f64, v: f64| {
            let (p, _, y) = t.road_point(ri, s + u, v);
            v3(
                p[0],
                t.height_near_y(p[0], p[1], y + 0.5) + PAINT_LIFT,
                p[1],
            )
        };
        let bld = tiles.at(c[0], c[1], 1);
        bld.colour = PAINT;
        // Shaft (0.5 m pieces, so it follows the street's grade), then the head.
        for k in 0..5 {
            let (u0, u1) = (-2.0 + 0.5 * k as f64, -1.5 + 0.5 * k as f64);
            let (p, q, r, e) = (at(u0, -0.12), at(u1, -0.12), at(u1, 0.12), at(u0, 0.12));
            bld.quad(p, q, r, e, Some((p + r) / 2.0 - Vec3::Y));
        }
        let (h0, h1, h2) = (at(0.5, -0.45), at(2.0, 0.0), at(0.5, 0.45));
        bld.tri(h0, h1, h2, Some((h0 + h2) / 2.0 - Vec3::Y));
    }
}

/// Stations of the arrows on one-way street `ri` (see `oneway_arrows`): from the whole
/// street's first station (`SceneTerrain::road_piece`) every `ARROW_EVERY` m, 8 m in from either
/// end, each at the nearest clear station within 10 m (0.25 m steps: open, off the junction
/// rectangles `rects`, on the samples there are); a street under 18 m has one, at its
/// middle. Where the first finds no clear station (a street that starts, or lies whole, in
/// junctions), it stands on the stretch within those 10 m farthest from the patches'
/// borders, laid on the patch there: every one-way street shows its direction. Each is
/// found from the street round it alone, so two scene bricks holding it agree, and a whole
/// scene with them; two neighbours, each moved 10 m towards the other, still stand 15 m
/// apart.
pub(crate) fn arrow_stations(t: &SceneTerrain, ri: usize, rects: &[[f64; 4]]) -> Vec<f64> {
    const ARROW_EVERY: f64 = 35.0;
    let ss = t.samples(ri);
    let (Some(f), Some(l)) = (ss.first(), ss.last()) else {
        return Vec::new();
    };
    let a = t.road_piece(ri).s0;
    let b = t.road_piece(ri).s1;
    let at = |s: f64| ss.get(ss.partition_point(|q| q.s < s).min(ss.len() - 1));
    let clear = |s: f64| {
        s - 2.5 >= a
            && s + 2.5 <= b
            && s - 2.5 >= f.s
            && s + 2.5 <= l.s
            && [-2.5, -1.25, 0.0, 1.25, 2.5].iter().all(|&u| {
                let p = t.road_xy(ri, s + u, 0.0);
                at(s + u).is_some_and(|q| q.flags & flags::CLOSED == 0) && !crate::junction_view::inside_any(rects, p[0], p[1])
            })
    };
    let wanted: Vec<f64> = if b - a < 18.0 {
        vec![0.5 * (a + b)]
    } else {
        let (k0, k1) = (((f.s - 10.0 - a - 8.0) / ARROW_EVERY).floor().max(0.0) as i64, ((l.s + 10.0 - a - 8.0) / ARROW_EVERY).ceil() as i64);
        (k0..=k1).map(|k| a + 8.0 + ARROW_EVERY * k as f64).filter(|&w| w <= b - 8.0).collect()
    };
    let first = if b - a < 18.0 { 0.5 * (a + b) } else { a + 8.0 };
    // (how far inside a patch the arrow at `s` lies at its least; none where it does not
    // fit on the open street)
    let inside = |s: f64| {
        let fits = s - 2.5 >= a.max(f.s) && s + 2.5 <= b.min(l.s);
        let free = |s: f64| {
            let p = t.road_xy(ri, s, 0.0);
            let open = at(s).is_some_and(|q| q.flags & flags::CLOSED == 0);
            open.then(|| t.patch_sdf(p[0], p[1]).map_or(f64::INFINITY, |d| -d.1))
        };
        fits.then(|| Some(free(s - 2.5)?.min(free(s)?).min(free(s + 2.5)?))).flatten().map(|d| (s, d))
    };
    wanted
        .into_iter()
        .filter_map(|w| {
            let near = || (0..=40).flat_map(|k| [w + 0.25 * k as f64, w - 0.25 * k as f64]);
            near().find(|&s| clear(s)).or_else(|| {
                // (the nearest of equals)
                let best = near().filter_map(inside).fold(None, |m: Option<(f64, f64)>, x| if m.is_none_or(|m| x.1 > m.1) { Some(x) } else { m });
                (w == first).then(|| best.map(|b| b.0)).flatten()
            })
        })
        .collect()
}

/// Lane and edge markings, centre dashes, the hatched median.
fn paint(tiles: &mut Tiles, t: &SceneTerrain, ri: usize, rects: &[[f64; 4]]) {
    let ss = t.samples(ri);
    let owned = |s: f64, d: f64| {
        let p = t.road_xy(ri, s, d);
        t.owner_road(p[0], p[1]).is_none_or(|o| o == ri)
    };
    // (`SceneTerrain::junction_sections`: the tyres feel no paint where none is drawn)
    let jn = t.junction_sections(ri);
    for i in 0..ss.len() - 1 {
        let (a, b) = (&ss[i], &ss[i + 1]);
        if a.flags & flags::CLOSED != 0
            || b.flags & flags::CLOSED != 0
            || !tiles.near(a.p[0], a.p[1], 2.0)
        {
            continue;
        }
        let bld = tiles.at(a.p[0], a.p[1], 1);
        bld.colour = PAINT;
        let (s0, s1) = (a.s, b.s);
        // Edge lines (in a junction section only the outer edge of the carriageways'
        // union: no piece lying on another ribbon's asphalt).
        for (k, side, flag) in [
            (0usize, -1.0, flags::NO_EDGE_LEFT),
            (1, 1.0, flags::NO_EDGE_RIGHT),
        ] {
            if a.flags & flag == 0 {
                let d = side * (a.hw[k] - shoulder(a.hw[k]));
                if jn[i] {
                    stripe_outer(bld, t, rects, ri, s0, s1, d);
                } else {
                    stripe(bld, t, rects, ri, s0, s1, d, LINE_W, PAINT_LIFT);
                }
            }
        }
        if jn[i] {
            // No lane, centre or median lines where carriageways overlap.
            continue;
        }
        if a.median > 0.05 {
            for side in [-1.0, 1.0] {
                stripe(
                    bld,
                    t,
                    rects,
                    ri,
                    s0,
                    s1,
                    side * a.median,
                    LINE_W,
                    PAINT_LIFT,
                );
            }
        } else if a.flags & flags::NO_CENTRE == 0 {
            if a.flags & flags::SOLID_CENTRE != 0 {
                stripe(bld, t, rects, ri, s0, s1, 0.0, LINE_W, PAINT_LIFT);
            } else {
                // Dashes: the part of [s0, s1] inside a dash.
                let base = (s0 / DASH_PERIOD).floor() * DASH_PERIOD;
                for p0 in [base, base + DASH_PERIOD] {
                    let (lo, hi) = (s0.max(p0), s1.min(p0 + DASH));
                    if hi > lo + 0.01 {
                        stripe(bld, t, rects, ri, lo, hi, 0.0, LINE_W, PAINT_LIFT);
                    }
                }
            }
        }
    }
    // Hatching in the median: diagonal stripes every 5 m, 0.4 m wide. (A part's road: at
    // the whole road's stations, from its first; those off the part are other parts'.)
    let first = t.road_piece(ri).first as usize;
    let mut s = t.road_piece(ri).s0;
    let end = t.road_piece(ri).s1;
    while s < end - 10.0 {
        let w = s.round().max(0.0) as usize;
        if w < first || w - first >= ss.len() {
            s += 5.0;
            continue;
        }
        let i = w - first;
        let m = ss[i].median;
        if m > 0.6
            && ss[i].flags & flags::CLOSED == 0
            && !jn[i]
            && tiles.near(ss[i].p[0], ss[i].p[1], 2.0)
        {
            let n = (2.0 * m / 0.5).ceil() as usize;
            let len = 1.2 * m;
            let bld = tiles.at(ss[i].p[0], ss[i].p[1], 1);
            bld.colour = PAINT;
            for k in 0..n {
                let (u0, u1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
                let (d0, d1) = (
                    -m + 0.15 + (2.0 * m - 0.3) * u0,
                    -m + 0.15 + (2.0 * m - 0.3) * u1,
                );
                let (sa, sb) = (s + len * u0, s + len * u1);
                if !owned(0.5 * (sa + sb), 0.5 * (d0 + d1)) {
                    continue;
                }
                let at = |ss_: f64, dd: f64| {
                    let p = t.road_xy(ri, ss_, dd);
                    v3(p[0], road_y(t, ri, ss_, dd, p[0], p[1]) + PAINT_LIFT, p[1])
                };
                let (a, b, c, e) = (
                    at(sa - 0.25, d0),
                    at(sb - 0.25, d1),
                    at(sb + 0.25, d1),
                    at(sa + 0.25, d0),
                );
                if crate::junction_view::inside_any(
                    rects,
                    crate::meshes::wx((a.x + c.x) / 2.0),
                    crate::meshes::wz((a.z + c.z) / 2.0),
                ) {
                    continue;
                }
                bld.quad(a, b, c, e, Some((a + c) / 2.0 - Vec3::Y));
            }
        }
        s += 5.0;
    }
}

/// Concrete barrier blocks with red / white panels across a closed road end.
fn barrier(tiles: &mut Tiles, pts: &[[f64; 3]]) {
    for (k, w) in pts.windows(2).enumerate() {
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        let bld = tiles.at(w[0][0], w[0][2], 2);
        let d = b - a;
        let yaw = (-d.z).atan2(d.x);
        let c = (a + b) / 2.0;
        let len = d.with_y(0.0).length();
        bld.colour = [0.78, 0.77, 0.74, 1.0];
        bld.cuboid(
            c + Vec3::Y * 0.25,
            Vec3::new(0.5 * len, 0.30, 0.30),
            Quat::from_rotation_y(yaw),
        );
        bld.cuboid(
            c + Vec3::Y * 0.70,
            Vec3::new(0.5 * len, 0.16, 0.18),
            Quat::from_rotation_y(yaw),
        );
        bld.colour = if k % 2 == 0 {
            [0.85, 0.12, 0.10, 1.0]
        } else {
            [0.96, 0.96, 0.96, 1.0]
        };
        bld.cuboid(
            c + Vec3::Y * 1.05,
            Vec3::new(0.5 * len, 0.18, 0.03),
            Quat::from_rotation_y(yaw),
        );
        if k % 3 == 0 {
            bld.colour = POST;
            cylinder(bld, c + Vec3::Y * 0.85, Vec3::Y, 0.4, 0.04, 5);
        }
    }
}


/// One world trial: a chunk's build on the trial's pieces, its world piece first (fresh)
/// and the whole chunk after it.
#[cfg(test)]
mod one_world_split {
    use super::*;
    #[test]
    #[ignore]
    fn one_world_split() {
        use std::time::Instant;
        for (id, keys) in [
            (crate::scene::SceneId::TusaCefalu, [(-347, -155), (-261, -142)]),
            (crate::scene::SceneId::Busa, [(401, -48), (399, -42)]),
        ] {
            let road = crate::scene::road(id).expect("scene");
            let sh = shared(&road.terrain, &road.scene);
            for key in keys {
                let ms = |t0: Instant| t0.elapsed().as_secs_f64() * 1e3;
                let t0 = Instant::now();
                let n = road.terrain.piece(key).map_or(0, |p| p.tris.len());
                let a = ms(t0);
                let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
                let t0 = Instant::now();
                let mut tiles = Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]);
                world_ground(&mut tiles, &road.terrain, &road.scene, key);
                let b = ms(t0);
                let t0 = Instant::now();
                let _ = build_chunk(&road, &sh, key);
                let c = ms(t0);
                let before = road.terrain.world().built();
                let t0 = Instant::now();
                let _ = build_chunk(&road, &sh, key);
                let c2 = ms(t0);
                println!("   again: {c2:.0} ms; pieces built {before} -> {}", road.terrain.world().built());
                println!("{id:?} {key:?}: world piece {a:.1} ms ({n} triangles), its ground drawn {b:.1}; whole chunk after these {c:.1}");
            }
        }
    }
}

/// One world trial: no tree stands in the world round the coast road's start and in the
/// Cefalù old town (trees are taken out until they can be put in the world properly).
#[cfg(test)]
mod one_world_no_trees {
    #[test]
    #[ignore]
    fn no_tree_in_the_world() {
        let road = crate::scene::road(crate::scene::SceneId::TusaCefalu).expect("scene");
        let t = road.terrain.as_ref();
        for p0 in [[-69076.6, -36206.2], [-88807.6, -39701.4]] {
            let here = m7_scene::one_world::key_of(p0[0], p0[1]);
            for kz in here.1 - 1..=here.1 + 1 {
                for kx in here.0 - 1..=here.0 + 1 {
                    let Some(p) = t.piece((kx, kz)) else { continue };
                    let n = p.tris.iter().filter(|q| q.stands && q.surface == m7_scene::terrain::Surface::Ground(m7_scene::format::Cover::Trees)).count();
                    assert_eq!(n, 0, "piece {:?}: {n} tree faces", (kx, kz));
                }
            }
        }
    }
}
