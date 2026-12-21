//! The coast road's timed run in the world (`road_course`): a band painted across the
//! carriageway at the start line, at each split and at the finish line, a gate over the
//! road at the start and at the finish: two posts beyond the verges and a plain banner
//! between them, green at the start, chequered at the finish, and the start box's four
//! sides painted on the road before the start line (its START board and flag
//! and its minimap dot are the lot's challenges', `world`, placed by `start_box`). Built
//! in code into the streamed chunks, as the parked vehicles are
//! (`road_view::build_chunk`), from the course as it is found in the scene: a rebake that
//! moves a point moves its marks with it.
//!
//! Drawn only, not solid: the posts stand beyond the verge and its kerb, where a car that
//! runs wide is already on the scene's own ground and walls, and the contact model's
//! obstacles all come from the baked scene (a gate made solid here would be a thing the
//! scene file does not know, and a post hit would end a run that the timing line
//! already judges).

use crate::road_view::{Tiles, PAINT_LIFT};
use crate::scene::RoadScene;
use bevy::prelude::*;
use m7_scene::SceneTerrain;
use std::sync::{Arc, Mutex};

/// What a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Split,
    Finish,
}

/// A line of the course as drawn: its station on the route and what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub s: f64,
    pub kind: Kind,
}

/// The painted band's depth along the road [m] (a choice: a wide band that reads at
/// speed; the timing line is its middle). Start and finish: two rows of squares.
pub const BAND: f64 = 1.0;
/// The squares of the start and finish bands, and of the finish banner [m] (a choice).
pub const SQUARE: f64 = 0.5;
/// The banner's lowest edge above the highest point of the carriageway and verges under
/// it [m] (a choice: the usual headroom of a gantry over a road; the tallest car, the bus,
/// stands 1.94 m, so 3 m clear of it, and of a car over a crest).
pub const HEADROOM: f64 = 5.0;
/// The banner's height and thickness [m] (a choice).
pub const BANNER_H: f64 = 1.0;
pub const BANNER_T: f64 = 0.12;
/// The posts' half side [m] (a choice: a steel box post).
pub const POST_HALF: f64 = 0.12;
/// The posts stand this far beyond the asphalt, the verge and the kerbed pavement [m] (a
/// choice), moved out by up to `POST_SEARCH` in 0.5 m steps when that spot lies on
/// another road (a side road's mouth).
pub const POST_OUT: f64 = 1.0;
pub const POST_SEARCH: f64 = 6.0;

const START_GREEN: [f32; 4] = [0.16, 0.52, 0.27, 1.0];
const WHITE: [f32; 4] = [0.93, 0.93, 0.91, 1.0];
const BLACK: [f32; 4] = [0.08, 0.08, 0.09, 1.0];
/// The splits' band: a yellow apart from the road's white lines.
const SPLIT_YELLOW: [f32; 4] = [0.93, 0.78, 0.18, 1.0];
const POST_GREY: [f32; 4] = [0.55, 0.56, 0.58, 1.0];

/// The start box as drawn: its middle on the road (world x, y, z: the minimap's dot and
/// the HUD's arrow) and its turn (`courses::Course::box_yaw`), and the START
/// board's foot and turn (`world`'s board, read by a driver heading +Z at turn 0), if a
/// clear spot was found for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartBox {
    pub mid: [f64; 3],
    pub yaw: f64,
    pub board: Option<([f64; 3], f32)>,
    /// The start flag's pole: its foot (world x, y, z, sunk 10 cm into the ground under
    /// it) and its turn (`world::flag_choices`).
    pub flag: ([f64; 3], f32),
}

/// The course as drawn in a scene: its lines, and its start box.
#[derive(Debug, Default)]
pub struct Drawn {
    pub marks: Vec<Mark>,
    pub start_box: Option<StartBox>,
}

/// The START board stands at least this far beyond the edge of the formation (asphalt,
/// verge, kerbed pavement) beside the start box's far side [m] (a choice: as the gate's
/// posts, `post_offsets`), moved out by up to `POST_SEARCH` until it is off every other
/// road and `BOARD_CLEAR` from every building and wall; on the right-hand side for the
/// run's way, else on the left, else not at all.
pub const BOARD_OUT: f64 = POST_OUT;
/// ... its foot's distance from a building's or a wall's line [m] (a choice: half the
/// board's 2.5 m width and a little).
pub const BOARD_CLEAR: f64 = 1.5;
/// The start box's painted sides' width [m] (as the Scrub Loop's box).
pub const BOX_LINE: f64 = 0.3;

/// The course's lines and start box in this scene (none off the coast road's scene),
/// found once per scene.
pub fn marks(road: &RoadScene) -> Arc<Drawn> {
    static CACHE: Mutex<Vec<(usize, Arc<Drawn>)>> = Mutex::new(Vec::new());
    let key = Arc::as_ptr(&road.terrain) as usize;
    if let Some((_, v)) = CACHE.lock().unwrap().iter().find(|(k, _)| *k == key) {
        return v.clone();
    }
    let v = Arc::new(
        match crate::road_course::resolve(&road.scene, &road.terrain) {
            Ok(r) => Drawn {
                marks: std::iter::once(Mark {
                    s: r.start.s,
                    kind: Kind::Start,
                })
                .chain(r.splits.iter().map(|p| Mark {
                    s: p.s,
                    kind: Kind::Split,
                }))
                .chain([Mark {
                    s: r.finish.s,
                    kind: Kind::Finish,
                }])
                .collect(),
                start_box: Some(start_box(&road.scene, &road.terrain, &r)),
            },
            Err(_) => Drawn::default(),
        },
    );
    let mut c = CACHE.lock().unwrap();
    if let Some((_, v)) = c.iter().find(|(k, _)| *k == key) {
        return v.clone();
    }
    c.push((key, v.clone()));
    v
}

/// Where the start box and its board are drawn (`StartBox`).
pub fn start_box(
    scene: &m7_scene::Scene,
    t: &SceneTerrain,
    r: &crate::road_course::Resolved,
) -> StartBox {
    use crate::road_course::{box_middle, BOX_SIDE, HOME_BACK};
    let (m, yaw) = box_middle(t, r);
    let y = t
        .nearest_on(0, m[0], m[1])
        .map_or(t.height_at_bare(m[0], m[1]), |(s, d, _)| {
            surface_y(t, s, d, m)
        });
    // The board: level with the box's far side, beyond the formation's edge, the
    // right-hand one for the run's way first (the route's left for a run against its
    // direction).
    let s = r.start.s - r.dir * (HOME_BACK - 0.5 * BOX_SIDE);
    let smp = sample(t, s);
    let right = usize::from(r.dir > 0.0);
    let clear = |q: [f64; 2]| {
        t.owner_road(q[0], q[1]).is_none_or(|o| o == 0) && !near_built(scene, q, BOARD_CLEAR)
    };
    let board = [right, 1 - right].into_iter().find_map(|k| {
        let sign = if k == 1 { 1.0 } else { -1.0 };
        let base = smp.hw[k] + smp.verge + smp.kerb[k] + BOARD_OUT;
        let mut d = base;
        while d <= base + POST_SEARCH {
            let q = [
                smp.p[0] + smp.n[0] * sign * d,
                smp.p[1] + smp.n[1] * sign * d,
            ];
            if clear(q) {
                return Some(q);
            }
            d += 0.5;
        }
        None
    });
    // (The board's face looks along +Z at turn 0: turned to look along the road.)
    let board_turn = yaw.cos().atan2(-yaw.sin()) as f32;
    // The flag: beside the board (`world::flag_choices`), else beside the box in the
    // board's own search (its cloth along the road), the first spot whose pole stands
    // clear as the board's foot must and whose cloth's sweep is `CLOTH_CLEAR` from every
    // building and wall; failing that, the first whose pole is clear; failing that, the
    // first of all (the right-hand formation's edge): every start has a flag.
    let mut spots: Vec<([f64; 2], f32)> = board.map_or(Vec::new(), |q| {
        crate::world::flag_choices([m[0], m[1]], q, board_turn)
    });
    for k in [right, 1 - right] {
        let sign = if k == 1 { 1.0 } else { -1.0 };
        let base = smp.hw[k] + smp.verge + smp.kerb[k] + BOARD_OUT;
        let mut d = base;
        while d <= base + POST_SEARCH {
            let q = [
                smp.p[0] + smp.n[0] * sign * d,
                smp.p[1] + smp.n[1] * sign * d,
            ];
            // (`yaw`: the box's forward, as a flag's turn; and back.)
            let way = yaw as f32;
            spots.push((q, way));
            spots.push((q, way + std::f32::consts::PI));
            d += 0.5;
        }
    }
    let swept = |(q, fly): &([f64; 2], f32)| {
        crate::world::flag_sweep(*q, *fly)
            .iter()
            .all(|p| !near_built(scene, *p, CLOTH_CLEAR))
    };
    let (q, fly) = spots
        .iter()
        .find(|s| clear(s.0) && swept(s))
        .or_else(|| spots.iter().find(|s| clear(s.0)))
        .copied()
        .unwrap_or(spots[0]);
    StartBox {
        mid: [m[0], y, m[1]],
        yaw,
        board: board.map(|q| ([q[0], t.height_at_bare(q[0], q[1]), q[1]], board_turn)),
        flag: ([q[0], t.height_at_bare(q[0], q[1]) - 0.1, q[1]], fly),
    }
}

/// The start flag's cloth keeps this far from every building and wall seen from above
/// [m] (a choice: its swing, 0.22 m either way at most, and a little air).
pub const CLOTH_CLEAR: f64 = 0.5;

/// Whether `q` lies within `clear` of a building or a wall (a kerb is not one).
pub(crate) fn near_built(scene: &m7_scene::Scene, q: [f64; 2], clear: f64) -> bool {
    scene
        .buildings
        .iter()
        .any(|b| near_line(&b.pts, true, q, clear))
        || scene
            .walls
            .iter()
            .filter(|w| w.kind != m7_scene::format::wall::KERB)
            .any(|w| near_line(&w.pts, false, q, clear))
}

/// Whether `q` lies within `clear` of the line through `pts` (`closed`: a footprint, `q`
/// inside it too).
fn near_line(pts: &[[f64; 2]], closed: bool, q: [f64; 2], clear: f64) -> bool {
    let n = pts.len();
    // (Far off: not near. A footprint or a wall is a few hundred metres at most.)
    if n == 0
        || pts
            .iter()
            .all(|p| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) > 500.0)
    {
        return false;
    }
    let segs = if closed { n } else { n - 1 };
    let mut inside = false;
    for i in 0..segs.max(1) {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dz * dz;
        let f = if l2 > 0.0 {
            (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (a[0] + f * dx - q[0]).hypot(a[1] + f * dz - q[1]) < clear {
            return true;
        }
        if closed && (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / dz * dx {
            inside = !inside;
        }
    }
    inside
}

/// The route's sample a line is drawn at: the timing line's own (`road_course::line`).
fn sample(t: &SceneTerrain, s: f64) -> &m7_scene::format::RoadSample {
    let ss = t.samples(0);
    &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)]
}

/// Where a gate's posts stand: lateral offsets from the route's centre line [m], left
/// (negative) and right, each moved out until it is off every other road's formation.
pub fn post_offsets(t: &SceneTerrain, s: f64) -> [f64; 2] {
    let smp = sample(t, s);
    let mut out = [0.0; 2];
    for (k, sign) in [(0usize, -1.0), (1, 1.0)] {
        let base = smp.hw[k] + smp.verge + smp.kerb[k] + POST_OUT;
        let clear = |d: f64| {
            let p = [smp.p[0] + smp.n[0] * d, smp.p[1] + smp.n[1] * d];
            t.owner_road(p[0], p[1]).is_none_or(|o| o == 0)
        };
        let mut d = base;
        while d < base + POST_SEARCH && !clear(sign * d) {
            d += 0.5;
        }
        out[k] = sign * d;
    }
    out
}

/// The lowest edge of a gate's banner (world y): `HEADROOM` over the highest point of the
/// formation between the posts.
pub fn banner_bottom(t: &SceneTerrain, s: f64) -> f64 {
    let smp = sample(t, s);
    let [l, r] = post_offsets(t, s);
    let n = ((r - l) / 0.5).ceil() as usize;
    (0..=n)
        .map(|i| {
            let d = l + (r - l) * i as f64 / n as f64;
            let p = [smp.p[0] + smp.n[0] * d, smp.p[1] + smp.n[1] * d];
            surface_y(t, s, d, p)
        })
        .fold(f64::MIN, f64::max)
        + HEADROOM
}

/// The drawn surface's height at (s, d) of the route (`road_view::road_y`), or the
/// ground's beyond the formation.
fn surface_y(t: &SceneTerrain, s: f64, d: f64, p: [f64; 2]) -> f64 {
    let smp = sample(t, s);
    let edge = if d < 0.0 {
        smp.hw[0] + smp.verge + smp.kerb[0]
    } else {
        smp.hw[1] + smp.verge + smp.kerb[1]
    };
    if d.abs() <= edge {
        // (The level nearest the road's design height, 0.3 m up as `road_view::road_y`
        // asks: the deck on a bridge, not the valley under it.)
        t.level_height_bare(p[0], p[1], t.design_y(0, s, d) + 0.3)
    } else {
        t.height_at_bare(p[0], p[1])
    }
}

/// The marks whose middle lies in the chunk being built.
pub(crate) fn draw(tiles: &mut Tiles, road: &RoadScene) {
    let drawn = marks(road);
    let t = road.terrain.as_ref();
    if let Some(b) = &drawn.start_box {
        if tiles.near(b.mid[0], b.mid[2], crate::road_course::BOX_SIDE) {
            box_sides(tiles, t, b);
        }
    }
    for m in drawn.marks.iter() {
        let smp = sample(t, m.s);
        if !tiles.near(smp.p[0], smp.p[1], 0.0) {
            continue;
        }
        band(tiles, t, m);
        if m.kind != Kind::Split {
            gate(tiles, t, m);
        }
    }
}

/// The band across the asphalt, draped on the surface: squares of `SQUARE`, chequered at
/// the start and finish, yellow at a split.
fn band(tiles: &mut Tiles, t: &SceneTerrain, m: &Mark) {
    let smp = sample(t, m.s);
    let (p, n) = (smp.p, smp.n);
    let tng = [n[1], -n[0]];
    let at = |d: f64, a: f64| {
        let q = [p[0] + n[0] * d + tng[0] * a, p[1] + n[1] * d + tng[1] * a];
        // (As `surface_y`; lifted over the road's own paint, at `PAINT_LIFT`, so the
        // band is drawn over a centre line it crosses: a choice.)
        let y = t.level_height_bare(q[0], q[1], t.design_y(0, m.s, d) + 0.3);
        Vec3::new(q[0] as f32, (y + 1.6 * PAINT_LIFT) as f32, q[1] as f32)
    };
    let b = tiles.at(p[0], p[1], 1);
    let (l, r) = (-smp.hw[0], smp.hw[1]);
    let cols = ((r - l) / SQUARE).round().max(1.0) as usize;
    let rows = (BAND / SQUARE).round().max(1.0) as usize;
    for i in 0..cols {
        let (d0, d1) = (
            l + (r - l) * i as f64 / cols as f64,
            l + (r - l) * (i + 1) as f64 / cols as f64,
        );
        for j in 0..rows {
            let (a0, a1) = (
                -0.5 * BAND + BAND * j as f64 / rows as f64,
                -0.5 * BAND + BAND * (j + 1) as f64 / rows as f64,
            );
            b.colour = match m.kind {
                Kind::Split => SPLIT_YELLOW,
                _ if (i + j) % 2 == 0 => WHITE,
                _ => BLACK,
            };
            let c = at(0.5 * (d0 + d1), 0.5 * (a0 + a1));
            b.quad(
                at(d0, a0),
                at(d1, a0),
                at(d1, a1),
                at(d0, a1),
                Some(c - Vec3::Y),
            );
        }
    }
}

/// The start box's four sides, painted on the road (draped: a piece every metre or so).
fn box_sides(tiles: &mut Tiles, t: &SceneTerrain, b: &StartBox) {
    let h = 0.5 * crate::road_course::BOX_SIDE;
    let (sn, cs) = b.yaw.sin_cos();
    // Along the box (the run's way) and across it, world x, z.
    let (f, n) = ([cs, -sn], [sn, cs]);
    let pt = |u: f64, v: f64| {
        [
            b.mid[0] + f[0] * u + n[0] * v,
            b.mid[2] + f[1] * u + n[1] * v,
        ]
    };
    let on = |q: [f64; 2]| {
        let y = t
            .nearest_on(0, q[0], q[1])
            .map_or(t.height_at_bare(q[0], q[1]), |(s, d, _)| {
                surface_y(t, s, d, q)
            });
        Vec3::new(q[0] as f32, (y + 1.6 * PAINT_LIFT) as f32, q[1] as f32)
    };
    let bld = tiles.at(b.mid[0], b.mid[2], 1);
    bld.colour = WHITE;
    let w = 0.5 * BOX_LINE;
    // Each side from corner to corner, its width inside and outside the box's edge by
    // halves, the corners' squares filled by the sides along the road.
    let pieces = (2.0 * h).ceil() as usize;
    for (along, k) in [(true, -1.0), (true, 1.0), (false, -1.0), (false, 1.0)] {
        let ext = if along { h + w } else { h - w };
        for i in 0..pieces {
            let a = -ext + 2.0 * ext * i as f64 / pieces as f64;
            let e = -ext + 2.0 * ext * (i + 1) as f64 / pieces as f64;
            let c = |x: f64, o: f64| {
                if along {
                    pt(x, k * h + o)
                } else {
                    pt(k * h + o, x)
                }
            };
            let (p0, p1, p2, p3) = (on(c(a, -w)), on(c(e, -w)), on(c(e, w)), on(c(a, w)));
            let mid = on(c(0.5 * (a + e), 0.0));
            bld.quad(p0, p1, p2, p3, Some(mid - Vec3::Y));
        }
    }
}

/// Two posts beyond the verges and the banner between them.
fn gate(tiles: &mut Tiles, t: &SceneTerrain, m: &Mark) {
    let smp = sample(t, m.s);
    let (p, n) = (smp.p, smp.n);
    let [l, r] = post_offsets(t, m.s);
    let bottom = banner_bottom(t, m.s) as f32;
    let top = bottom + BANNER_H as f32;
    let across = Vec3::new(n[0] as f32, 0.0, n[1] as f32);
    let rot = Quat::from_rotation_arc(Vec3::X, across);
    let b = tiles.at(p[0], p[1], crate::structures_view::LAYER_STRUCTURES);
    let pt = |d: f64| [p[0] + n[0] * d, p[1] + n[1] * d];
    // The posts, from 0.2 m into the ground (no gap on a slope) to 0.1 m over the
    // banner's top (choices).
    b.colour = POST_GREY;
    for d in [l, r] {
        let q = pt(d);
        let g = t.height_at_bare(q[0], q[1]) as f32 - 0.2;
        let h = 0.5 * (top + 0.1 - g);
        let half = POST_HALF as f32;
        b.cuboid(
            Vec3::new(q[0] as f32, g + h, q[1] as f32),
            Vec3::new(half, h, half),
            rot,
        );
    }
    // The banner: a panel between the posts' inner faces.
    let (l_in, r_in) = (l + POST_HALF, r - POST_HALF);
    let span = r_in - l_in;
    let mid = pt(0.5 * (l_in + r_in));
    let centre = Vec3::new(mid[0] as f32, 0.5 * (bottom + top), mid[1] as f32);
    let half = Vec3::new(
        0.5 * span as f32,
        0.5 * BANNER_H as f32,
        0.5 * BANNER_T as f32,
    );
    match m.kind {
        Kind::Start => {
            // Green, a white band 0.12 m deep along its top and bottom edges (a choice).
            b.colour = START_GREEN;
            b.cuboid(centre, half, rot);
            b.colour = WHITE;
            for k in [-1.0f32, 1.0] {
                let c = centre + Vec3::Y * k * (0.5 * BANNER_H as f32 - 0.06);
                b.cuboid(c, Vec3::new(half.x + 0.005, 0.06, half.z + 0.01), rot);
            }
        }
        _ => {
            // Chequered: two rows of squares about `SQUARE` wide.
            let cols = (span / SQUARE).round().max(1.0) as usize;
            let w = span / cols as f64;
            for i in 0..cols {
                for j in 0..2 {
                    b.colour = if (i + j) % 2 == 0 { WHITE } else { BLACK };
                    let d = l_in + w * (i as f64 + 0.5);
                    let q = pt(d);
                    let y = bottom + (BANNER_H as f32) * (0.25 + 0.5 * j as f32);
                    b.cuboid(
                        Vec3::new(q[0] as f32, y, q[1] as f32),
                        Vec3::new(0.5 * w as f32, 0.25 * BANNER_H as f32, half.z),
                        rot,
                    );
                }
            }
        }
    }
}

/// One of the route hints' cones on screen (its index in `Sim::hint_cones`).
#[derive(Component)]
pub struct HintCone(pub usize);

/// The route hints' cones are drawn this far from the camera at most [m] (a choice: they
/// matter at a junction ahead; past it a cone is a few pixels).
pub const HINT_RANGE: f32 = 350.0;

/// The route hints' cones (`Sim::hint_cones`) on screen: spawned when they are put out,
/// gone when they are taken in, moved with the physics every frame (render space).
pub(crate) fn show_hint_cones(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    mut seen: Local<Option<u32>>,
    mut assets: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(Entity, &HintCone, &mut Transform)>,
) {
    let sim = &sim.0;
    if *seen != Some(sim.hint_gen) {
        *seen = Some(sim.hint_gen);
        for (e, _, _) in &q {
            commands.entity(e).despawn();
        }
        let (mesh, mat) = assets
            .get_or_insert_with(|| {
                (
                    meshes.add(crate::world::cone_mesh()),
                    materials.add(StandardMaterial {
                        base_color: Color::WHITE,
                        perceptual_roughness: 0.5,
                        ..default()
                    }),
                )
            })
            .clone();
        for (i, c) in sim.hint_cones.iter().enumerate() {
            let p = c.base_position();
            commands.spawn((
                HintCone(i),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(crate::origin::to_render(p.x, p.y, p.z)),
                bevy::camera::visibility::VisibilityRange::abrupt(0.0, HINT_RANGE),
            ));
        }
        return;
    }
    for (_, h, mut t) in &mut q {
        if let Some(c) = sim.hint_cones.get(h.0) {
            let p = c.base_position();
            let r = c.q.quaternion();
            let at = crate::origin::to_render(p.x, p.y, p.z);
            let rot = Quat::from_xyzw(r.i as f32, r.j as f32, r.k as f32, r.w as f32);
            if t.translation != at || t.rotation != rot {
                t.translation = at;
                t.rotation = rot;
            }
        }
    }
}
