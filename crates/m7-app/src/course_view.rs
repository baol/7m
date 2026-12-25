//! The coast road's timed run in the world (`road_course`). Its start box, painted on the
//! ground, and its flag stand at all times, placed from the list of challenges
//! (`challenge_list`): nothing of the run is baked into the scene or read from it to place
//! them, so the run is a file and an entry, with no rebake. In a scene file the box is drawn into
//! the streamed chunks (`road_view::build_chunk`) and the flag by `world` with the lot's
//! starts'; in a world scene `world_starts` draws both. A start is drawn only for a course
//! built on the ground (`course_run::built`, the list the run reads): a list entry whose
//! course is not built here, or that has none, has no box and no flag.
//!
//! The rest of the course appears once the run is accepted (the start pressed in the box,
//! `course_run::accepted`) and goes when the run is left: a band painted across the
//! carriageway at the start line, at each split and at the finish line, and a gate over the
//! road at the start and at the finish (two posts on the pavements and a plain banner
//! between them, green at the start, chequered at the finish); the START board beside the
//! box comes with them (`world`). They build up from the start box outward along the
//! course in the second the run takes to be armed (`courses::CONE_FADE_S`), each springing
//! up out of the road with a small overshoot, and go the same way backwards
//! (`update_marks`).
//!
//! Drawn only, not solid: the posts stand on the pavement behind the kerb, or beside the
//! verge, where a car that runs wide is already on the scene's own kerbs and ground, and
//! the contact model's
//! obstacles all come from the baked scene (a gate made solid here would be a thing the
//! scene file does not know, and a post hit would end a run that the timing line
//! already judges). They are drawn within `MARK_RANGE` of the camera, and cast the sun's
//! shadow only on the presets that have one (`marks_cast`).
//!
//! What is drawn is found once per scene and per reading of the list and the files
//! (`marks`, `challenge_list::generation`): `--watch-challenges` reads them again and the
//! scene is rebuilt round the car (`challenge_watch`).

use crate::meshes::MeshBuilder;
use crate::road_course::{sample_on, POST_HALF};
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

/// A line of the course as drawn: its road (the route, or the start's street), its
/// station on it, how far along the course it is and what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub road: usize,
    pub s: f64,
    /// From the start along the course [m].
    pub m: f64,
    pub kind: Kind,
    /// Its gate's posts' offsets from the centre line (the file's posts; none drawn at a
    /// split).
    pub posts: [f64; 2],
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
const START_GREEN: [f32; 4] = [0.16, 0.52, 0.27, 1.0];
const WHITE: [f32; 4] = [0.93, 0.93, 0.91, 1.0];
const BLACK: [f32; 4] = [0.08, 0.08, 0.09, 1.0];
/// The splits' band: a yellow apart from the road's white lines.
const SPLIT_YELLOW: [f32; 4] = [0.93, 0.78, 0.18, 1.0];
const POST_GREY: [f32; 4] = [0.55, 0.56, 0.58, 1.0];

/// The start box as drawn: its middle on the road (world x, y, z: the minimap's dot and
/// the HUD's arrow) and its turn, both from the list (`challenge_list::Entry::start`); the
/// START board's foot and turn (`world`'s board, read by a driver heading +Z at turn 0),
/// from the run's file, if it fits the scene; and the flag, from the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartBox {
    pub mid: [f64; 3],
    pub yaw: f64,
    pub board: Option<([f64; 3], f32)>,
    /// The start flag's pole: its foot (world x, y, z, sunk 10 cm into the ground under
    /// it) and its turn (its cloth along the turned +X, `world::flag_sweep`).
    pub flag: ([f64; 3], f32),
}

/// The course as drawn in a scene: its lines and its start box, none when its file does
/// not fit the scene (then the run has no course to keep the box's promise).
#[derive(Debug, Default)]
pub struct Drawn {
    pub marks: Vec<Mark>,
    pub start_box: Option<StartBox>,
}

/// The start box's painted sides' width [m] (as the Scrub Loop's box).
pub const BOX_LINE: f64 = 0.3;

/// The course's lines and start box in this scene (none off the coast road's scene),
/// found once per scene and per reading of the list and the files
/// (`challenge_list::generation`: `--watch-challenges` read one again).
pub fn marks(road: &RoadScene) -> Arc<Drawn> {
    let road_scene = road;
    type Cache = Vec<((usize, u64), Arc<Drawn>)>;
    static CACHE: Mutex<Cache> = Mutex::new(Vec::new());
    let key = (
        Arc::as_ptr(&road.terrain) as usize,
        crate::challenge_list::generation(),
    );
    {
        let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        // (What an older reading built is not asked for again.)
        c.retain(|(k, _)| k.1 == key.1);
        if let Some((_, v)) = c.iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
    }
    // (`for_scene` reports a file that does not fit; then there are no lines.)
    let course = crate::road_course::for_scene(road);
    let v = Arc::new(Drawn {
        marks: course.as_ref().map_or(Vec::new(), |r| {
            // (The posts as offsets from the street's centre line, left first.)
            let mark = |road: usize, s: f64, m: f64, kind: Kind, posts: [[f64; 2]; 2]| {
                let smp = sample_on(&road_scene.terrain, road, s);
                let off =
                    posts.map(|p| (p[0] - smp.p[0]) * smp.n[0] + (p[1] - smp.p[1]) * smp.n[1]);
                Mark {
                    road,
                    s,
                    m,
                    kind,
                    posts: [off[0].min(off[1]), off[0].max(off[1])],
                }
            };
            std::iter::once(mark(r.lead.roads[0], r.start.s, r.start.m, Kind::Start, r.posts[0]))
                .chain(
                    r.splits
                        .iter()
                        .zip(&r.split_shown)
                        .filter(|(_, &shown)| shown)
                        .map(|(p, _)| mark(0, p.s, p.m, Kind::Split, [[0.0; 2]; 2])),
                )
                .chain([mark(r.finish_road, r.finish.s, r.finish.m, Kind::Finish, r.posts[1])])
                .collect()
        }),
        start_box: course
            .as_deref()
            .and_then(|r| start_box(&road.scene, &road.terrain, r)),
    });
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = c.iter().find(|(k, _)| *k == key) {
        return v.clone();
    }
    c.push((key, v.clone()));
    v
}

/// Where the coast run's start box and flag are drawn, from its entry in the list
/// (`challenge_list::on_scene`; none on a scene with no entry), with its START board from
/// the run's file `r` (`StartBox`), which fits the scene (the caller has none to give where
/// no course is built, `course_run::built`). The box itself is the run's file's, the box
/// the run is judged by: a list whose box lies more than `LIST_BOX_OFF` from it is
/// reported, and the file's is drawn.
pub fn start_box(
    scene: &m7_scene::Scene,
    t: &SceneTerrain,
    r: &crate::road_course::Resolved,
) -> Option<StartBox> {
    let (_, m) = crate::challenge_list::on_scene(scene)
        .into_iter()
        .find(|(e, _)| e.id == crate::road_course::PLACE.key)?;
    let ((a, yaw), b) = (r.box_at, m.box_at);
    let off = (a[0] - b[0]).hypot(a[1] - b[1]);
    if off > LIST_BOX_OFF {
        bevy::log::warn!(
            "the list's start box for {} is {off:.1} m off its file's; the file's is drawn and judged",
            crate::road_course::PLACE.key
        );
    }
    let m = crate::challenge_list::Marks {
        box_at: a,
        box_yaw: yaw,
        ..m
    };
    Some(drawn_box(t, m, r.board))
}

/// How far the list's start box may lie from its file's before it is reported [m] (a
/// choice: the list's figures are rounded to 1e-8 degrees, about a millimetre, so this
/// is a box moved by hand).
pub const LIST_BOX_OFF: f64 = 0.5;

/// A list entry's box and flag as drawn, with a START board at `board` if it has one.
fn drawn_box(t: &dyn Ground, m: crate::challenge_list::Marks, board: Option<[f64; 2]>) -> StartBox {
    let (mid, yaw) = (m.box_at, m.box_yaw);
    // (The board's face looks along +Z at turn 0: turned to look along the run's way.)
    let board_turn = yaw.cos().atan2(-yaw.sin()) as f32;
    let q = m.flag_at;
    StartBox {
        mid: [mid[0], t.drawn_y(mid), mid[1]],
        yaw,
        board: board.map(|q| ([q[0], t.bare_y(q), q[1]], board_turn)),
        flag: ([q[0], t.bare_y(q) - 0.1, q[1]], m.flag_yaw as f32),
    }
}

/// The ground the start boxes and flags stand on, as a scene file's terrain and a world
/// scene's bricks both answer it: one path for both.
pub trait Ground {
    /// The drawn ground's height at `p` (world x, z): a road's surface where a road holds
    /// it, else the ground's.
    fn drawn_y(&self, p: [f64; 2]) -> f64;
    /// The bare ground's height at `p` (a pole's foot, a board's).
    fn bare_y(&self, p: [f64; 2]) -> f64;
}

impl Ground for SceneTerrain {
    fn drawn_y(&self, p: [f64; 2]) -> f64 {
        ground_y(self, p)
    }
    fn bare_y(&self, p: [f64; 2]) -> f64 {
        self.height_at_bare(p[0], p[1])
    }
}

/// A world scene's ground: the loaded tile's own terrain under the point (as the physics
/// asks it, `WorldTerrain`'s `Terrain`), `NO_GROUND` where none is loaded (the caller
/// waits for the ground first, `world_starts`).
impl Ground for m7_scene::world::WorldTerrain {
    fn drawn_y(&self, p: [f64; 2]) -> f64 {
        self.tile_at(p[0], p[1])
            .map_or(m7_scene::world::NO_GROUND, |t| t.terrain.drawn_y(p))
    }
    fn bare_y(&self, p: [f64; 2]) -> f64 {
        self.tile_at(p[0], p[1])
            .map_or(m7_scene::world::NO_GROUND, |t| t.terrain.bare_y(p))
    }
}

/// The start flag's cloth keeps this far from every building and wall seen from above
/// [m] (a choice: its swing, 0.22 m either way at most, and a little air).
#[cfg(test)]
pub const CLOTH_CLEAR: f64 = 0.5;

/// Whether `q` lies within `clear` of a building or a wall (a kerb is not one).
#[cfg(test)]
pub(crate) fn near_built(scene: &m7_scene::Scene, q: [f64; 2], clear: f64) -> bool {
    use crate::road_course::near_line;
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

/// The drawn ground's height at `p`: a road's surface where a road holds it, else the
/// ground's.
fn ground_y(t: &SceneTerrain, p: [f64; 2]) -> f64 {
    match t.owner_road(p[0], p[1]) {
        Some(road) => t
            .nearest_on(road, p[0], p[1])
            .map_or(t.height_at_bare(p[0], p[1]), |(s, d, _)| {
                surface_y(t, road, s, d, p)
            }),
        None => t.height_at_bare(p[0], p[1]),
    }
}

/// The lowest edge of a gate's banner (world y): `HEADROOM` over the highest point of the
/// formation between the posts.
pub fn banner_bottom(t: &SceneTerrain, road: usize, s: f64, posts: [f64; 2]) -> f64 {
    let smp = sample_on(t, road, s);
    let [l, r] = posts;
    let n = ((r - l) / 0.5).ceil() as usize;
    (0..=n)
        .map(|i| {
            let d = l + (r - l) * i as f64 / n as f64;
            let p = [smp.p[0] + smp.n[0] * d, smp.p[1] + smp.n[1] * d];
            surface_y(t, road, s, d, p)
        })
        .fold(f64::MIN, f64::max)
        + HEADROOM
}

/// The drawn surface's height at (s, d) of road `road` (`road_view::road_y`), or the
/// ground's beyond the formation.
fn surface_y(t: &SceneTerrain, road: usize, s: f64, d: f64, p: [f64; 2]) -> f64 {
    let smp = sample_on(t, road, s);
    let edge = if d < 0.0 {
        smp.hw[0] + smp.verge + smp.kerb[0]
    } else {
        smp.hw[1] + smp.verge + smp.kerb[1]
    };
    if d.abs() <= edge {
        // (The level nearest the road's design height, 0.3 m up as `road_view::road_y`
        // asks: the deck on a bridge, not the valley under it.)
        t.level_height_bare(p[0], p[1], t.design_y(road, s, d) + 0.3)
    } else {
        t.height_at_bare(p[0], p[1])
    }
}

/// The coast run's start box, when its middle lies in the chunk being built: the one part
/// of its course drawn into the scene's chunks (the rest is `spawn_marks`'), and only when
/// its course is built (`marks`).
pub(crate) fn draw(tiles: &mut Tiles, road: &RoadScene) {
    let drawn = marks(road);
    for b in drawn.start_box.iter() {
        if tiles.near(b.mid[0], b.mid[2], crate::road_course::BOX_SIDE) {
            let bld = tiles.at(b.mid[0], b.mid[2], 1);
            box_sides(bld, road.terrain.as_ref(), b);
        }
    }
}

/// A start box and flag of a world scene (`world_starts`), of the challenge at its place.
#[derive(Component)]
pub struct WorldStart(pub crate::challenges::Place);

/// How far round a box's middle the ground must be in memory before it is drawn [m]: the
/// box's half diagonal and a little (`BOX_SIDE` 6 m: 4.2 m).
const BOX_GROUND: f64 = 5.0;

/// What `world_starts` drew for: the scene, the reading of the list, and what the courses
/// were built for (`course_run::built_for`).
type StartsKey = (u32, u64, Option<(u32, bool)>);

/// The start boxes and flags of the list's challenges a world scene holds
/// (`challenge_list::in_world`) whose course is built on its ground (`course_run::built`,
/// the list the run reads: a box nothing keeps is not drawn), on the ground of its bricks
/// as a road scene's are on its file's (`drawn_box`, `box_sides`: one path): each drawn
/// once the ground under its box and its flag is in memory (`World::ready_within`), all
/// again for another scene, another reading of the list or other courses built. The box
/// is painted as a mesh of its own (a brick's chunks carry none, `road_view::chunk_tiles`);
/// the flag stands at all times. A box whose ground is read but holds no tile under it
/// (the world's edge) is not drawn.
#[allow(clippy::type_complexity)]
pub fn world_starts(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    runs: Option<Res<crate::course_run::Runs>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<WorldStart>>,
    // (what was drawn for; the entries the world holds, built and not yet drawn)
    mut left: Local<
        Option<(
            StartsKey,
            Vec<(
                String,
                crate::challenges::Place,
                crate::challenge_list::Marks,
            )>,
        )>,
    >,
) {
    let runs = runs.as_deref();
    let key = (
        sim.0.scene_gen,
        crate::challenge_list::generation(),
        runs.and_then(crate::course_run::built_for),
    );
    if left.as_ref().is_none_or(|(k, _)| *k != key) {
        for e in &old {
            commands.entity(e).despawn();
        }
        let todo = match (&sim.0.world, runs) {
            (Some(w), Some(runs)) => crate::challenge_list::in_world(w)
                .into_iter()
                .filter_map(|(e, m)| {
                    let place = crate::course_run::place_of(&e)?;
                    crate::course_run::built(runs, place).then_some((e.id, place, m))
                })
                .collect(),
            _ => Vec::new(),
        };
        *left = Some((key, todo));
    }
    let (Some(w), Some((_, todo))) = (&sim.0.world, left.as_mut()) else {
        return;
    };
    if todo.is_empty() {
        return;
    }
    let coarse = crate::quality::current().light_lot();
    let mut i = 0;
    while i < todo.len() {
        let (id, place, m) = todo[i].clone();
        if !w.ready_within(m.box_at, BOX_GROUND) || !w.ready_within(m.flag_at, 1.0) {
            i += 1;
            continue;
        }
        todo.swap_remove(i);
        let b = drawn_box(w.terrain.as_ref(), m, None);
        if !on_ground(w.terrain.as_ref(), &b) {
            warn!("world scene: no ground under the start box or flag of {id}: not drawn");
            continue;
        }
        let mut bld = MeshBuilder::new();
        box_sides(&mut bld, w.terrain.as_ref(), &b);
        // (its vertices from the thread's origin, `road_view::v3`: placed there)
        let o = crate::meshes::origin();
        commands.spawn((
            WorldStart(place),
            crate::origin::Rebased,
            Mesh3d(meshes.add(bld.build())),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.5,
                ..default()
            })),
            Transform::from_translation(crate::origin::to_render(o[0], 0.0, o[1])),
            bevy::light::NotShadowCaster,
        ));
        let flag =
            crate::world::spawn_flag(&mut commands, &mut meshes, &mut materials, b.flag, coarse);
        commands
            .entity(flag)
            .remove::<crate::world::WorldEntity>()
            .insert(WorldStart(place));
        info!("world scene: the start box and flag of {id} drawn");
    }
}

/// Whether a box's middle, its corners and its flag's foot all have ground under them
/// (not `NO_GROUND`, which a world scene answers where no tile is loaded).
fn on_ground(t: &dyn Ground, b: &StartBox) -> bool {
    let h = 0.5 * crate::road_course::BOX_SIDE;
    let (sn, cs) = b.yaw.sin_cos();
    let at = |u: f64, v: f64| [b.mid[0] + cs * u + sn * v, b.mid[2] - sn * u + cs * v];
    let ground = |p: [f64; 2]| t.drawn_y(p) > 0.5 * m7_scene::world::NO_GROUND;
    [at(0.0, 0.0), at(-h, -h), at(-h, h), at(h, -h), at(h, h)]
        .into_iter()
        .all(ground)
        && t.bare_y([b.flag.0[0], b.flag.0[2]]) > 0.5 * m7_scene::world::NO_GROUND
}

/// A mark of the course on screen: its foot (world x, y, z: the middle of its line on
/// the road) and how far along the build-up it comes (0 at the start, 1 at the finish).
#[derive(Component)]
pub struct CourseMark {
    pub foot: [f64; 3],
    pub at: f32,
    /// The start gate's banner's middle (world x, y, z), where the paper falls from as the
    /// run is armed (`burst`); none on the other marks.
    pub burst: Option<[f64; 3]>,
}

/// The build-up's wave: the share of `courses::CONE_FADE_S` it takes to run from the
/// start to the finish; each mark then springs up in the rest (a drawing choice: the
/// last mark is up as the run is armed).
pub const WAVE: f32 = 0.6;

/// The course's marks (bands, gates, banners) are drawn this far from the camera at most
/// [m] (a choice: as far as a band can be made out; at 400 m a banner 1 m high is about 2
/// pixels of a 1080-line view at the chase camera's 62 degrees, `camera.rs`, a band 1 m
/// deep on the road less than one). Measured from the mark's foot, the middle of its line.
pub const MARK_RANGE: f32 = 400.0;

/// Whether the course's marks cast the sun's shadow on this preset: not on `low` (it has
/// no sun shadows, `quality::Preset::shadow`), on the others within `MARK_RANGE` (past it
/// they are not drawn).
pub fn marks_cast(p: crate::quality::Preset) -> bool {
    p.shadow().is_some()
}

/// One mesh per line of the course (its band, and its gate at the start and the
/// finish), its vertices about its foot, so it can spring up out of the road
/// (`update_marks`); spawned hidden with the scene, drawn within `MARK_RANGE`, casting
/// shadows as `marks_cast` says.
pub(crate) fn spawn_marks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    road: &RoadScene,
) {
    let drawn = marks(road);
    let t = road.terrain.as_ref();
    let length = drawn.marks.iter().map(|m| m.m).fold(0.0, f64::max).max(1.0);
    let mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.8,
        ..default()
    });
    for m in drawn.marks.iter() {
        let smp = sample_on(t, m.road, m.s);
        let y = t.level_height_bare(smp.p[0], smp.p[1], t.design_y(m.road, m.s, 0.0) + 0.3);
        let foot = [smp.p[0], y, smp.p[1]];
        let mut b = crate::meshes::with_origin([foot[0], foot[2]], || {
            let mut b = MeshBuilder::new();
            band(&mut b, t, m);
            if m.kind != Kind::Split {
                gate(&mut b, t, m);
            }
            b
        });
        for v in b.pos.iter_mut() {
            v[1] -= y as f32;
        }
        let burst = (m.kind == Kind::Start).then(|| {
            let mid = 0.5 * (m.posts[0] + m.posts[1]);
            [
                smp.p[0] + smp.n[0] * mid,
                banner_bottom(t, m.road, m.s, m.posts) + 0.5 * BANNER_H,
                smp.p[1] + smp.n[1] * mid,
            ]
        });
        let mut e = commands.spawn((
            crate::world::WorldEntity,
            CourseMark {
                foot,
                at: (m.m / length).clamp(0.0, 1.0) as f32,
                burst,
            },
            Mesh3d(meshes.add(b.build())),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(crate::origin::to_render(foot[0], foot[1], foot[2]))
                .with_scale(Vec3::ZERO),
            Visibility::Hidden,
            bevy::camera::visibility::VisibilityRange::abrupt(0.0, MARK_RANGE),
        ));
        if !marks_cast(crate::quality::current()) {
            e.insert(bevy::light::NotShadowCaster);
        }
    }
}

/// How much of a mark shows at `level` (0..1, `course_run::accepted` eased) when it comes
/// at `at` along the build-up: 0 until the wave reaches it, then up to 1 over the rest of
/// the build-up with an overshoot of about a tenth that settles (a drawing choice).
pub fn spring(level: f32, at: f32) -> f32 {
    let k = ((level - at * WAVE) / (1.0 - WAVE)).clamp(0.0, 1.0);
    // (Back-out easing: 1 + c3 (k - 1)^3 + c1 (k - 1)^2, the overshoot 10 % at c1 = 1.70158.)
    let (c1, c3) = (1.70158f32, 2.70158f32);
    let u = k - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

/// The course's marks follow the run (`course_run::accepted`): hidden until it is
/// accepted, then built up from the start outward, and taken down from the finish back
/// when it is left. Placed in render space every frame (the origin moves with the car).
/// A new preset casts their shadows or not (`marks_cast`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_marks(
    mut commands: Commands,
    time: Res<Time>,
    runs: Res<crate::course_run::Runs>,
    mut q: Query<(Entity, &CourseMark, &mut Transform, &mut Visibility)>,
    mut cast: Local<Option<(bool, usize)>>,
    mut eased: Local<f32>,
    mut paper: Local<Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // (The marks of a new scene are spawned as the preset says; a new preset, or new
    // marks, set again.)
    let now = (marks_cast(crate::quality::current()), q.iter().count());
    if *cast != Some(now) {
        *cast = Some(now);
        for (e, _, _, _) in &q {
            if now.0 {
                commands.entity(e).remove::<bevy::light::NotShadowCaster>();
            } else {
                commands.entity(e).insert(bevy::light::NotShadowCaster);
            }
        }
    }
    let want = crate::course_run::accepted(&runs, crate::challenges::Place::Coast) as f32;
    // (Rising, it follows the run's own clock; falling, it takes the same second back.)
    let rate = time.delta_secs() / crate::courses::CONE_FADE_S as f32;
    let before = *eased;
    *eased = if want >= *eased {
        want
    } else {
        (*eased - rate).max(want)
    };
    // Armed: the paper falls from the start gate.
    if before < 1.0 && *eased >= 1.0 {
        if let Some(at) = q.iter().find_map(|(_, m, _, _)| m.burst) {
            let (mesh, mats) = paper.get_or_insert_with(|| {
                (
                    meshes.add(Rectangle::new(PAPER[0], PAPER[1])),
                    PAPER_COLOURS
                        .iter()
                        .map(|c| {
                            materials.add(StandardMaterial {
                                base_color: Color::srgb(c[0], c[1], c[2]),
                                perceptual_roughness: 0.7,
                                double_sided: true,
                                cull_mode: None,
                                ..default()
                            })
                        })
                        .collect(),
                )
            });
            burst(&mut commands, at, mesh, mats, time.elapsed_secs_f64());
        }
    }
    for (_, m, mut t, mut vis) in &mut q {
        let k = if *eased > 0.0 { spring(*eased, m.at) } else { 0.0 };
        let v = if k > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != v {
            *vis = v;
        }
        let at = crate::origin::to_render(m.foot[0], m.foot[1], m.foot[2]);
        let s = Vec3::splat(k);
        if t.translation != at || t.scale != s {
            t.translation = at;
            t.scale = s;
        }
    }
}

/// A piece of the paper that falls from the start gate as the coast run is armed: where
/// it is (world x, y, z), how it moves [m/s] and turns [rad/s], and how long it has been
/// falling [s].
#[derive(Component)]
pub struct Paper {
    pub at: [f64; 3],
    pub v: Vec3,
    pub spin: Vec3,
    pub age: f32,
    /// The road's height under the banner: a piece lies there once down.
    pub floor: f64,
}

/// A piece of paper's size [m] (a choice: a scrap that reads at a few car lengths).
const PAPER: [f32; 2] = [0.07, 0.05];
/// How many pieces fall (a choice), and their colours.
const PAPER_N: usize = 120;
const PAPER_COLOURS: [[f32; 3]; 6] = [
    [0.93, 0.78, 0.18],
    [0.16, 0.52, 0.27],
    [0.85, 0.22, 0.20],
    [0.20, 0.42, 0.80],
    [0.93, 0.93, 0.91],
    [0.90, 0.45, 0.15],
];
/// How long a piece lasts [s] (a choice: down from the banner's 5 m and a few seconds on
/// the road), and how fast paper this light falls in still air at most [m/s] (an estimate:
/// light paper flutters down at about 1 to 2 m/s).
const PAPER_LIFE: f32 = 7.0;
const PAPER_FALL: f32 = 1.5;

/// The paper's pieces, spread along the banner and thrown out a little either way
/// (`seed`: a different fall each time).
fn burst(
    commands: &mut Commands,
    at: [f64; 3],
    mesh: &Handle<Mesh>,
    mats: &[Handle<StandardMaterial>],
    seed: f64,
) {
    // (A small generator of its own: the fall needs no more, and no dependency.)
    let mut x = (seed.to_bits() ^ 0x9E37_79B9_7F4A_7C15) | 1;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f32 / (1u64 << 53) as f32
    };
    for i in 0..PAPER_N {
        let (a, b, c) = (rnd() - 0.5, rnd() - 0.5, rnd());
        commands.spawn((
            crate::world::WorldEntity,
            Paper {
                at: [at[0] + 4.0 * a as f64, at[1], at[2] + 4.0 * b as f64],
                v: Vec3::new(3.0 * a, 1.0 + 2.0 * c, 3.0 * b),
                spin: Vec3::new(8.0 * (rnd() - 0.5), 8.0 * (rnd() - 0.5), 8.0 * (rnd() - 0.5)),
                age: 0.0,
                floor: at[1] - HEADROOM - 0.5 * BANNER_H + 0.02,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mats[i % mats.len()].clone()),
            Transform::from_translation(crate::origin::to_render(at[0], at[1], at[2])),
        ));
    }
}

/// The paper falls: thrown out, slowed by the air to its fluttering pace, turning as it
/// goes, lying on the road once down, and gone after `PAPER_LIFE`.
pub(crate) fn update_paper(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Paper, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut p, mut t) in &mut q {
        p.age += dt;
        if p.age > PAPER_LIFE {
            commands.entity(e).despawn();
            continue;
        }
        // (Drag towards the falling pace: a time constant of a quarter second, a choice.)
        let target = Vec3::new(0.0, -PAPER_FALL, 0.0);
        let k = (dt / 0.25).min(1.0);
        p.v = p.v + (target - p.v) * k;
        if p.at[1] <= p.floor {
            continue;
        }
        let v = p.v;
        p.at = [
            p.at[0] + (v.x * dt) as f64,
            p.at[1] + (v.y * dt) as f64,
            p.at[2] + (v.z * dt) as f64,
        ];
        let spin = p.spin * dt;
        t.rotation = (t.rotation * Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z)).normalize();
        t.translation = crate::origin::to_render(p.at[0], p.at[1], p.at[2]);
    }
}

/// The band across the asphalt, draped on the surface: squares of `SQUARE`, chequered at
/// the start and finish, yellow at a split.
fn band(b: &mut MeshBuilder, t: &SceneTerrain, m: &Mark) {
    let smp = sample_on(t, m.road, m.s);
    let (p, n) = (smp.p, smp.n);
    let tng = [n[1], -n[0]];
    let at = |d: f64, a: f64| {
        let q = [p[0] + n[0] * d + tng[0] * a, p[1] + n[1] * d + tng[1] * a];
        // (As `surface_y`; lifted over the road's own paint, at `PAINT_LIFT`, so the
        // band is drawn over a centre line it crosses: a choice.)
        let y = t.level_height_bare(q[0], q[1], t.design_y(m.road, m.s, d) + 0.3);
        crate::road_view::v3(q[0], y + 1.6 * PAINT_LIFT, q[1])
    };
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

/// The start box's four sides, painted on the ground (draped: a piece every metre or so).
fn box_sides(bld: &mut MeshBuilder, t: &dyn Ground, b: &StartBox) {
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
        let y = t.drawn_y(q);
        crate::road_view::v3(q[0], y + 1.6 * PAINT_LIFT, q[1])
    };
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

/// Two slim posts on the pavements (the file's) and the banner between them.
fn gate(b: &mut MeshBuilder, t: &SceneTerrain, m: &Mark) {
    let smp = sample_on(t, m.road, m.s);
    let (p, n) = (smp.p, smp.n);
    let [l, r] = m.posts;
    let bottom = banner_bottom(t, m.road, m.s, m.posts) as f32;
    let top = bottom + BANNER_H as f32;
    let across = Vec3::new(n[0] as f32, 0.0, n[1] as f32);
    let rot = Quat::from_rotation_arc(Vec3::X, across);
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
            crate::road_view::v3(q[0], (g + h) as f64, q[1]),
            Vec3::new(half, h, half),
            rot,
        );
    }
    // The banner: a panel between the posts' inner faces.
    let post = POST_HALF;
    let (l_in, r_in) = (l + post, r - post);
    let span = r_in - l_in;
    let mid = pt(0.5 * (l_in + r_in));
    let centre = crate::road_view::v3(mid[0], (0.5 * (bottom + top)) as f64, mid[1]);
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
                        crate::road_view::v3(q[0], y as f64, q[1]),
                        Vec3::new(0.5 * w as f32, 0.25 * BANNER_H as f32, half.z),
                        rot,
                    );
                }
            }
        }
    }
}

/// One of the route hints' cones on screen: its index in `Sim::hint_cones`, and how far
/// along the course's build-up it comes (`spring`; 0 at the start, 1 at the finish).
#[derive(Component)]
pub struct HintCone(pub usize, pub f32);

/// The route hints' cones are drawn this far from the camera at most [m] (a choice: they
/// matter at a junction ahead; past it a cone is a few pixels).
pub const HINT_RANGE: f32 = 350.0;

/// The route hints' cones (`Sim::hint_cones`) on screen: spawned when they are put out,
/// gone when they are taken in, moved with the physics every frame (render space). While
/// the run is being armed each springs up as the build-up's wave reaches it (`spring`).
pub(crate) fn show_hint_cones(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    runs: Res<crate::course_run::Runs>,
    rewind: Res<crate::telemetry::Rewind>,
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
        // (How far along the course each cone's side road meets it, as a share of the
        // course.)
        let course = sim.road.as_ref().and_then(|r| Some((r, crate::road_course::for_scene(r)?)));
        // (Spawned at the size they spring to now, so none shows whole for a frame.)
        let level = crate::course_run::accepted(&runs, crate::challenges::Place::Coast) as f32;
        for (i, c) in sim.hint_cones.iter().enumerate() {
            let p = c.base_position();
            let at = course
                .as_ref()
                .and_then(|(road, r)| {
                    let (m, _) = r.locate(&road.terrain, [p.x, p.z])?;
                    Some((m / r.length().max(1.0)).clamp(0.0, 1.0) as f32)
                })
                .unwrap_or(0.0);
            commands.spawn((
                HintCone(i, at),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(crate::origin::to_render(p.x, p.y, p.z))
                    .with_scale(Vec3::splat(if level > 0.0 { spring(level, at) } else { 1.0 })),
                bevy::camera::visibility::VisibilityRange::abrupt(0.0, HINT_RANGE),
            ));
        }
        return;
    }
    // (No run accepted: the cones are out for a picture, `M7_HINT_CONES`, and stand.)
    let level = crate::course_run::accepted(&runs, crate::challenges::Place::Coast) as f32;
    let shown = crate::changes::At::shown(&rewind);
    for (_, h, mut t) in &mut q {
        if let Some(c) = sim.cone_at(h.0, true, shown) {
            let at = crate::origin::to_render(c.base[0], c.base[1], c.base[2]);
            let rot = Quat::from_array(c.q.map(|v| v as f32));
            let scale = Vec3::splat(if level > 0.0 { spring(level, h.1) } else { 1.0 });
            if t.translation != at || t.rotation != rot || t.scale != scale {
                t.translation = at;
                t.rotation = rot;
                t.scale = scale;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::SceneId;
    use crate::sim::Sim;

    /// A world scene of bricks (`M7_WORLD`, a folder or zip cut from the coast road's
    /// scene) holds the coast run's entry, but draws none of its start while the run
    /// builds no coast course there (`course_run::built`: a box nothing keeps is not
    /// drawn, `world_starts`). The path it will draw by once built is the scene file's:
    /// the start box and flag the bricks give stand where the scene file draws them
    /// (`marks(road).start_box`), the file's put into the bricks' frame through their
    /// latitude and longitude (the bricks have a frame of their own): the flag on the same
    /// spot (1 cm), the box within `LIST_BOX_OFF` (the file draws its run file's box, the
    /// bricks the list's); and both on the same ground (1 cm, as the bricks' other
    /// answers, `parity_tests`), the box's painted sides over it by the paint's lift: one
    /// path, `drawn_box` and `box_sides` on either's `Ground`. Skipped without the bricks
    /// or the scene (`M7_SCENES`); the test never reads the network.
    #[test]
    fn a_world_of_bricks_draws_no_coast_start_while_its_course_is_not_built() {
        let mut file = Sim::new();
        if std::env::var_os("M7_WORLD").is_none() || file.set_scene(SceneId::TusaCefalu).is_err() {
            eprintln!("no bricks (M7_WORLD) or no coast scene (M7_SCENES): skipped");
            return;
        }
        let mut bricks = Sim::new();
        if let Err(e) = bricks.set_scene(SceneId::World) {
            eprintln!("the bricks did not open ({e}): skipped");
            return;
        }
        let list = crate::challenge_list::list();
        let coast = list
            .iter()
            .find(|e| e.id == crate::road_course::PLACE.key)
            .expect("the coast entry");
        let road = file.road.clone().unwrap();
        let w = bricks.world.clone().unwrap();
        let Some(here) = crate::course_run::marks_here(&bricks, coast) else {
            eprintln!("these bricks hold no ground under the coast run's box: skipped");
            return;
        };
        let drawn = marks(&road).start_box.expect("the file's start box");
        // (the file's marks in the bricks' frame, through the earth)
        let (fg, bg) = (
            m7_scene::world::georef(&road.scene),
            m7_scene::geo::Georef::World(w.frame),
        );
        let moved = |p: [f64; 2]| {
            let ll = fg.latlon(p);
            bg.latlon_to_local(ll[0], ll[1])
        };
        let off = |a: [f64; 2], b: [f64; 3]| {
            let b = moved([b[0], b[2]]);
            (a[0] - b[0]).hypot(a[1] - b[1])
        };
        let (bo, fo) = (off(here.box_at, drawn.mid), off(here.flag_at, drawn.flag.0));
        assert!(
            bo <= LIST_BOX_OFF && fo <= 0.01,
            "box {bo} m, flag {fo} m off"
        );
        assert!(crate::challenge_list::in_world(&w)
            .iter()
            .any(|(e, _)| e.id == coast.id));
        for p in [here.box_at, here.flag_at] {
            assert!(
                w.read_round(p, &mut bricks.layout),
                "the ground round {p:?} was not read"
            );
        }
        let a = drawn_box(w.terrain.as_ref(), here, None);
        assert!(on_ground(w.terrain.as_ref(), &a));
        // (the same ground: either's height at the file's points)
        let mb = moved([drawn.mid[0], drawn.mid[2]]);
        let fb = moved([drawn.flag.0[0], drawn.flag.0[2]]);
        for (p, q) in [
            (w.terrain.drawn_y(mb), drawn.mid[1]),
            (w.terrain.bare_y(fb) - 0.1, drawn.flag.0[1]),
        ] {
            assert!((p - q).abs() <= 0.01, "bricks {p} m, file {q} m");
        }
        // The painted sides on the bricks' ground, over it by the paint's lift.
        let mut bld = MeshBuilder::new();
        box_sides(&mut bld, w.terrain.as_ref(), &a);
        let m = bld.build();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
            m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("the box's mesh has no positions");
        };
        assert!(!pos.is_empty());
        let o = crate::meshes::origin();
        for v in pos {
            let q = [v[0] as f64 + o[0], v[2] as f64 + o[1]];
            let up = v[1] as f64 - w.terrain.drawn_y(q);
            assert!(up > 0.0 && up < 0.1, "{up} m over the ground at {q:?}");
        }
        // Not drawn: the run builds no coast course on the bricks yet.
        use bevy::ecs::system::RunSystemOnce;
        let mut runs = crate::course_run::Runs::for_tests();
        crate::course_run::step(&mut runs, &mut bricks, false);
        assert!(!crate::course_run::built(
            &runs,
            crate::challenges::Place::Coast
        ));
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.insert_resource(crate::SimRes(bricks));
        world.insert_resource(runs);
        world.run_system_once(world_starts).unwrap();
        let drawn = world.query::<&WorldStart>().iter(&world).count();
        assert_eq!(drawn, 0, "a start box nothing keeps");
    }
}
