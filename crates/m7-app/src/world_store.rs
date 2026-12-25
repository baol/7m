//! The world scene in the game: its baked objects read from a folder
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 8). Step 5's first version: a
//! local folder only (no download, no cache yet).
//!
//! The folder is a version folder (`v10/`) as `7m --bake-world` writes it, holding one area
//! or several (`7m --merge-world`). A World is one area of it, on that area's own frame:
//! opening it reads the directories (level 5), takes that area's part of each (the frame,
//! the start, the places, the credits) and the far objects they list,
//! then, blocking, the mid objects round the start and the felt tiles within
//! `TILE_WANT` of it. While driving, `pump` (called by `Sim::advance` every frame, also
//! headless) takes what the loader threads finished, asks for the tiles and mids coming
//! into reach (and the tiles of a mid just read) and lets go of those far behind. The
//! physics is `WorldTerrain` over the tiles in memory; the simulation holds while the
//! ground round the car is not there (`ready_near`).
//!
//! An object that could not be read (the network down, a damaged answer) is asked for
//! again after a pause that grows (`RETRY_WAITS`, then every `RETRY_EVERY`), so a hold
//! ends when the network comes back; while one near the car is missing, `hold_note` says
//! so for the screen.
//!
//! Contact: each tile read adds its obstacles (walls, buildings, rails, barriers, parked
//! vehicles) to the scene's layout, once (the same wall is whole in several tiles: equal
//! obstacles are added once). The list only grows while the scene is driven, so the
//! obstacles keep their indexes (the contacts in progress are kept by them). *Flagged: a long drive
//! keeps every obstacle it passed.*

use crate::layout::{Layout, Obstacle, ObstacleGrid, Shape};
use m7_scene::meshfile::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::world::{Tile, WorldTerrain, TILE_LEVEL};
use m7_scene::Scene;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};

/// Felt tiles are read within this distance of the car [m] (a tile is about a kilometre:
/// at 200 km/h that is 20 s of driving ahead) and let go beyond `TILE_DROP`.
pub const TILE_WANT: f64 = m7_scene::roads::AROUND;
pub const TILE_DROP: f64 = 2600.0;
/// Mid objects are read within this distance of the car [m] (the far field's fine ring
/// today is 5,120 m) and let go beyond `MID_DROP`.
pub const MID_WANT: f64 = 6000.0;
pub const MID_DROP: f64 = 8000.0;
/// The simulation runs while every tile within this distance of the car is there [m]: the
/// car's length and contact reach, rounded up.
pub const HOLD_REACH: f64 = 60.0;
/// The loader threads.
const WORKERS: usize = 2;
/// Pauses before an object that could not be read is asked for again [s]: after the first
/// failure, the second, ...; then every `RETRY_EVERY`.
pub const RETRY_WAITS: [f64; 4] = [2.0, 5.0, 10.0, 30.0];
pub const RETRY_EVERY: f64 = 30.0;

/// The pause after `tries` failures of one object [s].
pub fn retry_wait(tries: u32) -> f64 {
    RETRY_WAITS.get(tries.saturating_sub(1) as usize).copied().unwrap_or(RETRY_EVERY)
}

/// How the objects' bytes are read: `read_object` (the tests give their own).
pub type Reader = Arc<dyn Fn(&Path, &str) -> Result<Vec<u8>, String> + Send + Sync>;

/// The version folder this run's world is read from (`world_fetch::home`): a baked folder
/// (`--baked-url` or `$M7_WORLD`, else `assets/world` here or by the program), or the cache
/// of the download from an address given.
pub fn folder() -> Option<PathBuf> {
    crate::world_fetch::home()
}

enum Job {
    Mid(Cell, u64),
    Tile(Cell, u64),
}

/// A tile read, with its obstacles and their bits (made on the loader thread), and its
/// brick's exact ground and fixed obstacles (`lot_brick`) when it carries them.
type TileRead = (Arc<Tile>, Vec<(Vec<u64>, Obstacle)>, Option<Brickwide>);

/// A brick's exact ground and fixed obstacles, by its cell's id.
type Brickwide = (u64, Arc<crate::lot_brick::Placed>);

enum Done {
    Mid(Cell, Result<Arc<MeshObject>, String>),
    Tile(Cell, Result<TileRead, String>),
}

/// What is known and asked for.
#[derive(Default)]
struct Index {
    /// Mid objects and tiles asked for.
    mid_pending: HashSet<(u32, u32)>,
    tile_pending: HashSet<(u32, u32)>,
    /// Objects that could not be read: why, how many times, and when to ask again.
    failed: HashMap<(u8, u32, u32), Failed>,
    /// Obstacles added so far (their bits), so a wall whole in several tiles is added once.
    obstacles: HashSet<Vec<u64>>,
    /// The bricks whose own obstacles (`lot_brick`) are in the layout.
    placed_added: HashSet<u64>,
    /// The names of the pieces whose props are in the layout (`lot_brick::LOT`): each
    /// name's once.
    props_on: HashSet<String>,
    /// The places kept at the last look round (the car's).
    last: Vec<[f64; 2]>,
    /// A place whose ground is read and kept beside the car's (`World::keep_round`).
    ahead: Option<[f64; 2]>,
}

/// An object that could not be read.
struct Failed {
    why: String,
    tries: u32,
    /// When it is asked for again [s since the world was opened].
    next: f64,
}

/// An area of the folder and its frame.
#[derive(Clone, Debug)]
pub struct AreaFrame {
    pub name: String,
    pub frame: S2Frame,
    /// A region of a folder of scene bricks: the level-11 cells its bricks are
    /// of. None for an area of format v10.
    pub bricks: Option<Arc<std::collections::HashSet<u64>>>,
}

impl AreaFrame {
    /// The place `xyz` (a direction) in the frame's metres, if the area holds it: a
    /// folder of scene bricks where a brick of it lies (anywhere in its level-5 cell); an
    /// area of format v10 within `globe_jump::FRAME_REACH` of its frame's point.
    pub fn holds(&self, xyz: [f64; 3]) -> Option<[f64; 2]> {
        let o = self.frame.xyz(0.0, 0.0);
        // (on the frame's side of the earth: the frame's plane meets the line through the
        // other side too)
        if xyz[0] * o[0] + xyz[1] * o[1] + xyz[2] * o[2] <= 0.0 {
            return None;
        }
        let p = self.frame.local_of(xyz);
        let held = match &self.bricks {
            Some(b) => b.contains(&self.frame.cell(p[0], p[1], crate::world_bricks::BRICK_LEVEL).id()),
            None => p[0].hypot(p[1]) <= crate::globe_jump::FRAME_REACH,
        };
        (held && p.iter().all(|v| v.is_finite())).then_some(p)
    }
}

/// A region's seas as a `World` keeps them: each level-9 cell's whose header was read
/// (`world_bricks::Seas`), from the directory put together when the world was opened;
/// when a header could not be read, put together again every `RETRY_EVERY`.
struct SeaCells {
    region: Arc<crate::world_bricks::Bricks>,
    cells: HashMap<u64, f64>,
    whole: bool,
    /// When they are put together again [s since the world was opened].
    next: f64,
}

impl SeaCells {
    fn take(&mut self, (_, seas, whole): (Arc<Scene>, crate::world_bricks::Seas, bool), now: f64) {
        self.cells = seas.iter().map(|(c, sea)| (c.id(), *sea)).collect();
        (self.whole, self.next) = (whole, now + RETRY_EVERY);
    }
}

pub struct World {
    /// The version folder.
    pub root: PathBuf,
    /// The area this is (its directories' parts, its frame).
    pub area: String,
    /// Every area of the folder, with its frame (a jump to a place of another area opens
    /// that one: `globe_jump`).
    pub areas: Vec<AreaFrame>,
    /// The area's directory the start is in: frame, start, places, credits, waters.
    pub directory: Scene,
    pub frame: S2Frame,
    pub face: u8,
    /// Of a folder of scene bricks: the sea of each level-9 cell's header (`sea_within`). None for format v10, whose directory's sea is the area's.
    seas: Option<Mutex<SeaCells>>,
    pub terrain: Arc<WorldTerrain>,
    /// The far objects of every directory (a few dozen; each lists its mids).
    pub fars: Vec<Arc<MeshObject>>,
    /// The mid objects in memory (the view draws them; each lists its tiles).
    pub mids: RwLock<HashMap<(u32, u32), Arc<MeshObject>>>,
    index: Mutex<Index>,
    jobs: Mutex<Sender<Job>>,
    done: Mutex<Receiver<Done>>,
    /// Objects asked for and no longer wanted before a loader came to them (level, i, j).
    dropped: Arc<Mutex<HashSet<(u8, u32, u32)>>>,
    /// When it was opened (the clock of the retries).
    opened: std::time::Instant,
    /// The pause after a number of failures [s] (`retry_wait`; the tests' shorter).
    retry: fn(u32) -> f64,
    /// The bricks read that carry their own ground and fixed obstacles (`lot_brick`): kept
    /// once read (their pieces are in `terrain`; their obstacles, and the props placed on
    /// their pieces, stay in the layout, so their indexes hold).
    placed: Mutex<std::collections::BTreeMap<u64, Arc<crate::lot_brick::Placed>>>,
}

/// Scene bricks: a part per felt tile in memory; the places and the routes' outlines are
/// the folder's directory's.
impl m7_scene::roads::Roads for World {
    fn part_at(&self, x: f64, z: f64) -> Option<Arc<dyn m7_scene::roads::Part>> {
        self.terrain.tile_at(x, z).map(|t| t as Arc<dyn m7_scene::roads::Part>)
    }
    fn parts_near(&self, x: f64, z: f64, reach: f64) -> Vec<Arc<dyn m7_scene::roads::Part>> {
        let near = self.terrain.tiles_near(x, z, reach);
        near.into_iter().map(|t| t as Arc<dyn m7_scene::roads::Part>).collect()
    }
    fn georef(&self) -> m7_scene::geo::Georef {
        m7_scene::geo::Georef::World(self.frame)
    }
    fn places(&self) -> &[m7_scene::format::Place] {
        &self.directory.places
    }
    fn routes(&self) -> Vec<(u32, &[m7_scene::RoadSample])> {
        let d = &self.directory;
        d.world.roads.iter().zip(&d.roads).map(|(p, r)| (p.id, &r.samples[..])).collect()
    }
}

/// An object's bytes by its path under the version folder (`5/<token>.m7t`,
/// `13/<token>.<sum>.m7t`, `15/<token>.<sum>.full.m7m`, ...). Every read of the world's
/// objects goes through here. `root` is the version folder: the cache of a download, and
/// the object is fetched from that download's address when it is not there yet
/// (`world_fetch::fetched_at`: checked, kept); or a baked folder, read as it is; or a zip
/// of scene bricks.
pub fn read_object(root: &Path, rel: &str) -> Result<Vec<u8>, String> {
    if let Some(z) = crate::world_fetch::zip(root) {
        return z?.read(rel);
    }
    if let Some(f) = crate::world_fetch::fetched_at(root) {
        return f.get(rel);
    }
    std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

fn read_mid(read: &Reader, root: &Path, c: Cell, sum: u64) -> Result<Arc<MeshObject>, String> {
    // (a folder of scene bricks: built from its coarse cells, `world_bricks`)
    if let Some(b) = crate::world_bricks::of(root, c) {
        return b?.distant(c).map(Arc::new);
    }
    let rel = format!("{}/{}.{sum:016x}.mid.m7m", c.level, c.token());
    let b = read(root, &rel)?;
    let o = MeshObject::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
    if o.cell != c || o.kind != Kind::Mid || MeshObject::checksum(&b) != sum {
        return Err(format!("{rel}: not the object listed"));
    }
    Ok(Arc::new(o))
}

/// Tile `c`, with its brick's exact ground and fixed obstacles (`lot_brick`) when it
/// carries them, from the same reading of the brick (an error in them is logged, and the
/// tile kept; said once per brick, not for each of its tiles).
fn read_tile_with(
    read: &Reader,
    root: &Path,
    c: Cell,
    sum: u64,
) -> Result<(Arc<Tile>, Option<Brickwide>), String> {
    let mut placed = None;
    let t = match crate::world_bricks::of(root, c) {
        Some(b) => {
            let b = b?;
            let t = b.tile(c)?;
            let brick = c.parent(crate::world_bricks::BRICK_LEVEL);
            match b.full(brick) {
                Ok(f) => placed = f.placed.clone().map(|p| (brick.id(), p)),
                Err(e) => {
                    static SAID: Mutex<std::collections::BTreeSet<u64>> =
                        Mutex::new(std::collections::BTreeSet::new());
                    if SAID.lock().unwrap().insert(brick.id()) {
                        bevy::log::warn!(
                            "brick {}: its exact ground and obstacles not read: {e}",
                            brick.token()
                        );
                    }
                }
            }
            t
        }
        None => {
            let rel = format!("{}/{}.{sum:016x}.m7t", c.level, c.token());
            let b = read(root, &rel)?;
            let t = Tile::read(&b, sum).map_err(|e| format!("{rel}: {e}"))?;
            if t.cell != c {
                return Err(format!("{rel}: not the object listed"));
            }
            t
        }
    };
    if let Some(&k) = ROUGHNESS.get() {
        t.terrain.set_roughness(k);
    }
    Ok((Arc::new(t), placed))
}

/// An obstacle's bits (equal obstacles from two tiles are one).
pub(crate) fn bits(o: &Obstacle) -> Vec<u64> {
    let mut v = vec![o.kind as u64];
    match o.shape {
        Shape::Circle { c, r } => v.extend([0, c[0].to_bits(), c[1].to_bits(), r.to_bits()]),
        Shape::Aabb { c, half } => v.extend([1, c[0].to_bits(), c[1].to_bits(), half[0].to_bits(), half[1].to_bits()]),
        Shape::Segment { a, b, r, y } => v.extend([2, a[0].to_bits(), a[1].to_bits(), b[0].to_bits(), b[1].to_bits(), r.to_bits(), y[0].to_bits(), y[1].to_bits()]),
    }
    v
}


/// The obstacles appended to `layout`, put in its grid.
fn index(layout: &mut Layout) {
    match &mut layout.grid {
        Some(g) => g.add(&layout.obstacles),
        None => layout.grid = Some(ObstacleGrid::build(&layout.obstacles)),
    }
}

/// A tile's obstacles: its walls, buildings, rails and barriers (`Layout::road`) and its
/// parked vehicles.
fn tile_obstacles(t: &Tile) -> Vec<Obstacle> {
    let mut v = Layout::road(&t.scene).obstacles;
    for p in &t.scene.world.parked {
        if let Some(&k) = crate::vehicles::VehicleKind::ALL.get(p.kind as usize) {
            v.push(crate::vehicles::obstacle(k, p.c, p.yaw));
        }
    }
    v
}

impl World {
    /// The area whose bricks hold cell `brick` (level 11).
    pub fn area_of(&self, brick: Cell) -> Option<&AreaFrame> {
        self.areas.iter().find(|a| a.bricks.as_ref().is_some_and(|b| b.contains(&brick.id())))
    }

    /// Open area `area` of the world in `folder` (a version folder; None: the first area
    /// of `m7_scene::bake::spec::WORLD` there, else the first by name), with the ground
    /// round its start read.
    pub fn open(folder: &Path, area: Option<&str>) -> Result<World, String> {
        World::open_with(folder, area, Arc::new(read_object), retry_wait)
    }

    /// `open`, its objects read by `read` and asked for again after `retry(failures)`
    /// seconds when they could not be read.
    pub fn open_with(folder: &Path, area: Option<&str>, read: Reader, retry: fn(u32) -> f64) -> Result<World, String> {
        World::open_round(folder, area, None, read, retry)
    }

    /// The area of `folder` that holds the place `latlon` [deg], the ground round that place
    /// read first instead of its start's.
    pub fn open_for(folder: &Path, latlon: [f64; 2]) -> Result<World, String> {
        let (area, p) = crate::globe_jump::area_of_place(&areas_of(folder)?, latlon)?;
        World::open_round(folder, Some(&area), Some(p), Arc::new(read_object), retry_wait)
    }

    fn open_round(folder: &Path, area: Option<&str>, round: Option<[f64; 2]>, read: Reader, retry: fn(u32) -> f64) -> Result<World, String> {
        let t0 = std::time::Instant::now();
        let root = folder.to_path_buf();
        let dir_level = crate::world_bake::DIR_LEVEL;
        let (all, areas) = directories_of(folder)?;
        let area = match area {
            Some(a) => areas.iter().find(|x| x.name == a).ok_or(format!("{}: no area {a} (there: {})", root.display(), areas.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")))?.name.clone(),
            None => default_area(&areas).ok_or(format!("{}: no directory", root.display()))?,
        };
        let dirs: Vec<Scene> = all.into_iter().filter(|(n, _)| *n == area).map(|d| d.1).collect();
        let first = dirs.first().ok_or(format!("{}: no directory", root.display()))?;
        let frame = m7_scene::world::s2frame(first).ok_or("world directory: no frame")?;
        // The directory holding the start.
        let start = first.start;
        let face = frame.cell(start[0], start[1], dir_level).face;
        let home = frame.cell(start[0], start[1], dir_level);
        let directory = dirs.iter().find(|d| d.world.tile.as_ref().is_some_and(|t| (t.i, t.j) == (home.i, home.j))).unwrap_or(first).clone();
        // Every far object the directories list.
        let mut fars = Vec::new();
        for d in &dirs {
            let t = d.world.tile.as_ref().ok_or("world directory: no cell")?;
            let dc = Cell { face: t.face, level: t.level, i: t.i, j: t.j };
            let listed: Vec<(Cell, u64)> = dc.children(crate::world_bake::FAR_LEVEL - dc.level).zip(&d.world.kids).filter(|x| *x.1 != 0).map(|(c, &s)| (c, s)).collect();
            // (side by side: from a download they are a few megabytes the first time)
            let (root, reader) = (&root, &read);
            let read: Vec<Result<MeshObject, String>> = std::thread::scope(|sc| {
                let asks: Vec<_> = listed
                    .iter()
                    .map(|&(fc, sum)| {
                        sc.spawn(move || {
                            if let Some(b) = crate::world_bricks::of(root, fc) {
                                return b?.distant(fc);
                            }
                            let rel = format!("{}/{}.{sum:016x}.far.m7m", fc.level, fc.token());
                            let b = reader(root, &rel)?;
                            let o = MeshObject::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
                            if o.cell != fc || MeshObject::checksum(&b) != sum {
                                return Err(format!("{rel}: not the object listed"));
                            }
                            Ok(o)
                        })
                    })
                    .collect();
                asks.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for o in read {
                fars.push(Arc::new(o?));
            }
        }
        // (the seas of the directory just put together, not read again)
        let seas = crate::world_bricks::area(&root, &area).map(|region| {
            let made = region.directory_seas(false);
            let mut s = SeaCells { region, cells: HashMap::new(), whole: false, next: 0.0 };
            s.take(made, 0.0);
            Mutex::new(s)
        });
        let (jtx, jrx) = channel::<Job>();
        let (dtx, drx) = channel::<Done>();
        let jrx = Arc::new(Mutex::new(jrx));
        let dropped: Arc<Mutex<HashSet<(u8, u32, u32)>>> = Arc::default();
        for _ in 0..WORKERS {
            let (jrx, dtx, root, read, dropped) = (jrx.clone(), dtx.clone(), root.clone(), read.clone(), dropped.clone());
            std::thread::spawn(move || loop {
                let job = match jrx.lock().unwrap().recv() {
                    Ok(j) => j,
                    Err(_) => return,
                };
                let (Job::Mid(c, _) | Job::Tile(c, _)) = job;
                if dropped.lock().unwrap().remove(&(c.level, c.i, c.j)) {
                    continue;
                }
                let d = match job {
                    Job::Mid(c, s) => Done::Mid(c, read_mid(&read, &root, c, s)),
                    Job::Tile(c, s) => Done::Tile(c, read_tile_with(&read, &root, c, s).map(|(t, b)| {
                        let o = tile_obstacles(&t).into_iter().map(|o| (bits(&o), o)).collect();
                        (t, o, b)
                    })),
                };
                if dtx.send(d).is_err() {
                    return;
                }
            });
        }
        let w = World {
            root,
            area,
            areas,
            directory,
            frame,
            face,
            seas,
            terrain: Arc::new(WorldTerrain::new(frame)),
            fars,
            mids: RwLock::new(HashMap::new()),
            index: Mutex::new(Index::default()),
            jobs: Mutex::new(jtx),
            done: Mutex::new(drx),
            dropped,
            opened: std::time::Instant::now(),
            retry,
            placed: Mutex::new(Default::default()),
        };
        // The ground round the start (or the place asked for), read now (in parallel).
        let s = round.unwrap_or([start[0], start[1]]);
        let mids: Vec<(Cell, u64)> = w.wanted_mids(s);
        let (root, read) = (&w.root, &read);
        let got: Vec<_> = std::thread::scope(|sc| mids.iter().map(|&(c, sum)| sc.spawn(move || (c, read_mid(read, root, c, sum)))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        // (round a place asked for, what could not be read is asked for again as in driving)
        let again = |c: Cell, why: String| match round {
            Some(_) => {
                w.failed(&mut w.index.lock().unwrap(), c, why, w.now());
                Ok(())
            }
            None => Err(why),
        };
        for (c, r) in got {
            match r {
                Ok(o) => _ = w.mids.write().unwrap().insert((c.i, c.j), o),
                Err(e) => again(c, e)?,
            }
        }
        let tiles = w.wanted_tiles(s);
        let got: Vec<_> = std::thread::scope(|sc| tiles.iter().map(|&(c, sum)| sc.spawn(move || (c, read_tile_with(read, root, c, sum)))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        for (c, r) in got {
            match r {
                Ok((t, b)) => {
                    w.terrain.insert(t);
                    b.into_iter().for_each(|b| w.keep_placed(b));
                }
                Err(e) => again(c, e)?,
            }
        }
        bevy::log::info!(
            "world {} ({}): {} directories, {} far objects, {} mid and {} tiles round {} read in {:.2} s",
            w.root.display(),
            w.area,
            dirs.len(),
            w.fars.len(),
            w.mids.read().unwrap().len(),
            w.terrain.loaded().len(),
            if round.is_some() { "the place" } else { "the start" },
            t0.elapsed().as_secs_f64()
        );
        Ok(w)
    }

    /// The seas of the region's level-9 cells (put together again first when a header
    /// could not be read and it is time to try again); None for format v10.
    fn sea_cells(&self) -> Option<std::sync::MutexGuard<'_, SeaCells>> {
        let mut s = self.seas.as_ref()?.lock().unwrap_or_else(|e| e.into_inner());
        let now = self.now();
        if !s.whole && now >= s.next {
            let made = s.region.directory_seas(true);
            s.take(made, now);
        }
        Some(s)
    }

    /// The sea level within `reach` of `p` [m]: the highest of the seas of the level-9
    /// cells there (each header's own), None where none has one. Format v10: the
    /// directory's, everywhere.
    pub fn sea_within(&self, p: [f64; 2], reach: f64) -> Option<f64> {
        let Some(s) = self.sea_cells() else {
            return self.directory.has_sea().then_some(self.directory.sea_level);
        };
        let sea = |(&id, &level): (&u64, &f64)| Cell::from_id(id).filter(|c| level > m7_scene::format::NO_SEA + 1.0 && dist_to(&self.frame, *c, p) <= reach).map(|_| level);
        s.cells.iter().filter_map(sea).max_by(f64::total_cmp)
    }

    /// The mid cells within `MID_WANT` of `p` that a far object lists, with their checksums.
    fn wanted_mids(&self, p: [f64; 2]) -> Vec<(Cell, u64)> {
        let lvl = crate::world_bake::MID_LEVEL;
        let mut out = Vec::new();
        for far in &self.fars {
            for (mc, &sum) in far.cell.children(lvl - far.cell.level).zip(&far.kids) {
                if sum != 0 && dist_to(&self.frame, mc, p) <= MID_WANT {
                    out.push((mc, sum));
                }
            }
        }
        out
    }

    /// The tile cells within `TILE_WANT` of `p` that a mid object in memory lists, with
    /// their checksums.
    fn wanted_tiles(&self, p: [f64; 2]) -> Vec<(Cell, u64)> {
        let mids = self.mids.read().unwrap();
        let mut out = Vec::new();
        for c in self.terrain.cells_near(p[0], p[1], TILE_WANT) {
            let m = c.parent(crate::world_bake::MID_LEVEL);
            let Some(mid) = mids.get(&(m.i, m.j)) else { continue };
            if let Some(&sum) = mid.kids.get(child_index(m, c)).filter(|&&s| s != 0) {
                out.push((c, sum));
            }
        }
        out
    }

    /// The obstacles (with their bits) not yet in `layout`, added, to its grid too.
    /// Returns how many were added.
    fn add_obstacles(&self, layout: &mut Layout, obstacles: Vec<(Vec<u64>, Obstacle)>) -> usize {
        let mut idx = self.index.lock().unwrap();
        let mut n = 0;
        for (b, o) in obstacles {
            if idx.obstacles.insert(b) {
                layout.obstacles.push(o);
                n += 1;
            }
        }
        index(layout);
        n
    }

    /// The lot's exact piece the props `lp` were put by (its brick's piece named
    /// `lot_brick::LOT`), with its terrain: what `world::sync_lot_on_bricks` draws the lot
    /// on and the runs drive it by, the same placement as the props'.
    pub fn lot_piece(
        &self,
        lp: &crate::layout::LotProps,
    ) -> Option<(crate::lot_brick::Piece, Arc<crate::training::LotTerrain>)> {
        let kept = self.placed.lock().unwrap();
        kept.get(&lp.brick)?
            .pieces
            .iter()
            .find(|(p, _)| p.name == crate::lot_brick::LOT)
            .cloned()
    }

    /// A brick's own ground and fixed obstacles, read: kept, and its exact pieces put in the
    /// physics (once).
    fn keep_placed(&self, (id, p): Brickwide) {
        let mut kept = self.placed.lock().unwrap();
        if kept.contains_key(&id) {
            return;
        }
        for e in p.exact(id) {
            self.terrain.set_exact(e);
        }
        kept.insert(id, p);
    }

    /// The obstacles of the bricks kept (`keep_placed`) not yet in `layout`, appended: each
    /// brick's once, in one block in their written order (kept out of the tiles' matching
    /// by bits: a brick's own are its own), then the props of each of its pieces named
    /// `lot_brick::LOT` (the lot's cones and its challenges'), placed by that piece's
    /// placement, once for the name (stage 4a has one platform).
    fn add_placed(&self, layout: &mut Layout) -> usize {
        let kept = self.placed.lock().unwrap();
        let mut idx = self.index.lock().unwrap();
        let mut n = 0;
        for (&id, p) in kept.iter() {
            if !idx.placed_added.insert(id) {
                continue;
            }
            layout.obstacles.extend_from_slice(&p.obstacles);
            n += p.obstacles.len();
            for (piece, _) in &p.pieces {
                if piece.name != crate::lot_brick::LOT || !idx.props_on.insert(piece.name.clone()) {
                    continue;
                }
                // (the cones before these have their places by the rule of their own)
                let rest = (
                    [
                        f64::NEG_INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::INFINITY,
                    ],
                    false,
                );
                let before = layout.cones.len();
                layout.placed_cones.resize(before, rest);
                let props = crate::lot_brick::props(piece.at);
                layout.lot_props = Some(crate::layout::LotProps {
                    brick: id,
                    at: piece.at,
                    first: before,
                    own: Layout::parking_lot().lot_cones,
                });
                for c in props {
                    layout.placed_cones.push((c.bounds, c.out));
                    layout.cones.push(c.at);
                }
            }
        }
        index(layout);
        n
    }

    /// The layout of the world at the start: its obstacles so far and its start.
    pub fn layout(&self) -> Layout {
        {
            let mut idx = self.index.lock().unwrap();
            idx.obstacles.clear();
            idx.placed_added.clear();
            idx.props_on.clear();
        }
        let mut l = Layout::default();
        let obstacles = self.terrain.loaded().into_iter().filter_map(|c| self.tile(c)).flat_map(|t| tile_obstacles(&t)).map(|o| (bits(&o), o)).collect();
        self.add_obstacles(&mut l, obstacles);
        self.add_placed(&mut l);
        let s = self.directory.start;
        l.spawn = ([s[0], s[1]], s[2]);
        l
    }

    /// Every frame: take what the loaders finished, ask for what came into reach, let go of
    /// what is far behind. Adds new tiles' obstacles to `layout`. Returns whether the tiles
    /// in memory changed.
    pub fn pump(&self, p: [f64; 2], layout: &mut Layout) -> bool {
        self.pump_round(&[p], layout)
    }

    /// `pump` with the ground kept round several places (a replayed car and the live one).
    pub fn pump_round(&self, ps: &[[f64; 2]], layout: &mut Layout) -> bool {
        let ahead = self.index.lock().unwrap().ahead;
        let ps: Vec<[f64; 2]> = ps.iter().copied().chain(ahead).collect();
        let ps = &ps[..];
        let mut new_obstacles = Vec::new();
        let mut new_placed = Vec::new();
        let mut changed = false;
        // (a mid object read lists tiles not known before: they are asked for at once, or a
        // car standing still where no mid was in memory would wait for them for ever)
        let mut mid_read = false;
        let done: Vec<Done> = self.done.lock().unwrap().try_iter().collect();
        let now = self.now();
        let retry_due;
        {
            let mut idx = self.index.lock().unwrap();
            for d in done {
                match d {
                    Done::Mid(c, r) => {
                        self.dropped.lock().unwrap().remove(&(c.level, c.i, c.j));
                        idx.mid_pending.remove(&(c.i, c.j));
                        match r {
                            Ok(o) => {
                                self.mids.write().unwrap().insert((c.i, c.j), o);
                                idx.failed.remove(&(c.level, c.i, c.j));
                                mid_read = true;
                            }
                            Err(e) => self.failed(&mut idx, c, e, now),
                        }
                    }
                    Done::Tile(c, r) => {
                        self.dropped.lock().unwrap().remove(&(c.level, c.i, c.j));
                        idx.tile_pending.remove(&(c.i, c.j));
                        match r {
                            Ok((t, o, b)) => {
                                self.terrain.insert(t);
                                idx.failed.remove(&(c.level, c.i, c.j));
                                new_obstacles.extend(o);
                                new_placed.extend(b);
                                changed = true;
                            }
                            Err(e) => self.failed(&mut idx, c, e, now),
                        }
                    }
                }
            }
            // (an object that could not be read, due to be asked for again: the car may be
            // standing still, held by it)
            retry_due = idx.failed.values().any(|f| f.next <= now);
        }
        if changed {
            let t0 = std::time::Instant::now();
            for b in new_placed {
                self.keep_placed(b);
            }
            let n = self.add_obstacles(layout, new_obstacles) + self.add_placed(layout);
            bevy::log::info!("world: {} tiles in memory; {n} obstacles added ({} in all) in {:.1} ms", self.terrain.loaded().len(), layout.obstacles.len(), t0.elapsed().as_secs_f64() * 1e3);
        }
        // A look round every 25 m.
        let moved = {
            let idx = self.index.lock().unwrap();
            idx.last.len() != ps.len() || idx.last.iter().zip(ps).any(|(q, p)| (q[0] - p[0]).hypot(q[1] - p[1]) > 25.0)
        };
        if moved || changed || mid_read || retry_due {
            self.look_round(ps);
        }
        changed
    }

    /// The ground round `p` too is read and kept from now on, wherever the car is; None: the
    /// car's alone again.
    pub fn keep_round(&self, p: Option<[f64; 2]>) {
        self.index.lock().unwrap().ahead = p;
    }

    /// Whether every mid object the view reaches from `p` is in memory, or could not be read.
    pub fn mids_near(&self, p: [f64; 2]) -> bool {
        let wanted = self.wanted_mids(p);
        let (idx, have) = (self.index.lock().unwrap(), self.mids.read().unwrap());
        wanted.iter().all(|(c, _)| have.contains_key(&(c.i, c.j)) || idx.failed.contains_key(&(c.level, c.i, c.j)))
    }

    /// Why the ground within `reach` of `p` cannot be had: an object there that could not be
    /// read `tries` times.
    pub fn lost(&self, p: [f64; 2], reach: f64, tries: u32) -> Option<String> {
        let idx = self.index.lock().unwrap();
        let there = |&(level, i, j): &(u8, u32, u32)| dist_to(&self.frame, Cell { face: self.face, level, i, j }, p) <= reach;
        idx.failed.iter().find(|(c, f)| f.tries >= tries && there(c)).map(|(_, f)| f.why.clone())
    }

    /// What could not be read is asked for again at once, its tries counted anew.
    pub fn try_again(&self) {
        let mut idx = self.index.lock().unwrap();
        idx.failed.clear();
        idx.last.clear();
    }

    /// Why no car can be put on the ground at `p` (its bricks read): there is none, or it is
    /// under the sea.
    pub fn no_ground(&self, p: [f64; 2]) -> Option<String> {
        if self.terrain.tile_at(p[0], p[1]).is_none() {
            return Some("there is none in the world's bricks (out at sea or beyond the area)".into());
        }
        // (the seabed: a brick, under the sea's surface)
        let h = m7_physics::Terrain::height(&*self.terrain, p[0], p[1]);
        let sea = self.sea_within(p, 0.0).filter(|&sea| h < sea)?;
        Some(format!("it is out at sea, {:.0} m down", sea - h))
    }

    /// Seconds since the world was opened.
    fn now(&self) -> f64 {
        self.opened.elapsed().as_secs_f64()
    }

    /// Object `c` could not be read: asked for again after a pause that grows.
    fn failed(&self, idx: &mut Index, c: Cell, why: String, now: f64) {
        let tries = idx.failed.get(&(c.level, c.i, c.j)).map_or(0, |f| f.tries) + 1;
        let wait = (self.retry)(tries);
        bevy::log::warn!("world: {why} (try {tries}; asked for again in {wait:.0} s)");
        idx.failed.insert((c.level, c.i, c.j), Failed { why, tries, next: now + wait });
    }

    /// While the ground within `reach` of `p` is not there because an object in that reach
    /// could not be read: what, and when it is asked for again (for the screen).
    pub fn hold_note(&self, p: [f64; 2], reach: f64) -> Option<String> {
        let now = self.now();
        let idx = self.index.lock().unwrap();
        let near = idx.failed.iter().filter(|((level, i, j), _)| dist_to(&self.frame, Cell { face: self.face, level: *level, i: *i, j: *j }, p) <= reach);
        let f = near.min_by(|a, b| a.1.next.total_cmp(&b.1.next))?.1;
        let left = f.next - now;
        Some(match left.is_finite() && left > 0.5 {
            true => format!("the ground could not all be read ({}): trying again in {left:.0} s", f.why),
            false => format!("the ground could not all be read ({}): trying again", f.why),
        })
    }

    fn look_round(&self, ps: &[[f64; 2]]) {
        let jobs = self.jobs.lock().unwrap();
        // (each place's own, an object two of them want once)
        let all = |of: &dyn Fn([f64; 2]) -> Vec<(Cell, u64)>| {
            let mut seen = HashSet::new();
            ps.iter().flat_map(|&p| of(p)).filter(|(c, _)| seen.insert((c.i, c.j))).collect::<Vec<_>>()
        };
        let mids = all(&|p| self.wanted_mids(p));
        let tiles = all(&|p| self.wanted_tiles(p));
        let dist = |c: Cell| ps.iter().map(|&p| dist_to(&self.frame, c, p)).fold(f64::INFINITY, f64::min);
        let now = self.now();
        let mut idx = self.index.lock().unwrap();
        idx.last = ps.to_vec();
        // (what was asked for and lies far from every place kept now is dropped before a
        // loader comes to it; wanted again in time, it is still asked for)
        let mut dropped = self.dropped.lock().unwrap();
        let idx = &mut *idx;
        let mut still = |level: u8, far: f64, &(i, j): &(u32, u32)| {
            let near = dist(Cell { face: self.face, level, i, j }) <= far;
            if !near {
                dropped.insert((level, i, j));
                // (one that had failed before: no longer in flight, due at once)
                if let Some(f) = idx.failed.get_mut(&(level, i, j)) {
                    f.next = now;
                }
            }
            near
        };
        idx.mid_pending.retain(|k| still(crate::world_bake::MID_LEVEL, MID_DROP, k));
        idx.tile_pending.retain(|k| still(TILE_LEVEL, TILE_DROP, k));
        // (an object due again and no longer wanted: forgotten, asked for anew when it is)
        idx.failed.retain(|&(level, i, j), f| f.next > now || mids.iter().chain(&tiles).any(|(c, _)| (c.level, c.i, c.j) == (level, i, j)));
        {
            let have = self.mids.read().unwrap();
            let mut near: Vec<&(Cell, u64)> = mids.iter().filter(|(c, _)| !have.contains_key(&(c.i, c.j))).collect();
            near.sort_by(|a, b| dist(a.0).total_cmp(&dist(b.0)));
            for &&(c, s) in &near {
                if !idx.mid_pending.contains(&(c.i, c.j)) && idx.failed.get(&(c.level, c.i, c.j)).is_none_or(|f| f.next <= now) {
                    idx.mid_pending.insert((c.i, c.j));
                // (in flight: not due again until it has failed again)
                if let Some(f) = idx.failed.get_mut(&(c.level, c.i, c.j)) {
                    f.next = f64::INFINITY;
                }
                    if !dropped.remove(&(c.level, c.i, c.j)) {
                        let _ = jobs.send(Job::Mid(c, s));
                    }
                }
            }
        }
        let mut near: Vec<&(Cell, u64)> = tiles.iter().filter(|(c, _)| !self.terrain.has(*c)).collect();
        near.sort_by(|a, b| dist(a.0).total_cmp(&dist(b.0)));
        for &&(c, s) in &near {
            if !idx.tile_pending.contains(&(c.i, c.j)) && idx.failed.get(&(c.level, c.i, c.j)).is_none_or(|f| f.next <= now) {
                idx.tile_pending.insert((c.i, c.j));
                // (in flight: not due again until it has failed again)
                if let Some(f) = idx.failed.get_mut(&(c.level, c.i, c.j)) {
                    f.next = f64::INFINITY;
                }
                if !dropped.remove(&(c.level, c.i, c.j)) {
                    let _ = jobs.send(Job::Tile(c, s));
                }
            }
        }
        // Let go of what is far behind.
        for c in self.terrain.loaded() {
            if dist(c) > TILE_DROP {
                self.terrain.remove(c);
            }
        }
        self.mids.write().unwrap().retain(|&(i, j), _| dist(Cell { face: self.face, level: crate::world_bake::MID_LEVEL, i, j }) <= MID_DROP);
    }

    /// Whether the ground round `p` is there: every tile within `HOLD_REACH` is in memory,
    /// or known not to exist (its mid object is in memory and lists none).
    pub fn ready_near(&self, p: [f64; 2]) -> bool {
        self.ready_within(p, HOLD_REACH)
    }

    /// Whether every tile within `reach` of `p` is in memory or known not to exist (as
    /// `ready_near`; the store asks for the tiles within `TILE_WANT`).
    pub fn ready_within(&self, p: [f64; 2], reach: f64) -> bool {
        let mids = self.mids.read().unwrap();
        self.terrain.cells_near(p[0], p[1], reach).into_iter().all(|c| {
            if self.terrain.has(c) {
                return true;
            }
            let m = c.parent(crate::world_bake::MID_LEVEL);
            match mids.get(&(m.i, m.j)) {
                Some(mid) => mid.kids.get(child_index(m, c)).is_none_or(|&s| s == 0),
                // (no mid there: either beyond the world, or not read yet; a far object
                // lists the mids that exist)
                None => !self.fars.iter().any(|f| f.cell.contains(m) && f.kids.get(child_index(f.cell, m)).is_some_and(|&s| s != 0)),
            }
        })
    }

    /// Reads the ground within a road's reach of `p` and waits for it (a tool's or a test's:
    /// the game goes on meanwhile). Whether it could be had.
    pub fn read_round(&self, p: [f64; 2], layout: &mut Layout) -> bool {
        let t0 = std::time::Instant::now();
        while !self.ready_within(p, crate::globe_jump::ROAD_REACH) {
            self.pump(p, layout);
            if t0.elapsed().as_secs_f64() > crate::globe_jump::GIVE_UP {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        true
    }

    /// The checksums of tile `t`'s chunks at `kind`, by chunk cell (the tile in memory).
    pub fn chunks_of(&self, t: &Tile, kind: Kind) -> Vec<(Cell, u64)> {
        let lvl = crate::world_bake::CHUNK_LEVEL;
        let j = if kind == Kind::ChunkFull { 1 } else { 0 };
        t.cell.children(lvl - t.cell.level).enumerate().filter_map(|(k, c)| t.scene.world.kids.get(2 * k + j).filter(|&&s| s != 0).map(|&s| (c, s))).collect()
    }

    /// The tile of cell `c` (level `TILE_LEVEL`), if in memory.
    pub fn tile(&self, c: Cell) -> Option<Arc<Tile>> {
        // (the mean of its corners is inside it: a cell is convex)
        let k = self.frame.corners(c);
        let m = [0.25 * (k[0][0] + k[1][0] + k[2][0] + k[3][0]), 0.25 * (k[0][1] + k[1][1] + k[2][1] + k[3][1])];
        self.terrain.tile_at(m[0], m[1]).filter(|t| t.cell == c)
    }

    /// The tile holding chunk cell `c`, if in memory.
    pub fn tile_of(&self, c: Cell) -> Option<Arc<Tile>> {
        self.tile(c.parent(TILE_LEVEL))
    }
}

/// Index of `c` among `parent`'s descendants of its level, row by row.
fn child_index(parent: Cell, c: Cell) -> usize {
    let d = c.level - parent.level;
    let (di, dj) = (c.i - (parent.i << d), c.j - (parent.j << d));
    (dj as usize) << d | di as usize
}

/// Distance from `p` to cell `c`'s bounding box in the frame [m].
pub fn dist_to(f: &S2Frame, c: Cell, p: [f64; 2]) -> f64 {
    let b = f.bbox(c);
    let dx = (b[0] - p[0]).max(p[0] - b[1]).max(0.0);
    let dz = (b[2] - p[1]).max(p[1] - b[3]).max(0.0);
    dx.hypot(dz)
}

/// The area a world opens in when none is asked for: the first of
/// `m7_scene::bake::spec::WORLD` that the folder holds, else the first by name.
/// (The lot's platform, `lot_brick::LOT`, is a place G goes to, not a folder's start: it is
/// the default only alone.)
fn default_area(areas: &[AreaFrame]) -> Option<String> {
    m7_scene::bake::spec::WORLD
        .iter()
        .find(|w| areas.iter().any(|a| a.name == w.name))
        .map(|w| w.name.to_string())
        .or_else(|| {
            areas
                .iter()
                .find(|a| a.name != crate::lot_brick::LOT)
                .or(areas.first())
                .map(|a| a.name.clone())
        })
}

/// A folder's directories, every area's parts (area, scene), and every area's frame,
/// sorted by name. Listed in a baked folder; of a download, which cannot be listed, found
/// through its index or from the places known to be in the world (`world_fetch`).
fn directories_of(folder: &Path) -> Result<(Vec<(String, Scene)>, Vec<AreaFrame>), String> {
    // (a folder of scene bricks: an area per frame, `world_bricks`)
    if let Some(r) = crate::world_bricks::regions(folder) {
        let r = r?;
        let areas = r.iter().map(|b| AreaFrame { name: b.area.clone(), frame: b.frame, bricks: Some(Arc::new(b.brick_cells())) }).collect();
        return Ok((r.iter().flat_map(|b| b.directories().into_iter().map(|d| (b.area.clone(), d))).collect(), areas));
    }
    let root = folder.to_path_buf();
    let dir_level = crate::world_bake::DIR_LEVEL;
    let fetched = crate::world_fetch::fetched_at(folder).map(|f| f.directories(&crate::world_fetch::seeds()));
    let objects: Vec<(Cell, Vec<u8>)> = if let Some(found) = fetched {
        found?
    } else {
        let rd = std::fs::read_dir(root.join(dir_level.to_string())).map_err(|e| format!("{}: {e}", root.display()))?;
        let mut cells: Vec<Cell> = rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".m7t").and_then(Cell::from_token)).filter(|c| c.level == dir_level).collect();
        cells.sort();
        cells.into_iter().map(|c| read_object(&root, &crate::world_fetch::directory_name(c)).map(|b| (c, b))).collect::<Result<_, _>>()?
    };
    let mut all: Vec<(String, Scene)> = Vec::new();
    for (c, b) in objects {
        all.extend(crate::globe_world::directory_parts(&b, c).map_err(|e| format!("{}: {e}", crate::world_fetch::directory_name(c)))?);
    }
    let mut areas: Vec<AreaFrame> = Vec::new();
    for (name, d) in &all {
        if !areas.iter().any(|a| &a.name == name) {
            let frame = m7_scene::world::s2frame(d).ok_or(format!("world directory of {name}: no frame"))?;
            areas.push(AreaFrame { name: name.clone(), frame, bricks: None });
        }
    }
    areas.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((all, areas))
}

/// Every area of the world folder `root`, with its frame, without opening one (the open
/// world's list, when that is of the same folder).
pub fn areas_of(root: &Path) -> Result<Vec<AreaFrame>, String> {
    if let Some(open) = OPEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|o| o.root == root) {
        return Ok(open.areas.clone());
    }
    Ok(directories_of(root)?.1)
}

/// `--road-roughness`: the scale of the roads' roughness, given to every tile as it is read.
pub static ROUGHNESS: std::sync::OnceLock<f64> = std::sync::OnceLock::new();

/// The world opened last.
static OPEN: Mutex<Option<Arc<World>>> = Mutex::new(None);

/// Whether a world has been opened this run.
pub fn is_open() -> bool {
    OPEN.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The world open last, whatever folder it is of; before any, the default area of this
/// run's own.
pub fn world() -> Result<Arc<World>, String> {
    if let Some(open) = OPEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(open.clone());
    }
    let f = folder().ok_or_else(crate::world_fetch::no_world)?;
    open_at(&f, None)
}

/// The world open last, if it is of the folder `root`.
pub fn opened(root: &Path) -> Option<Arc<World>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|w| w.root == root)
}

/// `w`, opened beside the open world, is the one open from now on (`open_at` finds it).
pub fn take_in(w: Arc<World>) {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
}

/// Area `area` (None: the default one) of the world folder `root`. The last opened is kept:
/// asked again for the same folder and area, the same; else opened anew, and the one before
/// let go once nothing holds it. An open world reads from its own `root` for as long as it
/// is held, whatever is opened after it.
pub fn open_at(root: &Path, area: Option<&str>) -> Result<Arc<World>, String> {
    let mut w = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(open) = w.as_ref().filter(|o| o.root == root && area.is_some_and(|a| a == o.area)) {
        return Ok(open.clone());
    }
    let opened = Arc::new(World::open(root, area)?);
    *w = Some(opened.clone());
    Ok(opened)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_indexes_are_row_by_row() {
        let p = Cell { face: 2, level: 11, i: 36, j: 774 };
        assert_eq!(child_index(p, p.child(1, 0, 2)), 1);
        assert_eq!(child_index(p, p.child(0, 1, 2)), 4);
        assert_eq!(child_index(p, p.child(3, 3, 2)), 15);
        for (k, c) in p.children(2).enumerate() {
            assert_eq!(child_index(p, c), k);
        }
    }

    /// A brick of the coast road (the start's, cut from the scene file, whose ground stands
    /// for the measured one) read from its folder and from a zip of it: every object the
    /// same bytes, and the same world opened, ground, obstacles and pictures.
    #[test]
    fn a_zip_of_bricks_opens_as_its_folder() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("the coast road is not baked: skipped");
            return;
        };
        let dir = std::env::temp_dir().join(format!("m7-store-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (root, file) = (dir.join(m7_scene::bricks::FOLDER), dir.join("pack.zip"));
        let f = m7_scene::world::s2frame(&road.scene).unwrap();
        let s = road.scene.start;
        let home = f.cell(s[0], s[1], crate::world_bricks::BRICK_LEVEL);
        crate::world_bricks::bake_road(&road, &road.scene, &f, &root, Some(&[home])).unwrap();
        m7_scene::brick_zip::pack(&root, &file).unwrap();

        let of_folder = crate::world_bricks::Bricks::open_uncached(&root).unwrap();
        let of_zip = crate::world_bricks::Bricks::open_uncached(&file).unwrap();
        assert!(of_folder.rows == of_zip.rows && !of_zip.rows.is_empty());
        for (&(id, kind), &sum) in &of_zip.rows {
            let rel = m7_scene::bricks::path(kind, Cell::from_id(id).unwrap(), sum);
            assert!(read_object(&file, &rel).unwrap() == std::fs::read(root.join(&rel)).unwrap(), "{rel}");
        }
        let (a, b) = (World::open(&root, None).unwrap(), World::open(&file, None).unwrap());
        assert!(a.areas[0].bricks.is_some() && a.areas[0].bricks == b.areas[0].bricks);
        let tiles = |w: &World| w.terrain.loaded().into_iter().map(|c| (c.i, c.j)).collect::<std::collections::BTreeSet<_>>();
        assert!(!tiles(&a).is_empty());
        assert_eq!(tiles(&a), tiles(&b));
        let obstacles = |w: &World| w.layout().obstacles.iter().map(bits).collect::<HashSet<_>>();
        assert!(obstacles(&a) == obstacles(&b));
        let height = |w: &World| m7_physics::Terrain::height(&*w.terrain, s[0], s[1]).to_bits();
        assert_eq!(height(&a), height(&b));
        let picture = |root: &Path| crate::world_bricks::of(root, home).unwrap().unwrap().distant(home).unwrap().to_bytes();
        assert!(picture(&root) == picture(&file));
        // (cut short: refused in words, not taken for a folder)
        let short = dir.join("short.zip");
        std::fs::write(&short, &std::fs::read(&file).unwrap()[..100_000]).unwrap();
        let e = World::open(&short, None).err().unwrap();
        assert!(e.matches("short.zip").count() == 1 && e.contains("cut short"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A small world on face 0 (the coast road's frame point) with two far objects 19 km
    /// apart, each listing one mid that lists one tile, written in `dir`: its tiles (the
    /// start's, the far end's, with `beside` a third next to the far end's) and the far
    /// end's point. With `ground`, the tiles' ground is flat at that height.
    pub(crate) fn far_world(dir: &Path, ground: Option<f32>, beside: bool) -> (Vec<Cell>, [f64; 2]) {
        use crate::globe_world::tests::{directory_scene, kids, picture};
        use crate::world_bake::{DIR_LEVEL, FAR_LEVEL, MID_LEVEL};
        use m7_scene::format::{FrameRec, TileRec};
        use std::collections::BTreeSet;
        std::fs::remove_dir_all(dir).ok();
        let put = |rel: &str, bytes: &[u8]| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
        };
        let t = m7_scene::geo::Tangent::new(38.02, 14.137);
        let f = S2Frame::of(&t);
        let frame = FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez };
        let rec = |c: Cell| TileRec { face: c.face, level: c.level, i: c.i, j: c.j, area: "coast".into(), margin: 0.0, bake: 1 };
        let (home, there) = ([0.0, 0.0], [-19_000.0, -2_000.0]);
        let mut tiles = vec![f.cell(home[0], home[1], TILE_LEVEL), f.cell(there[0], there[1], TILE_LEVEL)];
        if beside {
            tiles.push(Cell { i: tiles[1].i + 1, ..tiles[1] });
        }
        let d = tiles[0].parent(DIR_LEVEL);
        assert!(tiles.iter().all(|c| c.face == 0 && c.parent(DIR_LEVEL) == d));
        assert_ne!(tiles[0].parent(FAR_LEVEL), tiles[1].parent(FAR_LEVEL));
        let mut sums = Vec::new();
        for &c in &tiles {
            let mut s = directory_scene(d, Vec::new(), Vec::new());
            s.world.frame = Some(frame);
            s.world.tile = Some(rec(c));
            if let Some(h) = ground {
                // (a flat lattice over the tile's box, 32 m cells)
                let b = f.bbox(c);
                let (nx, nz) = (((b[1] - b[0]) / 32.0).ceil() as usize + 2, ((b[3] - b[2]) / 32.0).ceil() as usize + 2);
                s.grid.fine = m7_scene::lattice::Lattice::from_dense(b[0] - 32.0, b[2] - 32.0, 32.0, nx, nz, 16, &vec![h; nx * nz]);
            }
            let file = s.to_bytes();
            let sum = m7_scene::world::file_checksum(&file);
            put(&format!("{}/{}.{sum:016x}.m7t", c.level, c.token()), &m7_scene::world::object_bytes(&file));
            sums.push((c, sum));
        }
        // (each mid and far object once, listing its children)
        let mut mids = Vec::new();
        for m in tiles.iter().map(|c| c.parent(MID_LEVEL)).collect::<BTreeSet<_>>() {
            let b = picture(m, Kind::Mid, kids(m, TILE_LEVEL - MID_LEVEL, &sums));
            let sum = MeshObject::checksum(&b);
            put(&format!("{}/{}.{sum:016x}.mid.m7m", m.level, m.token()), &b);
            mids.push((m, sum));
        }
        let mut fars = Vec::new();
        for far in tiles.iter().map(|c| c.parent(FAR_LEVEL)).collect::<BTreeSet<_>>() {
            let b = picture(far, Kind::Far, kids(far, MID_LEVEL - FAR_LEVEL, &mids));
            let sum = MeshObject::checksum(&b);
            put(&format!("{}/{}.{sum:016x}.far.m7m", far.level, far.token()), &b);
            fars.push((far, sum));
        }
        let mut s = directory_scene(d, kids(d, FAR_LEVEL - DIR_LEVEL, &fars), Vec::new());
        s.world.frame = Some(frame);
        s.origin_latlon = [38.02, 14.137];
        s.start = [home[0], home[1], 0.5];
        put(&format!("{DIR_LEVEL}/{}.m7t", d.token()), &crate::globe_world::tests::dir_object(&s));
        (tiles, there)
    }

    /// The far world opened at its start, then asked for the ground at the other end,
    /// beyond `MID_WANT` of the start (`--at` far from the start, or a jump): no mid there
    /// is in memory at the first look round, so the tiles must be asked for when the mid
    /// arrives, though the car stands still.
    #[test]
    fn a_far_jump_reads_the_ground_there() {
        let dir = std::env::temp_dir().join(format!("m7-world-jump-{}", std::process::id()));
        let (tiles, there) = far_world(&dir, None, false);
        let w = World::open(&dir, None).unwrap();
        assert_eq!((w.face, w.fars.len()), (0, 2));
        assert!(w.terrain.has(tiles[0]) && !w.terrain.has(tiles[1]));
        let mut layout = w.layout();
        // (the car stands at the far end; frames as the game gives them, at most 2 s)
        let p = there;
        let t0 = std::time::Instant::now();
        while !w.ready_near(p) && t0.elapsed().as_secs_f64() < 2.0 {
            w.pump(p, &mut layout);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (ready, has) = (w.ready_near(p), w.terrain.has(tiles[1]));
        std::fs::remove_dir_all(&dir).ok();
        assert!(ready && has, "ground at the far end: ready {ready}, tile in memory {has}");
    }

    /// The ground asked for at a place left at once is dropped before a loader comes to it, and
    /// is had all the same when it is wanted again; a place kept beside the car's stays, the
    /// car's too.
    #[test]
    fn ground_wanted_no_more_is_dropped() {
        let dir = std::env::temp_dir().join(format!("m7-world-dropped-{}", std::process::id()));
        let (tiles, there) = far_world(&dir, None, false);
        let gate = Arc::new(Mutex::new(()));
        let (held, g, reads) = (gate.clone(), gate.lock().unwrap(), Arc::new(Mutex::new(Vec::new())));
        let (log, open) = (reads.clone(), Arc::new(std::sync::atomic::AtomicBool::new(true)));
        let waits = open.clone();
        let reader: Reader = Arc::new(move |root: &Path, rel: &str| {
            // (once the world is open a read waits at the gate)
            if !waits.load(std::sync::atomic::Ordering::SeqCst) {
                drop(held.lock().unwrap());
                log.lock().unwrap().push(rel.to_string());
            }
            read_object(root, rel)
        });
        let w = World::open_with(&dir, None, reader, |_| 0.02).unwrap();
        open.store(false, std::sync::atomic::Ordering::SeqCst);
        let mut layout = w.layout();
        let home = [0.0, 0.0];
        let pending = |w: &World| {
            let idx = w.index.lock().unwrap();
            idx.mid_pending.len() + idx.tile_pending.len()
        };
        w.pump(there, &mut layout);
        assert!(pending(&w) > 0);
        w.pump(home, &mut layout);
        let far_mid = tiles[1].parent(crate::world_bake::MID_LEVEL);
        assert!(!w.index.lock().unwrap().mid_pending.contains(&(far_mid.i, far_mid.j)), "still asked for");
        // Wanted again, kept beside the car's.
        w.keep_round(Some(there));
        w.pump(home, &mut layout);
        drop(g);
        let until = |done: &dyn Fn() -> bool, layout: &mut Layout| {
            let t0 = std::time::Instant::now();
            while !done() {
                assert!(t0.elapsed().as_secs() < 5, "never read: {:?}", reads.lock().unwrap());
                w.pump(home, layout);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        until(&|| w.terrain.has(tiles[1]) && w.terrain.has(tiles[0]), &mut layout);
        assert!(w.ready_near(home) && w.ready_near(there));
        w.keep_round(None);
        w.pump(home, &mut layout);
        assert!(!w.terrain.has(tiles[1]), "let go of with the place");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Ground that could not be read, was due again and queued, and was then left, is asked
    /// for anew when it is wanted again.
    #[test]
    fn ground_that_failed_and_was_left_is_asked_for_again() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let dir = std::env::temp_dir().join(format!("m7-world-left-{}", std::process::id()));
        let (tiles, there) = far_world(&dir, None, false);
        // (what a read does: 0 reads, 1 fails, 2 waits at the gate first)
        let (does, at_gate, gate) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(())));
        let (d, a, g) = (does.clone(), at_gate.clone(), gate.clone());
        let reader: Reader = Arc::new(move |root: &Path, rel: &str| match d.load(SeqCst) {
            1 => Err("away".into()),
            2 => {
                a.fetch_add(1, SeqCst);
                drop(g.lock().unwrap());
                read_object(root, rel)
            }
            _ => read_object(root, rel),
        });
        let w = World::open_with(&dir, None, reader, |_| 0.05).unwrap();
        let (home, mut layout) = ([0.0, 0.0], w.layout());
        let mid = tiles[1].parent(crate::world_bake::MID_LEVEL);
        let key = (mid.level, mid.i, mid.j);
        let until = |at: [f64; 2], layout: &mut Layout, done: &dyn Fn(&Index) -> bool| {
            let t0 = std::time::Instant::now();
            while !done(&w.index.lock().unwrap()) {
                assert!(t0.elapsed().as_secs() < 5, "never so");
                w.pump(at, layout);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        does.store(1, SeqCst);
        until(there, &mut layout, &|idx| idx.failed.get(&key).is_some_and(|f| f.next.is_finite()));
        // Every loader held up by something else: what is due again stays in the queue.
        let held = gate.lock().unwrap();
        does.store(2, SeqCst);
        for i in 0..WORKERS as u32 {
            w.jobs.lock().unwrap().send(Job::Mid(Cell { i, j: 0, ..mid }, 0)).unwrap();
        }
        while at_gate.load(SeqCst) < WORKERS {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        until(there, &mut layout, &|idx| idx.mid_pending.contains(&(mid.i, mid.j)));
        w.pump(home, &mut layout);
        assert!(!w.index.lock().unwrap().mid_pending.contains(&(mid.i, mid.j)), "left, and still asked for");
        does.store(0, SeqCst);
        drop(held);
        until(there, &mut layout, &|_| w.terrain.has(tiles[1]));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The pauses before an object is asked for again grow, then stay at `RETRY_EVERY`.
    #[test]
    fn retries_wait_longer_then_every_thirty_seconds() {
        assert_eq!((1..=7).map(retry_wait).collect::<Vec<_>>(), [2.0, 5.0, 10.0, 30.0, 30.0, 30.0, 30.0]);
    }

    /// A download that fails (the network down) holds the car while the ground is
    /// missing, says so for the screen, and is asked for again: after the reader has
    /// failed the far end's mid and tile three times each, the ground there is read and
    /// the hold ends, the car standing still all along (the pauses shortened here).
    #[test]
    fn a_failed_download_is_asked_for_again() {
        let dir = std::env::temp_dir().join(format!("m7-world-retry-{}", std::process::id()));
        let (tiles, there) = far_world(&dir, None, false);
        let fails: Arc<Mutex<HashMap<String, u32>>> = Arc::default();
        let f2 = fails.clone();
        let far_end = [format!("13/{}.", tiles[1].token()), format!("11/{}.", tiles[1].parent(crate::world_bake::MID_LEVEL).token())];
        let reader: Reader = Arc::new(move |root: &Path, rel: &str| {
            // (the far end's mid and tile fail three times each)
            let mut n = f2.lock().unwrap();
            let k = n.entry(rel.to_string()).or_insert(0);
            if far_end.iter().any(|f| rel.starts_with(f.as_str())) && *k < 3 {
                *k += 1;
                return Err(format!("{rel}: no answer (scripted)"));
            }
            read_object(root, rel)
        });
        let w = World::open_with(&dir, None, reader, |_| 0.02).unwrap();
        let mut layout = w.layout();
        let p = there;
        let (mut noted, t0) = (None, std::time::Instant::now());
        while !w.ready_near(p) && t0.elapsed().as_secs_f64() < 5.0 {
            w.pump(p, &mut layout);
            noted = noted.or(w.hold_note(p, HOLD_REACH));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let (ready, has) = (w.ready_near(p), w.terrain.has(tiles[1]));
        let tries: Vec<(String, u32)> = fails.lock().unwrap().iter().filter(|e| *e.1 > 0).map(|(k, v)| (k.clone(), *v)).collect();
        std::fs::remove_dir_all(&dir).ok();
        assert!(ready && has, "ground at the far end after the failures: ready {ready}, tile in memory {has}; failures {tries:?}");
        assert_eq!(tries.len(), 2, "the mid and the tile failed: {tries:?}");
        assert!(tries.iter().all(|t| t.1 == 3), "{tries:?}");
        let noted = noted.expect("a note for the screen while the ground was missing");
        assert!(noted.contains("could not all be read") && noted.contains("no answer (scripted)"), "{noted}");
        assert!(w.hold_note(p, HOLD_REACH).is_none(), "no note once read");
    }

    /// `--at X,Z` in the world scene, far from the start (beyond the ground read round it):
    /// the car is not put down on ground that is not there yet (it would fall, the ground
    /// coming in 10 km above it); the simulation holds, the ground there is read, and the
    /// car is put on it, then rests there.
    #[test]
    fn at_in_the_world_waits_for_the_ground_there() {
        let dir = std::env::temp_dir().join(format!("m7-world-at-{}", std::process::id()));
        let (tiles, there) = far_world(&dir, Some(37.0), false);
        let w = Arc::new(World::open(&dir, None).unwrap());
        let mut sim = world_sim(&w);
        let at = format!("{},{},90,free", there[0], there[1]);
        let what = sim.set_start(0, &at).unwrap();
        assert!(what.contains("once the ground"), "{what}");
        assert!(!w.terrain.has(tiles[1]));
        let raw = crate::controls::shaping::RawInput::default();
        let t0 = std::time::Instant::now();
        let mut held = 0;
        while (sim.world_place.is_some() || sim.world_hold) && t0.elapsed().as_secs_f64() < 5.0 {
            held += 1;
            let n = sim.advance(1.0 / 60.0, &raw);
            assert!(n == 0 || sim.world_place.is_none(), "{n} steps while the ground is missing");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::fs::remove_dir_all(&dir).ok();
        assert!(sim.world_place.is_none() && !sim.world_hold, "still waiting after 5 s");
        let cg = sim.cars[0].car.cg_position();
        assert!((cg.x - there[0]).hypot(cg.z - there[1]) < 1.0, "the car at ({:.1}, {:.1}), not at {there:?}", cg.x, cg.z);
        assert!(cg.y > 37.0 && cg.y < 39.0, "the car's centre of mass {:.2} m up, on ground at 37 m", cg.y);
        // (one second on: it rests on that ground)
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &raw);
        }
        let y = sim.cars[0].car.cg_position().y;
        assert!((y - cg.y).abs() < 0.2, "after a second {y:.2} m, from {:.2} m ({held} frames held)", cg.y);
        // The restart key: the same place (its ground now in memory), at once.
        sim.reset_to_start(0);
        assert!(sim.world_place.is_none());
        let q = sim.cars[0].car.cg_position();
        assert!((q.x - there[0]).hypot(q.z - there[1]) < 1.0);
    }

    /// A simulation in the world scene `w`, the car at its start.
    fn world_sim(w: &Arc<World>) -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        sim.layout = w.layout();
        sim.terrain = w.terrain.clone();
        sim.scene = crate::scene::SceneId::World;
        sim.world = Some(w.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.reset_to_start(0);
        sim
    }

    /// Frames as the game gives them while a place asked for waits for its ground (at
    /// most 5 s); returns the notes shown meanwhile.
    fn wait_for_place(sim: &mut crate::sim::Sim) -> Vec<String> {
        let raw = crate::controls::shaping::RawInput::default();
        let (mut notes, t0) = (Vec::new(), std::time::Instant::now());
        while (sim.world_place.is_some() || sim.world_hold) && t0.elapsed().as_secs_f64() < 5.0 {
            sim.advance(1.0 / 60.0, &raw);
            notes.extend(sim.world_note.clone());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        notes
    }

    /// A recording in the world scene with a far reset in it, replayed: the bricks round
    /// the car shown are read on either side, and round the live car again on resume.
    #[test]
    fn a_replay_across_a_far_reset_reads_its_bricks() {
        use crate::telemetry::{drive, Act, Rewind};
        let dir = std::env::temp_dir().join(format!("m7-world-replay-{}", std::process::id()));
        let (_, there) = far_world(&dir, Some(37.0), false);
        let w = Arc::new(World::open(&dir, None).unwrap());
        let mut sim = world_sim(&w);
        sim.set_start(0, &format!("{},{},90,free", there[0], there[1])).unwrap();
        wait_for_place(&mut sim);
        let mut g = drive::world(sim);
        let raw = crate::controls::shaping::RawInput::default();
        let was = drive::go(&mut g, &raw, 30);
        {
            let sim = &mut g.resource_mut::<crate::SimRes>().0;
            sim.cars[0].start_at = None;
            sim.reset_to_start(0);
            wait_for_place(sim);
        }
        let now = drive::go(&mut g, &raw, 30);
        g.resource_mut::<crate::UiFlags>().paused = true;
        drive::frame(&mut g, &raw);
        let mut failed = Vec::new();
        for (name, s) in [("before the reset", &was[5]), ("after it", &now[5]), ("before it again", &was[9])] {
            g.resource_mut::<Rewind>().apply(Act::Seek(s.t));
            let p = [s.world[0], s.world[2]];
            let t0 = std::time::Instant::now();
            loop {
                drive::frame(&mut g, &raw);
                if w.ready_near(p) || t0.elapsed().as_secs_f64() > 3.0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if !w.ready_near(p) {
                failed.push(name);
            }
        }
        // The live car's own stay read all the while: another car takes its place now.
        let live = [now.last().unwrap().world[0], now.last().unwrap().world[2]];
        assert!(w.ready_near(live), "the live car's ground was let go of");
        g.resource_mut::<crate::SimRes>().0.change_car_in_place(0, crate::cars::CarKind::Piera);
        drive::frame(&mut g, &raw);
        let (p, _) = g.resource::<Rewind>().place(&g.resource::<crate::SimRes>().0);
        assert!((p[0] - live[0]).hypot(p[2] - live[1]) < 3.0, "the new car at {p:?}, not {live:?}");
        // (from the far side)
        g.resource_mut::<crate::UiFlags>().paused = false;
        let t0 = std::time::Instant::now();
        while g.resource::<Rewind>().active && t0.elapsed().as_secs_f64() < 5.0 {
            drive::frame(&mut g, &raw);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let on = drive::go(&mut g, &raw, 10);
        std::fs::remove_dir_all(&dir).ok();
        assert!(was.len() > 20 && now.len() > 20, "{} and {} frames", was.len(), now.len());
        assert!(failed.is_empty(), "no ground {failed:?}");
        let (a, b) = (now.last().unwrap().world, on.last().expect("driving again").world);
        assert!((a[0] - b[0]).hypot(a[2] - b[2]) < 1.0, "resumed at {b:?}, stopped at {a:?}");
    }

    /// `--at` a place with no bricks round it (beyond the area), or on the seabed under the
    /// area's sea: refused, the car left where it was, not put on no ground (10 km down)
    /// or under water, on the spot or on a road.
    #[test]
    fn at_in_the_world_where_there_is_no_ground_is_refused() {
        let dir = std::env::temp_dir().join(format!("m7-world-nowhere-{}", std::process::id()));
        far_world(&dir, Some(37.0), false);
        let w = Arc::new(World::open(&dir, None).unwrap());
        let mut sim = world_sim(&w);
        let before = sim.cars[0].car.cg_position();
        let mut said = Vec::new();
        for at in ["-9000,-1000,0,free", "-9000,-1000"] {
            let e = match sim.place(0, at) {
                // (refused at once, or once what is round it is known)
                Err(e) => e,
                Ok(what) => {
                    assert!(what.contains("once the ground"), "{at}: {what}");
                    wait_for_place(&mut sim);
                    sim.world_said.take().map(|s| s.0).unwrap_or_else(|| panic!("{at}: put down, nothing said"))
                }
            };
            said.push(e);
        }
        let q = sim.cars[0].car.cg_position();
        // The seabed: a brick, under the area's sea (its ground at 37 m, the sea put at 40).
        let mut wet = World::open(&dir, None).unwrap();
        wet.directory.sea_level = 40.0;
        let mut wet_sim = world_sim(&Arc::new(wet));
        let e = match wet_sim.place(0, "0,0,0,free") {
            Err(e) => e,
            Ok(what) => {
                wait_for_place(&mut wet_sim);
                wet_sim.world_said.take().map(|s| s.0).unwrap_or_else(|| panic!("put on the seabed: {what}"))
            }
        };
        std::fs::remove_dir_all(&dir).ok();
        assert!(e.contains("out at sea, 3 m down"), "{e}");
        assert!(said.iter().all(|e| e.contains("no ground")), "{said:?}");
        assert!(said[1].contains("no road"), "{said:?}");
        assert!((q.x - before.x).hypot(q.z - before.z) < 1.0 && (q.y - before.y).abs() < 1.0, "the car moved from {before:?} to {q:?}");
    }

    /// `--at` a road's way from a place: the bricks within the road's reach are waited
    /// for, saying why when one could not be read (there, not only under the car); one
    /// that never comes is given up on after a while, and the car is put down on what
    /// round the place itself was read.
    #[test]
    fn at_in_the_world_gives_up_on_a_brick_that_never_comes() {
        let dir = std::env::temp_dir().join(format!("m7-world-giveup-{}", std::process::id()));
        let (tiles, _) = far_world(&dir, Some(37.0), true);
        let broken = format!("13/{}.", tiles[2].token());
        let reader: Reader = Arc::new(move |root: &Path, rel: &str| match rel.starts_with(broken.as_str()) {
            true => Err(format!("{rel}: no answer (scripted)")),
            false => read_object(root, rel),
        });
        let w = Arc::new(World::open_with(&dir, None, reader, |_| 0.02).unwrap());
        // (the middle of the far end's tile: its neighbour, the broken one, is beyond the
        // car's own reach and within the road's)
        let b = w.frame.bbox(tiles[1]);
        let p = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let gap = dist_to(&w.frame, tiles[2], p);
        assert!(gap > HOLD_REACH && gap < crate::globe_jump::ROAD_REACH, "{gap}");
        let mut sim = world_sim(&w);
        sim.world_give_up = 0.5;
        let what = sim.set_start(0, &format!("{},{}", p[0], p[1])).unwrap();
        assert!(what.contains("once the ground"), "{what}");
        let notes = wait_for_place(&mut sim);
        let q = sim.cars[0].car.cg_position();
        std::fs::remove_dir_all(&dir).ok();
        assert!(sim.world_place.is_none() && !sim.world_hold, "still waiting after 5 s");
        assert!(notes.iter().any(|n| n.contains("no answer (scripted)")), "no note of the broken brick: {notes:?}");
        assert!((q.x - p[0]).hypot(q.z - p[1]) < 1.0 && q.y > 37.0 && q.y < 39.0, "the car at {q:?}, not at {p:?} on 37 m ground");
    }

    /// A place still waiting for its ground is dropped when the car is put elsewhere (a
    /// named start, the restart key, a jump): it does not take the car away later. (The
    /// start's ground was let go of while the far end's was asked for: the car waits for
    /// it there, not under it.)
    #[test]
    fn a_waiting_place_is_dropped_by_another_move() {
        let dir = std::env::temp_dir().join(format!("m7-world-drop-{}", std::process::id()));
        let (_, there) = far_world(&dir, Some(37.0), false);
        let w = Arc::new(World::open(&dir, None).unwrap());
        let mut sim = world_sim(&w);
        sim.layout.starts.push(("home".into(), [0.0, 0.0], 0.0));
        let what = sim
            .place(0, &format!("{},{},0,free", there[0], there[1]))
            .unwrap();
        assert!(what.contains("once the ground"), "{what}");
        assert_eq!(sim.place(0, "home").unwrap(), "home");
        assert!(sim.world_place.as_ref().is_none_or(|w| w.0.starts_with("0.000,0.000,")), "{:?}", sim.world_place);
        let raw = crate::controls::shaping::RawInput::default();
        // (long enough for the far end's ground to be read, were it still asked for)
        for _ in 0..120 {
            sim.advance(1.0 / 60.0, &raw);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let q = sim.cars[0].car.cg_position();
        std::fs::remove_dir_all(&dir).ok();
        assert!(q.x.hypot(q.z) < 2.0 && q.y > 37.0 && q.y < 39.0, "the car at ({:.0}, {:.1}, {:.0}), not at the named start on 37 m ground", q.x, q.y, q.z);
    }

    /// Two areas in one folder, sharing a directory's cell (published one after the other,
    /// the directory merged), each with its own frame 28 km apart and a tile at its start.
    /// Each opens on its own frame, with its own far objects and the ground round its own
    /// start; the default is the first of the game's list of areas; both frames are known
    /// to each (a jump between them opens the other: `globe_jump::area_for`).
    #[test]
    fn each_area_of_a_folder_opens_on_its_own_frame() {
        use crate::globe_world::tests::{directory_scene, kids, picture};
        use crate::world_bake::{DIR_LEVEL, FAR_LEVEL, MID_LEVEL};
        use m7_scene::format::{FrameRec, TileRec};
        let dir = std::env::temp_dir().join(format!("m7-world-areas-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let put = |rel: &str, bytes: &[u8]| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
        };
        let mut parts = m7_scene::world::AreaParts::default();
        let mut cells = Vec::new();
        for (area, lat, lon) in [("tusa-cefalu", 38.02, 14.137), ("etna", 37.95, 14.45)] {
            let t = m7_scene::geo::Tangent::new(lat, lon);
            let f = S2Frame::of(&t);
            let frame = FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez };
            let c = f.cell(0.0, 0.0, TILE_LEVEL);
            let mut s = directory_scene(c, Vec::new(), Vec::new());
            s.world.frame = Some(frame);
            s.world.tile = Some(TileRec { face: c.face, level: c.level, i: c.i, j: c.j, area: area.into(), margin: 0.0, bake: 1 });
            let file = s.to_bytes();
            let sum = m7_scene::world::file_checksum(&file);
            put(&format!("{}/{}.{sum:016x}.m7t", c.level, c.token()), &m7_scene::world::object_bytes(&file));
            let mid = c.parent(MID_LEVEL);
            let b = picture(mid, Kind::Mid, kids(mid, TILE_LEVEL - MID_LEVEL, &[(c, sum)]));
            let mid_sum = MeshObject::checksum(&b);
            put(&format!("{}/{}.{mid_sum:016x}.mid.m7m", mid.level, mid.token()), &b);
            let far = c.parent(FAR_LEVEL);
            let b = picture(far, Kind::Far, kids(far, MID_LEVEL - FAR_LEVEL, &[(mid, mid_sum)]));
            let far_sum = MeshObject::checksum(&b);
            put(&format!("{}/{}.{far_sum:016x}.far.m7m", far.level, far.token()), &b);
            let d = c.parent(DIR_LEVEL);
            let mut s = directory_scene(d, kids(d, FAR_LEVEL - DIR_LEVEL, &[(far, far_sum)]), Vec::new());
            s.world.frame = Some(frame);
            s.world.tile.as_mut().unwrap().area = area.into();
            s.origin_latlon = [lat, lon];
            s.start = [0.0, 0.0, 0.5];
            parts = parts.merged(&m7_scene::world::AreaParts::one(area, m7_scene::world::object_bytes(&s.to_bytes())));
            cells.push((area, d, c, f));
        }
        assert_eq!(cells[0].1, cells[1].1, "the two areas share a directory's cell");
        assert_ne!(cells[0].2.parent(FAR_LEVEL), cells[1].2.parent(FAR_LEVEL));
        put(&crate::world_fetch::directory_name(cells[0].1), &parts.to_bytes());
        let default = World::open(&dir, None).unwrap();
        assert_eq!(default.area, "tusa-cefalu");
        for &(area, _, tile, f) in &cells {
            let w = World::open(&dir, Some(area)).unwrap();
            assert_eq!(w.area, area);
            // Its own frame: its start (its frame's point) is in its own tile.
            assert_eq!((w.frame.p0, w.frame.ex, w.frame.ez), (f.p0, f.ex, f.ez));
            assert_eq!(w.frame.cell(0.0, 0.0, TILE_LEVEL), tile);
            assert_eq!(w.fars.len(), 1);
            assert_eq!(w.fars[0].cell, tile.parent(FAR_LEVEL));
            assert_eq!(w.terrain.loaded(), vec![tile]);
            let t = w.tile(tile).expect("the tile at its start, in memory");
            assert_eq!(t.cell, tile);
            assert_eq!(w.areas.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["etna", "tusa-cefalu"]);
        }
        assert!(World::open(&dir, Some("nowhere")).err().is_some_and(|e| e.contains("no area nowhere")));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The world in `$M7_WORLD` and the area it was baked from (`$M7_SCENES/world-busa.m7scene`),
    /// if both are at hand.
    fn world_and_area() -> Option<(World, m7_scene::SceneTerrain)> {
        let dir = std::env::var_os("M7_WORLD")?;
        let w = World::open(&crate::world_bake::v10_root(Path::new(&dir)), Some("busa")).ok()?;
        let area = m7_scene::Scene::load(&Path::new(&std::env::var_os("M7_SCENES")?).join("world-busa.m7scene")).ok()?;
        Some((w, m7_scene::SceneTerrain::new(&area)))
    }

    /// Driven through by the store as the game does (`pump` every 20 m, the tiles read on
    /// its threads), the world's ground is the area's: at every point along a 6 km line
    /// across the Busa where the store says the ground is there, the height and the ground
    /// felt equal the whole area's, to the bit. Before the ground is there, it says so.
    #[test]
    fn the_store_gives_the_area_s_ground() {
        use m7_physics::Terrain;
        let Some((w, area)) = world_and_area() else {
            eprintln!("M7_WORLD or world-busa.m7scene not at hand: skipped");
            return;
        };
        let mut layout = w.layout();
        let start = w.directory.start;
        let (mut checked, mut waited) = (0, 0);
        let mut obstacles = layout.obstacles.len();
        let mut worst: f64 = 0.0;
        for k in 0..300 {
            let p = [start[0] + 20.0 * k as f64, start[1] - 12.0 * k as f64];
            let t = std::time::Instant::now();
            w.pump(p, &mut layout);
            worst = worst.max(t.elapsed().as_secs_f64());
            // (time for the threads, as frames give it; at most 2 s a step)
            let t0 = std::time::Instant::now();
            while !w.ready_near(p) && t0.elapsed().as_secs_f64() < 2.0 {
                waited += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
                let t = std::time::Instant::now();
                w.pump(p, &mut layout);
                worst = worst.max(t.elapsed().as_secs_f64());
            }
            assert!(w.ready_near(p), "the ground at {p:?} not read in 2 s");
            for (dx, dz) in [(0.0, 0.0), (7.3, -3.1), (-11.0, 5.5), (25.0, 25.0)] {
                let (x, z) = (p[0] + dx, p[1] + dz);
                if w.terrain.tile_at(x, z).is_none() {
                    continue;
                }
                for y in [1.0e4, area.height(x, z) - 2.0] {
                    assert_eq!(w.terrain.height_near(x, z, y).to_bits(), area.height_near(x, z, y).to_bits(), "at ({x}, {z}), y {y}");
                    assert_eq!(format!("{:?}", w.terrain.ground_near(x, z, y)), format!("{:?}", area.ground_near(x, z, y)));
                }
                checked += 1;
            }
            // (the obstacles only grow)
            assert!(layout.obstacles.len() >= obstacles);
            obstacles = layout.obstacles.len();
        }
        eprintln!("{checked} points the same; {waited} waits of 5 ms; {} tiles in memory at the end, {obstacles} obstacles; slowest pump {:.1} ms", w.terrain.loaded().len(), worst * 1e3);
        assert!(checked > 600, "{checked}");
        // Far from where it was, the first tiles are let go.
        assert!(!w.terrain.has(w.frame.cell(start[0], start[1], TILE_LEVEL)));
    }
}
