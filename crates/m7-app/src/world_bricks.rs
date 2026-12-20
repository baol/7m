//! The world scene's bricks, format v11 (docs/superpowers/specs/2026-12-20-scene-bricks-v11.md):
//! written from a baked world area (`7m --bake-world FILE --world-format v11`), read by the
//! game, which builds the pictures from them with the chunk builder the real-road scenes use.
//!
//! - **Bricks (level 11, `BRICK_LEVEL`)**: per cell, in the map's set (`osm/11`, kind
//!   `brick`) the cell's cut of the scene (`world::cut_in`, `BRICK_MARGIN` beyond it)
//!   without its ground's heights and without the area's coarse grids, with the carving of
//!   its 2 m ground (zero runs, `bricks::carve_runs`), its parked vehicles and the look of its
//!   pictures (`scenery_view::Look`); in the heights' set (`open/11`, kind `heights`) its 2 m
//!   ground as measured. The cut's frame is the bake's: the level-5 cell's, its origin
//!   shifted to the area in whole kilometres (`geo::Tangent::world`).
//! - **Coarse cells (level 11)**: the 16 m far field's carving, its land cover and the
//!   water cells (`osm/11`, kind `coarse`), the far field as measured (`open/11`, kind
//!   `coarseheights`), each round its cell by `COARSE_MARGIN`: apart from the bricks, so
//!   the middle view, which reaches 6 km, never reads the 2 m ground.
//! - **Coarse cells (level 9)**: the panorama's carving and the scene's header (frame,
//!   credits, start, sea level, waters, the places in the cell, the 2 m and 4 m lattices'
//!   geometry) (`osm/9`), the panorama as measured (`open/9`), round the cell by
//!   `PANO_MARGIN`.
//! - **Lists and index** (`m7_scene::bricks::List`): written after the objects, the index
//!   last.
//!
//! The game cuts its level-13 felt tiles out of a brick read whole (`Bricks::full`,
//! `Bricks::tile_scene`: inside the brick the cut the `v10` felt tile holds), builds their
//! level-15 pictures from them with the split chunk builder (`Bricks::chunks`), and
//! its middle and far views from the coarse cells (`Bricks::distant`). `World` (in
//! `world_store`) and `world_view` ask through `is_bricks` / `open`.

use crate::meshes::MeshBuilder;
use crate::road_view::{self, CHUNK};
use crate::scene::RoadScene;
use crate::world_bake::{self, CHUNK_LEVEL, FAR_CELL, FAR_LEVEL, MID_CELL, MID_LEVEL, MID_REACH};
use m7_scene::bricks::{self, Crop, IntLattice, Kind as BKind, List, Object, Row};
use m7_scene::lattice::{Dense, Lattice};
use m7_scene::meshfile::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::world::{self, TILE_LEVEL};
use m7_scene::{Scene, SceneTerrain};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// How far beyond its cell a level-11 coarse object holds the far field, its cover and the
/// water [m]: at least the water's margin round a brick (`world::WATER_MARGIN`, 480 m) is
/// covered by the coarse cells meeting it; 256 m more than the mid view's slope reach
/// (estimate, starting figure: design note "Expected sizes").
pub const COARSE_MARGIN: f64 = 256.0;
/// How far beyond its cell a level-9 object holds the panorama [m] (four panorama cells and
/// more: the far view samples it a node beyond its cell; starting figure).
pub const PANO_MARGIN: f64 = 1024.0;

/// The bricks' S2 level (about 4.5 km): 16 of the game's felt tiles (`world::TILE_LEVEL`)
/// each.
pub const BRICK_LEVEL: u8 = 11;
/// How far beyond its cell a brick's content reaches [m]; whatever meets that band is kept
/// whole (`world::cut_in`). The felt tiles the game cuts from a brick reach
/// `world::MARGIN` beyond their cell inside the brick, this much beyond the brick's edge.
pub const BRICK_MARGIN: f64 = 32.0;
/// How far beyond its cell a brick holds its 2 m ground and 4 m cover [m]: the chunk
/// builder draws a 250 m square's ground whole and gives each cell its part, so a cell on the
/// brick's edge is drawn as in the area only where the square's ground beyond the edge is
/// there. Measured on the coast road (design note): the pictures on the bricks' edges equal
/// `v10`'s in 287 of 472 at 8 m, 381 at 32 m, 438 at 128 m, for 1.7 MB more heights.
pub const BRICK_GROUND_MARGIN: f64 = 128.0;

/// The name `World` knows a folder of bricks by (the files know no areas).
pub const AREA: &str = "world";

/// The sections of the objects.
const SCEN: &[u8; 4] = b"SCEN";
const CARV: &[u8; 4] = b"CARV";
const COVR: &[u8; 4] = b"COVR";
const HGTS: &[u8; 4] = b"HGTS";
const FCRV: &[u8; 4] = b"FCRV";
const FHGT: &[u8; 4] = b"FHGT";
const CFAR: &[u8; 4] = b"CFAR";
const WATR: &[u8; 4] = b"WATR";
const PCRV: &[u8; 4] = b"PCRV";
const PHGT: &[u8; 4] = b"PHGT";
const HEAD: &[u8; 4] = b"HEAD";
const PARK: &[u8; 4] = b"PARK";
const LOOK: &[u8; 4] = b"LOOK";

fn empty_lattice() -> Lattice {
    Lattice::new(0.0, 0.0, 1.0, 2, 2, 2)
}

/// A lattice of `l`'s geometry with no tiles.
fn geometry_of(l: &Lattice) -> Lattice {
    Lattice::new(l.x0, l.z0, l.cell, l.nx, l.nz, l.tile)
}

/// A brick's identity for the game's lists of children (its two objects' checksums; never
/// 0, which means none).
fn identity(a: u64, b: u64) -> u64 {
    (a ^ b.rotate_left(17)).max(1)
}

fn write(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let path = root.join(rel);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    // (an object of the same name holds the same bytes: written once)
    if rel.ends_with(".m7z") && path.is_file() {
        return Ok(());
    }
    let part = path.with_extension("part");
    std::fs::write(&part, bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The bricks of a world area: the level-11 cells holding its tiles and every level-13
/// cell its square chunks reach.
pub fn brick_cells(road: &RoadScene, f: &S2Frame) -> Vec<Cell> {
    let mut v = world::tile_cells(&road.scene);
    v.extend(f.cells_in(crate::stream::grid_box(road), TILE_LEVEL, 200.0));
    let mut v: Vec<Cell> = v.into_iter().map(|c| c.parent(BRICK_LEVEL)).collect();
    v.sort();
    v.dedup();
    v
}

/// Sizes of what a bake wrote, by kind and set.
#[derive(Default)]
struct Sizes {
    count: BTreeMap<(String, u8), (usize, usize)>,
}

impl Sizes {
    fn add(&mut self, o: &Object, bytes: usize) {
        let e = self.count.entry((format!("{}/{}", o.kind.set(), o.kind.name()), o.cell.level)).or_default();
        e.0 += 1;
        e.1 += bytes;
    }
    fn lines(&self) -> String {
        let mut s = String::new();
        let mut total = 0;
        for ((k, l), (n, b)) in &self.count {
            s += &format!("  level {l:2} {k:14} {n:5} objects {:8.2} MB\n", *b as f64 / 1e6);
            total += b;
        }
        s + &format!("  in all {:.2} MB", total as f64 / 1e6)
    }
}

/// `--bake-world FILE --world-format v11`: the area baked in `file` (with its ground as
/// measured beside it, `FILE.heights`, written by `m7-bake --world`) as bricks into
/// `out/v11/`. A folder that holds bricks already takes these beside them: every seam with
/// a brick there that this bake does not make is checked first (`seams`), and the bake
/// stops, naming the neighbours to rebake, if they differ; then the objects, the lists
/// (this bake's rows win) and the index.
pub fn bake(file: &str, out: &str) -> Result<String, String> {
    let (road, f, _) = world_bake::load_area(Path::new(file))?;
    let hfile = Path::new(file).with_extension("heights");
    let heights = Scene::load(&hfile).map_err(|e| format!("{}: {e} (bake the area again with m7-bake --world: it writes the ground as measured beside it)", hfile.display()))?;
    if heights.world.frame != road.scene.world.frame {
        return Err(format!("{}: not of {file}'s frame", hfile.display()));
    }
    bake_road(&road, &heights, &f, &Path::new(out).join(bricks::FOLDER), None)
}

/// `bake` of an area read, its ground as measured `heights`, into version folder `root`:
/// every brick of the area, or with `section` only those bricks (and the coarse cells round
/// them).
pub fn bake_road(road: &RoadScene, heights: &Scene, f: &S2Frame, root: &Path, section: Option<&[Cell]>) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let (road, f, root) = (road, *f, root.to_path_buf());
    let whole = &road.scene;
    let mut cells = brick_cells(road, &f);
    if let Some(only) = section {
        cells.retain(|c| only.contains(c));
    }
    // The whole area's parking pass (the positions of the single-file scene) and the bricks
    // published already in the folder, whose parked vehicles stay where nothing changed.
    let pass = crate::parking::for_road(road);
    // (the whole scene's junction patches: where the one-way streets' arrows may stand)
    let rects = crate::junction_view::patch_rects(&road.terrain);
    let published = if is_bricks(&root) { Some(Bricks::open_uncached(&root)?) } else { None };
    // Bricks, side by side: the cut, the ground, the look and the brick's own parked
    // vehicles first; the vehicles round each brick, its neighbours' too, go into its cut
    // after.
    struct Made {
        cut: Scene,
        carve: IntLattice,
        over: bricks::Overrides,
        hg: IntLattice,
        look: crate::scenery_view::Look,
        own: Vec<crate::parking::Parked>,
    }
    let next = AtomicUsize::new(0);
    let made: Mutex<Vec<Result<(Cell, Made), String>>> = Mutex::new(Vec::new());
    let repeat: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(&c) = cells.get(n) else { break };
                let r = (|| {
                    let cut = world::cut_in(whole, c, "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN);
                    let mes = world::cut_ground_in(&heights.grid.fine, &f, c, BRICK_GROUND_MARGIN);
                    let (hg, carve, over) = bricks::split_ground(&cut.grid.fine, &mes)?;
                    let (bn, tn) = world::cut_numbers(whole, c, BRICK_MARGIN);
                    let mut look = crate::scenery_view::Look::of(whole, &cut, bn, tn);
                    look.low_skip = low_skip(road, &cut);
                    look.arrows = arrows(road, &rects, &cut);
                    let own = own_parked(published.as_ref(), &f, c, &cut, &pass)?;
                    // (what the margin costs: the map's cut of the cell alone, deflated, against
                    // the brick's)
                    let bare = |m: f64| {
                        let mut t = world::cut_in(whole, c, "", 0, m, BRICK_GROUND_MARGIN);
                        t.grid.fine = empty_lattice();
                        t.grid.far = Dense::default();
                        t.cover.far = Dense::default();
                        t.water = Dense::default();
                        bricks::deflated_len(&t.to_bytes())
                    };
                    repeat.lock().unwrap().push((bare(0.0), bare(BRICK_MARGIN)));
                    Ok((c, Made { cut, carve, over, hg, look, own }))
                })();
                made.lock().unwrap().push(r);
            });
        }
    });
    let mut made = made.into_inner().unwrap().into_iter().collect::<Result<Vec<_>, String>>()?;
    made.sort_by_key(|m| m.0);
    // Every parked vehicle round the bricks made: theirs, and the published neighbours'.
    let mut round: Vec<crate::parking::Parked> = made.iter().flat_map(|(_, m)| m.own.iter().cloned()).collect();
    if let Some(p) = &published {
        let ours: BTreeSet<Cell> = made.iter().map(|(c, _)| *c).collect();
        let near: BTreeSet<Cell> = ours.iter().flat_map(|c| c.neighbours().into_iter().flatten()).filter(|n| !ours.contains(n)).collect();
        for n in near {
            if let Some(o) = p.object(BKind::Brick, n)? {
                round.extend(park_of(o.get(PARK).unwrap_or_default())?);
            }
        }
    }
    let mut objects: Vec<Object> = Vec::new();
    for (c, m) in made {
        let Made { mut cut, carve, over, hg, look, own } = m;
        let bb = f.bbox(c);
        let mg = BRICK_MARGIN;
        cut.world.parked = round
            .iter()
            .filter(|p| p.c[0] >= bb[0] - mg && p.c[0] <= bb[1] + mg && p.c[1] >= bb[2] - mg && p.c[1] <= bb[3] + mg)
            .map(|p| m7_scene::format::ParkedRec { kind: crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8, c: p.c, yaw: p.yaw })
            .collect();
        let mut osm = brick_of(c, cut, &carve, &over);
        osm.put(LOOK, look.to_bytes());
        osm.put(PARK, park_bytes(own.iter()));
        let mut open = Object::new(BKind::Heights, c);
        open.put(HGTS, hg.to_bytes(true));
        objects.push(osm);
        objects.push(open);
    }
    let t_bricks = t0.elapsed().as_secs_f64();
    // Coarse cells, level 11: round the bricks (the water's margin) and the mid view's
    // reach round the area's fine ground.
    let g = road.terrain.grid();
    let gb = [g.x0 - MID_REACH, g.x_max() + MID_REACH, g.z0 - MID_REACH, g.z_max() + MID_REACH];
    let mut mids: Vec<Cell> = if section.is_some() { Vec::new() } else { f.cells_in(gb, MID_LEVEL, 1000.0) };
    for &c in &cells {
        mids.extend(f.cells_in(world::grow(f.bbox(c), world::WATER_MARGIN), MID_LEVEL, 1000.0));
    }
    mids.sort();
    mids.dedup();
    for &c in &mids {
        let b = world::grow(f.bbox(c), COARSE_MARGIN);
        let (fc, fm) = bricks::split_dense(&whole.grid.far, &heights.grid.far, b, bricks::cm)?;
        let mut osm = Object::new(BKind::Coarse, c);
        osm.put(FCRV, fc.to_bytes(false));
        osm.put(CFAR, Crop::of(&whole.cover.far, b, bricks::whole).to_bytes(false));
        osm.put(WATR, Crop::of(&whole.water, b, bricks::whole).to_bytes(false));
        let mut open = Object::new(BKind::CoarseHeights, c);
        open.put(FHGT, fm.to_bytes(true));
        objects.push(osm);
        objects.push(open);
    }
    // Level 9: wherever the panorama reaches, and above every level-11 cell.
    let pano = &whole.panorama;
    let pb = if pano.is_empty() { world::grow(gb, 26_000.0) } else { [pano.x0, pano.x0 + pano.cell * (pano.nx - 1) as f64, pano.z0, pano.z0 + pano.cell * (pano.nz - 1) as f64] };
    let mut fars = if section.is_some() { Vec::new() } else { f.cells_in(pb, FAR_LEVEL, 4000.0) };
    fars.extend(world_bake::parents(mids.iter().copied(), FAR_LEVEL));
    fars.sort();
    fars.dedup();
    for &c in &fars {
        let b = world::grow(f.bbox(c), PANO_MARGIN);
        let (pc, pm) = bricks::split_dense(&whole.panorama, &heights.panorama, b, bricks::dm)?;
        let mut osm = Object::new(BKind::Coarse, c);
        osm.put(PCRV, pc.to_bytes(false));
        osm.put(HEAD, head_of(whole, &f, c).to_bytes());
        let mut open = Object::new(BKind::CoarseHeights, c);
        open.put(PHGT, pm.to_bytes(true));
        objects.push(osm);
        objects.push(open);
    }
    // The rows, by level-5 cell.
    let mut sizes = Sizes::default();
    let mut payload: Vec<(String, Vec<u8>)> = Vec::new();
    let mut lists: BTreeMap<Cell, Vec<Row>> = BTreeMap::new();
    for o in &objects {
        let b = o.to_bytes();
        sizes.add(o, b.len());
        let sum = Object::checksum(&b);
        lists.entry(o.cell.parent(bricks::LIST_LEVEL)).or_default().push(Row { id: o.cell.id(), kind: o.kind, sum });
        payload.push((o.path(&b), b));
    }
    let lists: BTreeMap<Cell, List> = lists.into_iter().map(|(c, r)| (c, List::of(r))).collect();
    // The seams with bricks already published that this bake does not make.
    let said = seams(&root, &f, &objects)?;
    // Objects with each set's licence, then the lists (merged with what is there), then
    // the index.
    for (rel, b) in &payload {
        write(&root, rel, b)?;
    }
    write(&root, &format!("{}/LICENCE.txt", bricks::OSM), include_bytes!("../../../packaging/world/v11/LICENCE-osm.txt"))?;
    write(&root, &format!("{}/LICENCE.txt", bricks::OPEN), include_bytes!("../../../packaging/world/v11/LICENCE-open.txt"))?;
    let mut held: Vec<Cell> = match std::fs::read(root.join(bricks::INDEX)) {
        Ok(b) => bricks::index_of(&b)?,
        Err(_) => Vec::new(),
    };
    for (c, l) in &lists {
        let rel = List::path(*c);
        let old = match std::fs::read(root.join(&rel)) {
            Ok(b) => List::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?,
            Err(_) => List::default(),
        };
        write(&root, &rel, &old.merge(l).to_bytes())?;
        held.push(*c);
    }
    write(&root, bricks::INDEX, &bricks::index_bytes(&held))?;
    Ok(format!(
        "{} bricks, {} coarse cells at level 11, {} at level 9 in {:.1} s (bricks {:.1} s)\n{}\n{}\n{said}",
        cells.len(),
        mids.len(),
        fars.len(),
        t0.elapsed().as_secs_f64(),
        t_bricks,
        sizes.lines(),
        {
            let r = repeat.into_inner().unwrap();
            let (a, b) = r.iter().fold((0, 0), |(a, b), &(x, y)| (a + x, b + y));
            format!("the map's cuts, deflated: {:.2} MB with the cells alone, {:.2} MB with the {BRICK_MARGIN} m margin ({:+.1} %)", a as f64 / 1e6, b as f64 / 1e6, 100.0 * (b as f64 / a.max(1) as f64 - 1.0))
        }
    ))
}

/// The whole scene's arrow stations on each one-way street of `cut`, near its part
/// (`scenery_view::Look::arrows`); `rects`, the whole scene's junction patches.
fn arrows(road: &RoadScene, rects: &[[f64; 4]], cut: &Scene) -> Vec<(u32, Vec<f64>)> {
    let t = road.terrain.as_ref();
    cut.world
        .roads
        .iter()
        .zip(&cut.roads)
        .filter(|(p, _)| road.scene.roads[p.id as usize].oneway && t.is_street(p.id as usize))
        .map(|(p, r)| {
            let (a, b) = (r.samples[0].s - 30.0, r.samples[r.samples.len() - 1].s + 30.0);
            (p.id, road_view::arrow_stations(t, p.id as usize, rects).into_iter().filter(|s| (a..=b).contains(s)).collect())
        })
        .collect()
}

/// The whole roads of `cut` whose sections at `low` pair its first sample with the one
/// before (`scenery_view::Look::low_skip`).
fn low_skip(road: &RoadScene, cut: &Scene) -> Vec<u32> {
    cut.world.roads.iter().filter(|p| p.first > 0 && road_view::low_walk_skips(&road.terrain, p.id as usize, p.first as usize)).map(|p| p.id).collect()
}

/// A brick's object in the map's set: the cut without its ground's heights and its coarse
/// grids, its origin left out (the frame says where it is), with the carving.
fn brick_of(c: Cell, mut cut: Scene, carve: &IntLattice, over: &bricks::Overrides) -> Object {
    cut.grid.fine = empty_lattice();
    cut.grid.far = Dense::default();
    cut.cover.far = Dense::default();
    cut.water = Dense::default();
    cut.origin_utm = [0.0, 0.0];
    cut.origin_latlon = [0.0, 0.0];
    let mut o = Object::new(BKind::Brick, c);
    o.put(SCEN, cut.to_bytes());
    o.put(CARV, bricks::carve_runs(carve));
    o.put(COVR, bricks::overrides_bytes(over));
    o
}

/// How far round what changed in a rebake a parked vehicle is placed again [m]: the kerb,
/// the verge, the trees, walls and props beside it and the ground under it decide where one
/// stands (estimate: a vehicle's length and the gaps kept round it, with room).
pub const PARK_REACH: f64 = 50.0;

/// The parked vehicles of brick `c`, those whose centre lies in its cell. Where no brick
/// of `c` was published, the whole area's parking pass (`pass`: the positions of the
/// single-file scene). Where one was, its own, except round what changed between its cut
/// and `cut` (within `PARK_REACH`), where the pass's vehicles stand instead (a vehicle
/// of the pass overlapping one kept is left out).
fn own_parked(published: Option<&Bricks>, f: &S2Frame, c: Cell, cut: &Scene, pass: &[crate::parking::Parked]) -> Result<Vec<crate::parking::Parked>, String> {
    let mine = |p: &crate::parking::Parked| f.cell(p.c[0], p.c[1], BRICK_LEVEL) == c;
    let old = match published {
        Some(b) if b.rows.contains_key(&(c.id(), BKind::Brick)) && b.rows.contains_key(&(c.id(), BKind::Heights)) => b,
        _ => return Ok(pass.iter().filter(|p| mine(p)).cloned().collect()),
    };
    let osm = old.object(BKind::Brick, c)?.ok_or(format!("no brick {}", c.token()))?;
    let Some(kept) = osm.get(PARK) else { return Ok(pass.iter().filter(|p| mine(p)).cloned().collect()) };
    let kept = park_of(kept)?;
    let was = old.brick(c)?;
    let moved = changed_points(&was.scene, &was.ground, cut);
    // (the points changed, bucketed by PARK_REACH)
    let key = |p: [f64; 2]| ((p[0] / PARK_REACH).floor() as i64, (p[1] / PARK_REACH).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
    for p in moved {
        grid.entry(key(p)).or_default().push(p);
    }
    let near = |q: [f64; 2]| {
        let (i, k) = key(q);
        (-1..=1).any(|di| (-1..=1).any(|dk| grid.get(&(i + di, k + dk)).is_some_and(|v| v.iter().any(|p| (p[0] - q[0]).hypot(p[1] - q[1]) <= PARK_REACH))))
    };
    let mut own: Vec<crate::parking::Parked> = kept.into_iter().filter(|p| !near(p.c)).collect();
    let stay: Vec<[[f64; 2]; 4]> = own.iter().map(|p| p.corners(0.0)).collect();
    own.extend(pass.iter().filter(|p| mine(p) && near(p.c) && !stay.iter().any(|r| crate::parking::rects_overlap(r, &p.corners(0.0)))).cloned());
    Ok(own)
}

/// The points where `cut` differs from a published brick's (`scene`, `ground`): every
/// road sample, tree, building, wall, prop, line, island, kerbed area, paved patch and
/// scenery piece in one and not the other, and the ground's nodes that differ.
fn changed_points(scene: &Scene, ground: &Lattice, cut: &Scene) -> Vec<[f64; 2]> {
    fn diff<T: std::fmt::Debug>(a: &[T], b: &[T], pts: impl Fn(&T) -> Vec<[f64; 2]>, out: &mut Vec<[f64; 2]>) {
        let mut count: HashMap<String, i64> = HashMap::new();
        for x in a {
            *count.entry(format!("{x:?}")).or_default() += 1;
        }
        for x in b {
            *count.entry(format!("{x:?}")).or_default() -= 1;
        }
        for x in a.iter().chain(b) {
            if count.get(&format!("{x:?}")).is_some_and(|&n| n != 0) {
                out.extend(pts(x));
            }
        }
    }
    let mut out = Vec::new();
    let samples = |s: &Scene| s.roads.iter().flat_map(|r| r.samples.iter().copied()).collect::<Vec<_>>();
    diff(&samples(scene), &samples(cut), |q| vec![q.p], &mut out);
    diff(&scene.trees, &cut.trees, |t| vec![[t.p[0] as f64, t.p[2] as f64]], &mut out);
    diff(&scene.buildings, &cut.buildings, |b| b.pts.clone(), &mut out);
    diff(&scene.walls, &cut.walls, |w| w.pts.clone(), &mut out);
    diff(&scene.props, &cut.props, |p| vec![[p.p[0], p.p[2]]], &mut out);
    let line = |l: &m7_scene::format::Line3| l.pts.iter().map(|p| [p[0], p[2]]).collect::<Vec<_>>();
    for (a, b) in [(&scene.rails, &cut.rails), (&scene.barriers, &cut.barriers), (&scene.railway, &cut.railway), (&scene.minor, &cut.minor)] {
        diff(a, b, line, &mut out);
    }
    diff(&scene.islands, &cut.islands, |i| i.pts.clone(), &mut out);
    diff(&scene.paint, &cut.paint, |p| p.pts.clone(), &mut out);
    diff(&scene.patches, &cut.patches, |p| vec![[p.x0, p.z0], [p.x0 + p.cell * (p.nx - 1) as f64, p.z0 + p.cell * (p.nz - 1) as f64]], &mut out);
    diff(&scene.scenery, &cut.scenery, |s| s.pts.iter().map(|p| [p[0], p[2]]).collect(), &mut out);
    let (a, b) = (ground, &cut.grid.fine);
    if [a.x0, a.z0, a.cell] != [b.x0, b.z0, b.cell] {
        out.extend([[a.x0, a.z0], [a.x_max(), a.z_max()]]);
    } else {
        for k in 0..a.nz.max(b.nz) {
            for i in 0..a.nx.max(b.nx) {
                let va = (i < a.nx && k < a.nz && a.present(i, k)).then(|| a.get(i, k));
                let vb = (i < b.nx && k < b.nz && b.present(i, k)).then(|| b.get(i, k));
                let differs = match (va, vb) {
                    (Some(x), Some(y)) => (x - y).abs() > 0.005,
                    (None, None) => false,
                    _ => true,
                };
                if differs {
                    out.push([a.x0 + i as f64 * a.cell, a.z0 + k as f64 * a.cell]);
                }
            }
        }
    }
    out
}

/// The parked vehicles round a brick as its pictures draw them (kind, colour, footprint
/// centre and heading, position and rotation as the area's bake placed them,
/// `parking::for_road`).
fn park_bytes<'a>(list: impl Iterator<Item = &'a crate::parking::Parked>) -> Vec<u8> {
    let mut b = Vec::new();
    for p in list {
        b.push(crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8);
        b.extend_from_slice(&(p.colour as u32).to_le_bytes());
        for v in [p.c[0], p.c[1], p.yaw, p.pos[0], p.pos[1], p.pos[2]] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in p.rot.to_array() {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    b
}

fn park_of(b: &[u8]) -> Result<Vec<crate::parking::Parked>, String> {
    const N: usize = 1 + 4 + 6 * 8 + 4 * 4;
    if b.len() % N != 0 {
        return Err("brick: parked vehicles cut short".into());
    }
    let f64_at = |r: &[u8], k: usize| f64::from_le_bytes(r[5 + 8 * k..13 + 8 * k].try_into().unwrap());
    b.chunks_exact(N)
        .map(|r| {
            let kind = *crate::vehicles::VehicleKind::ALL.get(r[0] as usize).ok_or("brick: a parked vehicle of unknown kind")?;
            let q: [f32; 4] = std::array::from_fn(|k| f32::from_le_bytes(r[53 + 4 * k..57 + 4 * k].try_into().unwrap()));
            Ok(crate::parking::Parked {
                kind,
                colour: u32::from_le_bytes(r[1..5].try_into().unwrap()) as usize,
                c: [f64_at(r, 0), f64_at(r, 1)],
                yaw: f64_at(r, 2),
                pos: [f64_at(r, 3), f64_at(r, 4), f64_at(r, 5)],
                rot: bevy::math::Quat::from_array(q),
                area: crate::parking::Area::Street,
                road: usize::MAX,
            })
        })
        .collect()
}

/// The header a level-9 cell carries: the scene's frame, credits, start, sea level and
/// waters, the places in the cell, and the 2 m ground's and 4 m cover's lattice geometry
/// (no tiles: the far and mid views tell the area's fine ground from beyond by it).
fn head_of(whole: &Scene, f: &S2Frame, c: Cell) -> Scene {
    let mut h = world::bare_scene(whole, "");
    h.origin_utm = [0.0, 0.0];
    h.origin_latlon = [0.0, 0.0];
    h.grid.fine = geometry_of(&whole.grid.fine);
    h.cover.cells = geometry_of(&whole.cover.cells);
    h.places = whole.places.iter().filter(|p| f.cell(p.p[0], p.p[1], FAR_LEVEL) == c).cloned().collect();
    h
}

/// Before a bake's objects go into a folder holding bricks: every brick of the folder
/// beside one of this bake's (its 8 neighbours) that this bake does not make must agree
/// with this bake's on the seam: the 2 m ground's nodes both hold, and the road samples
/// and trees both hold (within `BRICK_MARGIN` of both cells). Returns what was checked; an error
/// naming the neighbours to rebake when one differs.
fn seams(root: &Path, f: &S2Frame, objects: &[Object]) -> Result<String, String> {
    if !root.join(bricks::INDEX).is_file() {
        return Ok("seams: an empty folder, nothing to check".into());
    }
    let ours: HashMap<Cell, (&Object, &Object)> = {
        let mut by: HashMap<Cell, (Option<&Object>, Option<&Object>)> = HashMap::new();
        for o in objects.iter().filter(|o| matches!(o.kind, BKind::Brick | BKind::Heights)) {
            let e = by.entry(o.cell).or_default();
            if o.kind == BKind::Brick {
                e.0 = Some(o);
            } else {
                e.1 = Some(o);
            }
        }
        by.into_iter().filter_map(|(c, (a, b))| Some((c, (a?, b?)))).collect()
    };
    let published = Bricks::open_uncached(root)?;
    let mut checked = 0;
    let mut differ: BTreeSet<String> = BTreeSet::new();
    for (&c, &(osm, open)) in &ours {
        for n in c.neighbours().into_iter().flatten() {
            if ours.contains_key(&n) || !published.rows.contains_key(&(n.id(), BKind::Brick)) {
                continue;
            }
            checked += 1;
            let theirs = published.brick(n)?;
            let mine = brick_parts(osm, open)?;
            if let Some(why) = seam_differs(f, c, &mine, n, &theirs) {
                differ.insert(format!("{} ({why})", n.token()));
            }
        }
    }
    if differ.is_empty() {
        Ok(format!("seams: {checked} with published bricks checked, all agree"))
    } else {
        Err(format!("seams differ with the published bricks: rebake {} with this bake's data", differ.into_iter().collect::<Vec<_>>().join(", ")))
    }
}

/// How many bricks read whole a run keeps (the felt tiles round the car and the chunk
/// workers' come from two to four; estimate).
const FULL_HELD: usize = 6;

/// A brick read whole (`Bricks::full`).
pub struct Full {
    /// Its cut of the scene with its 2 m ground (no coarse grids).
    pub scene: Scene,
    pub look: crate::scenery_view::Look,
    pub parked: Vec<crate::parking::Parked>,
}

/// How many bricks made ready to draw a run keeps, by geometry (estimate: the brick under
/// the car and its neighbours as the car crosses a corner).
const DRAWN_HELD: usize = 4;

/// A brick made ready to draw (`Bricks::drawn`), with the 250 m squares of the chunk
/// builder built so far: each is built once, from the whole brick, and gives its pieces to
/// the felt tiles it meets as they are asked for.
pub struct Drawn {
    brick: Cell,
    road: RoadScene,
    sh: road_view::Shared,
    look: Arc<crate::scenery_view::Look>,
    /// Per square: the pieces of the brick's level-15 cells not yet taken, and the felt
    /// tiles that took theirs.
    squares: Mutex<HashMap<(i32, i32), Arc<Mutex<Option<(world_bake::Pieces, BTreeSet<Cell>)>>>>>,
}

impl Drawn {
    /// The level-15 pictures of felt tile `c` (in this brick): the pieces of its cells from
    /// every square meeting it, merged in the bake's order (row by row), skirts added.
    fn pictures(&self, f: &S2Frame, face: u8, c: Cell, low: bool) -> BTreeMap<(u32, u32), MeshObject> {
        let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
        road_view::with_low(low, || {
            let bb = f.bbox(c);
            let (i0, i1) = ((bb[0] / CHUNK).floor() as i32, (bb[1] / CHUNK).floor() as i32);
            let (k0, k1) = ((bb[2] / CHUNK).floor() as i32, (bb[3] / CHUNK).floor() as i32);
            let mine = |cell: &(u32, u32)| (Cell { face, level: CHUNK_LEVEL, i: cell.0, j: cell.1 }).parent(TILE_LEVEL) == c;
            let mut pending: world_bake::Pieces = BTreeMap::new();
            for k in k0..=k1 {
                for i in i0..=i1 {
                    let slot = self.squares.lock().unwrap().entry((i, k)).or_default().clone();
                    let mut sq = slot.lock().unwrap();
                    if sq.as_ref().is_none_or(|(_, took)| took.contains(&c)) {
                        // (built once: the brick's own cells only)
                        let all = world_bake::chunk_pieces(&self.road, &self.sh, (i, k), f, face);
                        let own = all.into_iter().filter(|(cell, _)| (Cell { face, level: CHUNK_LEVEL, i: cell.0, j: cell.1 }).parent(BRICK_LEVEL) == self.brick).collect();
                        *sq = Some((own, BTreeSet::new()));
                        STAGES.lock().unwrap()[4] += 1.0;
                    }
                    let (pieces, took) = sq.as_mut().unwrap();
                    took.insert(c);
                    let keys: Vec<(u32, u32)> = pieces.keys().filter(|k| mine(k)).copied().collect();
                    for key in keys {
                        let co = pieces.remove(&key).unwrap();
                        pending.entry(key).or_default().merge(co);
                    }
                }
            }
            STAGES.lock().unwrap()[5] += pending.len() as f64;
            let mut out = BTreeMap::new();
            for ((i, j), co) in pending {
                if let Some((o, _)) = world_bake::cell_object(f, Cell { face, level: CHUNK_LEVEL, i, j }, kind, co) {
                    out.insert((i, j), o);
                }
            }
            out
        })
    }
}

/// A brick read: its cut (without coarse grids) and its 2 m ground.
pub struct BrickParts {
    pub scene: Scene,
    pub ground: Lattice,
}

fn brick_parts(osm: &Object, open: &Object) -> Result<BrickParts, String> {
    let need = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("brick {}: no {} section", o.cell.token(), String::from_utf8_lossy(t))).map(|b| b.to_vec());
    let scene = Scene::from_bytes(&need(osm, SCEN)?)?;
    let mes = IntLattice::from_bytes(&need(open, HGTS)?)?;
    let carve = bricks::carve_of_runs(&need(osm, CARV)?, &mes)?;
    let over = bricks::overrides_of(&need(osm, COVR)?)?;
    Ok(BrickParts { scene, ground: bricks::join_ground(&mes, &carve, &over)? })
}

/// Why two neighbouring bricks disagree on their seam, if they do.
fn seam_differs(f: &S2Frame, a: Cell, pa: &BrickParts, b: Cell, pb: &BrickParts) -> Option<String> {
    let (la, lb) = (&pa.ground, &pb.ground);
    if [la.x0, la.z0, la.cell].map(f64::to_bits) != [lb.x0, lb.z0, lb.cell].map(f64::to_bits) {
        return Some("the ground's lattice is laid out differently".into());
    }
    for k in 0..la.nz.min(lb.nz) {
        for i in 0..la.nx.min(lb.nx) {
            if la.present(i, k) && lb.present(i, k) {
                if la.get(i, k).to_bits() != lb.get(i, k).to_bits() {
                    let p = la.pos(i, k);
                    return Some(format!("ground at ({:.0}, {:.0}): {} m against {} m", p[0], p[1], la.get(i, k), lb.get(i, k)));
                }
            }
        }
    }
    let m = BRICK_MARGIN;
    let samples = |s: &Scene| -> BTreeSet<[u64; 3]> {
        s.roads.iter().flat_map(|r| r.samples.iter()).filter(|q| world::near_cell(f, a, q.p[0], q.p[1], m) && world::near_cell(f, b, q.p[0], q.p[1], m)).map(|q| [q.p[0].to_bits(), q.p[1].to_bits(), q.y.to_bits()]).collect()
    };
    let (sa, sb) = (samples(&pa.scene), samples(&pb.scene));
    if sa != sb {
        return Some(format!("{} road samples on the seam against {}", sa.len(), sb.len()));
    }
    let trees = |s: &Scene| -> BTreeSet<[u32; 3]> { s.trees.iter().filter(|t| world::near_cell(f, a, t.p[0] as f64, t.p[2] as f64, m) && world::near_cell(f, b, t.p[0] as f64, t.p[2] as f64, m)).map(|t| t.p.map(f32::to_bits)).collect() };
    if trees(&pa.scene) != trees(&pb.scene) {
        return Some("the trees on the seam differ".into());
    }
    None
}

// ---- Reading -----------------------------------------------------------------------------

/// Whether `root` is a folder of bricks (its index there), or this run's cache of an
/// address of bricks (`.../v11`, `world_fetch`).
pub fn is_bricks(root: &Path) -> bool {
    if crate::world_fetch::is_fetched(root) {
        return root.ends_with(bricks::FOLDER);
    }
    std::fs::read(root.join(bricks::INDEX)).is_ok_and(|b| bricks::index_of(&b).is_ok())
}

/// A folder of bricks opened: its rows, its frame, and what has been built from it.
pub struct Bricks {
    pub root: PathBuf,
    pub rows: HashMap<(u64, BKind), u64>,
    pub frame: S2Frame,
    pub face: u8,
    /// A level-9 header (frame, credits, start, sea level, waters, lattices' geometry).
    pub head: Scene,
    coarse: Mutex<HashMap<(u64, BKind), Arc<Object>>>,
    full: Mutex<Vec<(Cell, Arc<Full>)>>,
    drawn: Mutex<Vec<(Cell, bool, Arc<OnceLock<Result<Arc<Drawn>, String>>>)>>,
    chunks: Mutex<HashMap<(Cell, bool), Arc<OnceLock<Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String>>>>>,
}

static OPEN: Mutex<Vec<Arc<Bricks>>> = Mutex::new(Vec::new());

/// The folder of bricks at `root` (opened once per run), or None when `root` is not one
/// (a `v10` folder).
pub fn of(root: &Path) -> Option<Result<Arc<Bricks>, String>> {
    if let Some(b) = OPEN.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|b| b.root == root) {
        return Some(Ok(b.clone()));
    }
    is_bricks(root).then(|| open(root))
}

/// The folder of bricks at `root`, opened once per run.
pub fn open(root: &Path) -> Result<Arc<Bricks>, String> {
    let mut v = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(b) = v.iter().find(|b| b.root == root) {
        return Ok(b.clone());
    }
    let b = Arc::new(Bricks::open_uncached(root)?);
    v.push(b.clone());
    Ok(b)
}

impl Bricks {
    pub fn open_uncached(root: &Path) -> Result<Bricks, String> {
        // (from the folder, or from the address this run's cache stands for)
        let idx = crate::world_store::read_object(root, bricks::INDEX).map_err(|e| format!("{}: {e}", root.display()))?;
        let mut rows = HashMap::new();
        for c in bricks::index_of(&idx)? {
            let rel = List::path(c);
            let l = List::from_bytes(&crate::world_store::read_object(root, &rel)?).map_err(|e| format!("{rel}: {e}"))?;
            for r in l.rows {
                rows.insert((r.id, r.kind), r.sum);
            }
        }
        // (a level-9 header: the first one listed)
        let mut nines: Vec<u64> = rows.keys().filter(|(id, k)| *k == BKind::Coarse && Cell::from_id(*id).is_some_and(|c| c.level == FAR_LEVEL)).map(|k| k.0).collect();
        nines.sort();
        let first = Cell::from_id(*nines.first().ok_or(format!("{}: no level-9 cell listed", root.display()))?).unwrap();
        let o = read_listed(root, &rows, BKind::Coarse, first)?.ok_or("no level-9 header")?;
        let head = Scene::from_bytes(o.get(HEAD).ok_or("a level-9 cell without its header")?)?;
        let frame = world::s2frame(&head).ok_or("the header has no frame")?;
        let b = Bricks { root: root.to_path_buf(), rows, frame, face: first.face, head, coarse: Mutex::new(HashMap::new()), full: Mutex::new(Vec::new()), drawn: Mutex::new(Vec::new()), chunks: Mutex::new(HashMap::new()) };
        Ok(b)
    }

    /// The object of `kind` of `c`, if listed (read and checked against its row).
    pub fn object(&self, kind: BKind, c: Cell) -> Result<Option<Object>, String> {
        read_listed(&self.root, &self.rows, kind, c)
    }

    fn coarse(&self, kind: BKind, c: Cell) -> Result<Option<Arc<Object>>, String> {
        if let Some(o) = self.coarse.lock().unwrap().get(&(c.id(), kind)) {
            return Ok(Some(o.clone()));
        }
        let Some(o) = self.object(kind, c)? else { return Ok(None) };
        let o = Arc::new(o);
        self.coarse.lock().unwrap().insert((c.id(), kind), o.clone());
        Ok(Some(o))
    }

    /// The brick of `c`: its cut and its 2 m ground.
    pub fn brick(&self, c: Cell) -> Result<BrickParts, String> {
        let osm = self.object(BKind::Brick, c)?.ok_or(format!("no brick {}", c.token()))?;
        let open = self.object(BKind::Heights, c)?.ok_or(format!("no heights of brick {}", c.token()))?;
        brick_parts(&osm, &open)
    }

    /// The identity of cell `c`'s objects (both sets), for the lists of children; 0: none.
    /// A felt tile's is its brick's and its own cell's.
    pub fn identity(&self, c: Cell) -> u64 {
        let pair = |c: Cell, a: BKind, b: BKind| match (self.rows.get(&(c.id(), a)), self.rows.get(&(c.id(), b))) {
            (Some(&a), Some(&b)) => identity(a, b),
            _ => 0,
        };
        if c.level == TILE_LEVEL {
            match pair(c.parent(BRICK_LEVEL), BKind::Brick, BKind::Heights) {
                0 => 0,
                b => identity(b, c.id()),
            }
        } else {
            pair(c, BKind::Coarse, BKind::CoarseHeights)
        }
    }

    /// Brick `b` read whole: its scene with its 2 m ground, the look of its pictures, its
    /// parked vehicles (the last few read are kept).
    pub fn full(&self, b: Cell) -> Result<Arc<Full>, String> {
        if let Some((_, f)) = self.full.lock().unwrap().iter().find(|(c, _)| *c == b) {
            return Ok(f.clone());
        }
        let osm = self.object(BKind::Brick, b)?.ok_or(format!("no brick {}", b.token()))?;
        let open = self.object(BKind::Heights, b)?.ok_or(format!("no heights of brick {}", b.token()))?;
        let BrickParts { mut scene, ground } = brick_parts(&osm, &open)?;
        scene.grid.fine = ground;
        let look = crate::scenery_view::Look::from_bytes(osm.get(LOOK).ok_or(format!("brick {}: no look", b.token()))?)?;
        let parked = park_of(osm.get(PARK).unwrap_or_default())?;
        let f = Arc::new(Full { scene, look, parked });
        let mut held = self.full.lock().unwrap();
        held.retain(|(c, _)| *c != b);
        held.push((b, f.clone()));
        if held.len() > FULL_HELD {
            held.remove(0);
        }
        Ok(f)
    }

    /// The far field, its land cover and the water cells round box `b` (the level-11 cells
    /// meeting it put together, in the area's grids' geometry, zero elsewhere); none where
    /// no level-11 cell meets it (a far view beyond the area's far field).
    fn coarse_grids(&self, b: [f64; 4]) -> Result<Option<(Dense, Dense, Dense)>, String> {
        let mut out: Option<(Dense, Dense, Dense)> = None;
        for c in self.frame.cells_in(b, MID_LEVEL, 1000.0) {
            let (Some(osm), Some(open)) = (self.coarse(BKind::Coarse, c)?, self.coarse(BKind::CoarseHeights, c)?) else { continue };
            let sec = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("coarse cell {}: no {}", c.token(), String::from_utf8_lossy(t))).and_then(Crop::from_bytes);
            let (fc, fm, cf, wa) = (sec(&osm, FCRV)?, sec(&open, FHGT)?, sec(&osm, CFAR)?, sec(&osm, WATR)?);
            let far = fc.zip(&fm, |c, m| if c == bricks::NONE_Q || m == bricks::NONE_Q { c } else { c.wrapping_add(m) })?;
            let o = out.get_or_insert_with(|| (far.empty_dense(), cf.empty_dense(), wa.empty_dense()));
            if !far.v.is_empty() {
                far.paste(&mut o.0, bricks::from_cm)?;
            }
            if !cf.v.is_empty() {
                cf.paste(&mut o.1, bricks::from_whole)?;
            }
            if !wa.v.is_empty() {
                wa.paste(&mut o.2, bricks::from_whole)?;
            }
        }
        Ok(out)
    }

    /// The panorama round box `b` (the level-9 cells meeting it).
    fn panorama(&self, b: [f64; 4]) -> Result<Dense, String> {
        let mut out: Option<Dense> = None;
        for c in self.frame.cells_in(b, FAR_LEVEL, 4000.0) {
            let (Some(osm), Some(open)) = (self.coarse(BKind::Coarse, c)?, self.coarse(BKind::CoarseHeights, c)?) else { continue };
            let sec = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("coarse cell {}: no {}", c.token(), String::from_utf8_lossy(t))).and_then(Crop::from_bytes);
            let p = sec(&osm, PCRV)?.zip(&sec(&open, PHGT)?, |c, m| if c == bricks::NONE_Q || m == bricks::NONE_Q { c } else { c.wrapping_add(m) })?;
            let o = out.get_or_insert_with(|| p.empty_dense());
            if !p.v.is_empty() {
                p.paste(o, bricks::from_dm)?;
            }
        }
        Ok(out.unwrap_or_default())
    }

    /// The scene a `v10` felt tile of `c` holds, from its brick and the coarse cells round
    /// it: the brick's cut, its ground (heights plus carving), the far field, its cover and
    /// the water kept round the cell as `world::cut` keeps them.
    pub fn tile_scene(&self, c: Cell) -> Result<Scene, String> {
        let full = self.full(c.parent(BRICK_LEVEL))?;
        let mut scene = world::recut(&full.scene, c, world::MARGIN);
        let bb = self.frame.bbox(c);
        let m = world::MARGIN;
        scene.world.parked = full.scene.world.parked.iter().filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m).cloned().collect();
        let (g, gw) = world::tile_boxes(&self.frame, c);
        let (far, cfar, water) = self.coarse_grids(world::grow(gw, 3.0 * 16.0))?.ok_or("no coarse cell round a brick")?;
        scene.grid.far = world::mask_dense(&far, g);
        scene.cover.far = world::mask_dense(&cfar, g);
        scene.water = world::mask_dense(&water, gw);
        Ok(scene)
    }

    /// The felt tile of `c` for the game, its chunks listed by identity.
    pub fn tile(&self, c: Cell) -> Result<world::Tile, String> {
        let mut scene = self.tile_scene(c)?;
        let id = self.identity(c);
        scene.world.kids = (0..16u64).flat_map(|k| [identity(id, 2 * k + 1), identity(id, 2 * k + 2)]).collect();
        let terrain = SceneTerrain::new(&scene);
        Ok(world::Tile { cell: c, scene, terrain })
    }

    /// The level-15 pictures of brick `c` at `low` or full geometry, built from its scene
    /// with the split chunk builder: every 250 m square chunk meeting the brick, the pieces
    /// of its own level-15 cells merged in the bake's order (row by row), skirts added.
    /// Built once per run and geometry.
    pub fn chunks(&self, c: Cell, low: bool) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
        let slot = self.chunks.lock().unwrap().entry((c, low)).or_default().clone();
        slot.get_or_init(|| self.build_chunks(c, low).map(Arc::new)).clone()
    }

    pub fn build_chunks(&self, c: Cell, low: bool) -> Result<BTreeMap<(u32, u32), MeshObject>, String> {
        let t = std::time::Instant::now();
        let d = self.drawn(c.parent(BRICK_LEVEL), low)?;
        let t1 = t.elapsed().as_secs_f64();
        let out = crate::scenery_view::with_look(Some(d.look.clone()), || d.pictures(&self.frame, self.face, c, low));
        let mut st = STAGES.lock().unwrap();
        st[3] += t.elapsed().as_secs_f64() - t1;
        Ok(out)
    }

    /// Brick `b` made ready to draw at `low` or full geometry: its scene with the coarse
    /// grids round it, its physics surface, the drawing's shared part (the last few kept).
    fn drawn(&self, b: Cell, low: bool) -> Result<Arc<Drawn>, String> {
        let slot = {
            let mut held = self.drawn.lock().unwrap();
            if let Some((_, _, d)) = held.iter().find(|(c, l, _)| *c == b && *l == low) {
                d.clone()
            } else {
                let d: Arc<OnceLock<Result<Arc<Drawn>, String>>> = Arc::default();
                held.push((b, low, d.clone()));
                if held.len() > DRAWN_HELD {
                    held.remove(0);
                }
                d
            }
        };
        slot.get_or_init(|| {
            let t = std::time::Instant::now();
            let full = self.full(b)?;
            let mut scene = full.scene.clone();
            let (g, gw) = world::tile_boxes(&self.frame, b);
            let (far, cfar, water) = self.coarse_grids(world::grow(gw, 3.0 * 16.0))?.ok_or("no coarse cell round a brick")?;
            scene.grid.far = world::mask_dense(&far, g);
            scene.cover.far = world::mask_dense(&cfar, g);
            scene.water = world::mask_dense(&water, gw);
            let t1 = t.elapsed().as_secs_f64();
            let terrain = Arc::new(SceneTerrain::new(&scene));
            let road = RoadScene { scene, terrain, path: PathBuf::new(), modified: None };
            let t2 = t.elapsed().as_secs_f64();
            // (the parked vehicles as the area placed them, not placed again on the brick)
            crate::parking::preset(&road, full.parked.clone());
            let mut look = full.look.clone();
            look.roads = road.scene.world.roads.iter().map(|p| (p.id, p.first, p.s0, p.s1)).collect();
            let look = Arc::new(look);
            let sh = crate::scenery_view::with_look(Some(look.clone()), || road_view::with_low(low, || road_view::shared(&road.terrain, &road.scene)));
            let t3 = t.elapsed().as_secs_f64();
            let mut st = STAGES.lock().unwrap();
            for (k, d) in [t1, t2 - t1, t3 - t2].into_iter().enumerate() {
                st[k] += d;
            }
            Ok(Arc::new(Drawn { brick: b, road, sh, look, squares: Mutex::new(HashMap::new()) }))
        })
        .clone()
    }

    /// The picture of level-15 cell `c` (an empty object where nothing is drawn).
    pub fn chunk(&self, c: Cell, kind: Kind) -> Result<MeshObject, String> {
        let all = self.chunks(c.parent(TILE_LEVEL), kind == Kind::ChunkLow)?;
        Ok(all.get(&(c.i, c.j)).cloned().unwrap_or_else(|| {
            let bb = self.frame.bbox(c);
            MeshObject { cell: c, kind, reference: [(bb[0] / CHUNK).floor() * CHUNK, 0.0, (bb[2] / CHUNK).floor() * CHUNK], parts: Vec::new(), grids: Vec::new(), calls: Vec::new(), kids: Vec::new() }
        }))
    }

    /// A coarse scene round box `b` for the distant views: the header, the far field, its
    /// cover, the water and the panorama there.
    fn coarse_road(&self, b: [f64; 4]) -> Result<RoadScene, String> {
        let mut scene = self.head.clone();
        // (beyond the far field: the panorama alone)
        let (far, cfar, water) = self.coarse_grids(b)?.unwrap_or_default();
        scene.grid.far = far;
        scene.cover.far = cfar;
        scene.water = water;
        scene.panorama = self.panorama(b)?;
        let terrain = Arc::new(SceneTerrain::new(&scene));
        Ok(RoadScene { scene, terrain, path: PathBuf::new(), modified: None })
    }

    /// The middle (level 11) or far (level 9) view of `c`, built from the coarse cells as
    /// the bake builds them from the whole area (`world_bake::distant_object`): its ground
    /// from the 16 m far field and the panorama, its children listed by identity.
    pub fn distant(&self, c: Cell) -> Result<MeshObject, String> {
        let (kind, cell, patch, kid) = if c.level == MID_LEVEL { (Kind::Mid, MID_CELL, CHUNK_LEVEL, TILE_LEVEL) } else { (Kind::Far, FAR_CELL, MID_LEVEL, MID_LEVEL) };
        let road = self.coarse_road(world::grow(self.frame.bbox(c), 3.0 * cell))?;
        let land = world_bake::Land { road: &road, cell };
        let lakes = (kind == Kind::Far).then(|| {
            let mut lk = MeshBuilder::new();
            lk.colour = road_view::SEA;
            road_view::lake_quads(&road, &mut lk);
            lk
        });
        let kids = c.children(kid - c.level).map(|k| self.identity(k)).collect();
        Ok(world_bake::distant_object(&land, &self.frame, c, kind, patch, lakes.as_ref(), kids))
    }

    /// The level-9 cells listed, with their identities (the directory's children).
    pub fn far_cells(&self) -> Vec<(Cell, u64)> {
        let mut v: Vec<(Cell, u64)> = self.rows.keys().filter(|(_, k)| *k == BKind::Coarse).filter_map(|(id, _)| Cell::from_id(*id)).filter(|c| c.level == FAR_LEVEL).map(|c| (c, self.identity(c))).collect();
        v.sort();
        v
    }

    /// A directory scene for `World` (the header of the start's level-5 cell, its far cells
    /// listed by identity).
    pub fn directory(&self) -> Scene {
        let mut d = self.head.clone();
        let start = d.start;
        let dc = self.frame.cell(start[0], start[1], world_bake::DIR_LEVEL);
        let ids: HashMap<Cell, u64> = self.far_cells().into_iter().collect();
        d.world.tile = Some(m7_scene::format::TileRec { face: dc.face, level: dc.level, i: dc.i, j: dc.j, area: String::new(), margin: 0.0, bake: 0 });
        d.world.kids = dc.children(FAR_LEVEL - dc.level).map(|k| ids.get(&k).copied().unwrap_or(0)).collect();
        d
    }
}

/// The level-15 pictures of brick `c` drawn from `road` (a brick's scene, or the whole
/// area), as the bake draws them: every square chunk meeting the brick, the pieces of the
/// brick's own cells merged row by row, skirts added.
/// Where building the pictures of felt tiles spent its time this run [s]: reading the
/// tile out of its brick, its physics surface, the drawing's shared part, the chunks; then
/// the 250 m squares built and the level-15 cells kept (`Bricks::build_chunks`).
static STAGES: Mutex<[f64; 6]> = Mutex::new([0.0; 6]);

/// The pictures `check` compared, by geometry and by whether they lie within
/// `world::MARGIN` of their brick's edge: [pieces, equal].
static BANDS: Mutex<[[usize; 2]; 4]> = Mutex::new([[0; 2]; 4]);

/// The same by geometry and by the depth inside the brick in steps of 32 m (the last: 128 m
/// and more): [pieces, equal].
static DEPTHS: Mutex<[[[usize; 2]; 5]; 2]> = Mutex::new([[[0; 2]; 5]; 2]);

#[cfg(test)]
pub(crate) fn brick_pictures(road: &RoadScene, sh: &road_view::Shared, f: &S2Frame, face: u8, c: Cell, low: bool) -> BTreeMap<(u32, u32), MeshObject> {
    let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
    road_view::with_low(low, || {
        let bb = f.bbox(c);
        let (i0, i1) = ((bb[0] / CHUNK).floor() as i32, (bb[1] / CHUNK).floor() as i32);
        let (k0, k1) = ((bb[2] / CHUNK).floor() as i32, (bb[3] / CHUNK).floor() as i32);
        let mut pending: world_bake::Pieces = BTreeMap::new();
        for k in k0..=k1 {
            for i in i0..=i1 {
                for (cell, co) in world_bake::chunk_pieces(road, sh, (i, k), f, face) {
                    if (Cell { face, level: CHUNK_LEVEL, i: cell.0, j: cell.1 }).parent(TILE_LEVEL) == c {
                        pending.entry(cell).or_default().merge(co);
                    }
                }
            }
        }
        {
            let mut st = STAGES.lock().unwrap();
            st[4] += ((i1 - i0 + 1) * (k1 - k0 + 1)) as f64;
            st[5] += pending.len() as f64;
        }
        let mut out = BTreeMap::new();
        for ((i, j), co) in pending {
            if let Some((o, _)) = world_bake::cell_object(f, Cell { face, level: CHUNK_LEVEL, i, j }, kind, co) {
                out.insert((i, j), o);
            }
        }
        out
    })
}

/// The object of `kind` of `c` in folder `root`, if `rows` list it (checked against its row).
fn read_listed(root: &Path, rows: &HashMap<(u64, BKind), u64>, kind: BKind, c: Cell) -> Result<Option<Object>, String> {
    let Some(&sum) = rows.get(&(c.id(), kind)) else { return Ok(None) };
    let rel = bricks::path(kind, c, sum);
    let b = crate::world_store::read_object(root, &rel)?;
    let o = Object::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
    if Object::checksum(&b) != sum || o.cell != c || o.kind != kind {
        return Err(format!("{rel}: not the object listed"));
    }
    Ok(Some(o))
}

// ---- Checks ------------------------------------------------------------------------------

/// A folder named, or its version folder `v` inside it.
fn resolve(dir: &str, v: &str) -> PathBuf {
    let p = Path::new(dir);
    if p.file_name().is_some_and(|n| n == v) { p.to_path_buf() } else { p.join(v) }
}

/// A felt tile's scene with what tells its bake apart left out (names, area, bake, the
/// children's checksums, the origin): what a brick reads back to.
fn normalised(mut s: Scene) -> Scene {
    s.name = String::new();
    s.origin_utm = [0.0, 0.0];
    s.origin_latlon = [0.0, 0.0];
    s.world.kids.clear();
    if let Some(t) = s.world.tile.as_mut() {
        t.area.clear();
        t.bake = 0;
    }
    s
}

/// Which part of two tile scenes differs (the first found).
fn what_differs(a: &Scene, b: &Scene) -> String {
    let parts: [(&str, bool); 9] = [
        ("2 m ground", a.grid.fine == b.grid.fine),
        ("far field", a.grid.far == b.grid.far),
        ("4 m cover", a.cover.cells == b.cover.cells),
        ("far cover", a.cover.far == b.cover.far),
        ("water", a.water == b.water),
        ("roads", a.roads == b.roads),
        ("trees", a.trees == b.trees),
        ("buildings", a.buildings == b.buildings),
        ("world record", a.world == b.world),
    ];
    parts.iter().filter(|p| !p.1).map(|p| p.0).collect::<Vec<_>>().join(", ")
}

/// How two pictures of a cell differ: per draw group the triangles (v10 against built,
/// `=` when the same bytes), the calls and the grid pieces.
fn piece_diff(a: Option<&MeshObject>, b: Option<&MeshObject>) -> String {
    let (Some(a), Some(b)) = (a, b) else { return format!("one is missing (v10 {}, built {})", a.is_some(), b.is_some()) };
    let mut out = Vec::new();
    let groups: BTreeSet<u8> = a.parts.iter().chain(&b.parts).map(|p| p.group).collect();
    for g in groups {
        let (pa, pb) = (a.parts.iter().find(|p| p.group == g), b.parts.iter().find(|p| p.group == g));
        let n = |p: Option<&m7_scene::meshfile::Part>| p.map_or(0, |p| p.nor.len());
        if pa != pb {
            out.push(format!("group {g} {}/{}", n(pa), n(pb)));
        }
    }
    if a.calls != b.calls {
        let kinds = |o: &MeshObject| o.calls.iter().map(|c| c.kind).collect::<BTreeSet<_>>();
        out.push(format!("calls {}/{} (kinds {:?}/{:?})", a.calls.len(), b.calls.len(), kinds(a), kinds(b)));
    }
    if a.grids != b.grids {
        out.push(format!("grids {}/{}", a.grids.len(), b.grids.len()));
    }
    if a.reference != b.reference {
        out.push("reference".into());
    }
    if out.is_empty() { "same content, other bytes".into() } else { out.join(", ") }
}

/// `--check-bricks DIR --against V10DIR`: the bricks of `v11` read back against the `v10`
/// bake of the same area file: each felt tile's scene equal to the brick read back (the
/// ground node for node), and each level-15 picture built from the bricks equal to the
/// stored piece (its checksum), at both geometries; with the build times. `sample` > 0:
/// that many tiles spread over the area; 0: every tile. With `payloads`, each object's
/// payload (before compression) is written there, to measure other compressors on it.
pub fn check(v11: &str, v10: &str, sample: usize, payloads: Option<&str>) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let b = Bricks::open_uncached(&resolve(v11, bricks::FOLDER))?;
    let r10 = resolve(v10, &world::version_folder());
    let mut tiles: Vec<(Cell, u64)> = std::fs::read_dir(r10.join(TILE_LEVEL.to_string()))
        .map_err(|e| format!("{}: {e}", r10.display()))?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let mut p = n.strip_suffix(".m7t")?.split('.');
            let (tok, sum) = (p.next()?, p.next()?);
            Some((Cell::from_token(tok)?, u64::from_str_radix(sum, 16).ok()?))
        })
        .collect();
    tiles.sort();
    let all = tiles.len();
    if sample > 0 && sample < all {
        tiles = (0..sample).map(|k| tiles[k * all / sample]).collect();
    }
    let missing: Vec<String> = tiles.iter().filter(|(c, _)| b.identity(*c) == 0).map(|(c, _)| c.token()).collect();
    let next = AtomicUsize::new(0);
    type One = (Cell, Result<(bool, String, [usize; 4], [f64; 2], usize), String>);
    let res: Mutex<Vec<One>> = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(c, sum)) = tiles.get(n) else { break };
                if b.identity(c) == 0 {
                    continue;
                }
                let r = (|| {
                    let rel = format!("{}/{}.{sum:016x}.m7t", c.level, c.token());
                    let t10 = world::Tile::read(&std::fs::read(r10.join(&rel)).map_err(|e| format!("{rel}: {e}"))?, sum)?;
                    let kids = t10.scene.world.kids.clone();
                    let a = normalised(t10.scene);
                    let mine = normalised(b.tile_scene(c)?);
                    let same = a.to_bytes() == mine.to_bytes();
                    let inner = {
                        let (t, k) = (world::grow(b.frame.bbox(c), world::MARGIN), b.frame.bbox(c.parent(BRICK_LEVEL)));
                        t[0] >= k[0] && t[1] <= k[1] && t[2] >= k[2] && t[3] <= k[3]
                    };
                    let why = if same { String::new() } else { what_differs(&a, &mine) };
                    // [low equal, low listed, full equal, full listed]
                    let mut eq = [0usize; 4];
                    let mut secs = [0.0; 2];
                    let mut chunks = 0;
                    let mut diffs: Vec<String> = Vec::new();
                    // [low near the brick's edge, low deeper, full near, full deeper]: [pieces, equal]
                    let mut bands = [[0usize; 2]; 4];
                    for (g, low) in [(0, true), (1, false)] {
                        let t = std::time::Instant::now();
                        let built = b.build_chunks(c, low)?;
                        secs[g] = t.elapsed().as_secs_f64();
                        chunks = chunks.max(built.len());
                        for (k, kc) in c.children(CHUNK_LEVEL - c.level).enumerate() {
                            let want = kids.get(2 * k + g).copied().unwrap_or(0);
                            let got = built.get(&(kc.i, kc.j)).map_or(0, |o| MeshObject::checksum(&o.to_bytes()));
                            if want != 0 || got != 0 {
                                eq[2 * g + 1] += 1;
                                eq[2 * g] += (want == got) as usize;
                                // (how deep inside its brick the piece lies: its corners' least depth)
                                let depth = b.frame.corners(kc).iter().map(|p| world::depth_in(&b.frame, c.parent(BRICK_LEVEL), p[0], p[1])).fold(f64::INFINITY, f64::min);
                                let deep = depth >= world::MARGIN;
                                bands[2 * g + deep as usize][0] += 1;
                                bands[2 * g + deep as usize][1] += (want == got) as usize;
                                let bucket = (depth / 32.0).floor().min(4.0) as usize;
                                DEPTHS.lock().unwrap()[g][bucket][0] += 1;
                                DEPTHS.lock().unwrap()[g][bucket][1] += (want == got) as usize;
                                if want != got && diffs.len() < 3 {
                                    let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
                                    let rel = format!("{}/{}.{want:016x}.{}.m7m", kc.level, kc.token(), kind.name());
                                    let theirs = std::fs::read(r10.join(&rel)).ok().and_then(|b| MeshObject::from_bytes(&b).ok());
                                    diffs.push(format!("{} {}: {}", kc.token(), kind.name(), piece_diff(theirs.as_ref(), built.get(&(kc.i, kc.j)))));
                                }
                            }
                        }
                    }
                    let why = format!("{}{why}", if inner { "" } else { "[at its brick's edge] " });
                    BANDS.lock().unwrap().iter_mut().zip(bands).for_each(|(a, b)| {
                        a[0] += b[0];
                        a[1] += b[1];
                    });
                    Ok((same, if diffs.is_empty() { why } else { format!("{why}; {}", diffs.join("; ")) }, eq, secs, chunks))
                })();
                res.lock().unwrap().push((c, r));
            });
        }
    });
    let mut res = res.into_inner().unwrap();
    res.sort_by_key(|r| r.0);
    let (mut same, mut eq, mut secs, mut chunks) = (0, [0usize; 4], Vec::new(), 0);
    let mut lines = Vec::new();
    for (c, r) in &res {
        match r {
            Ok((s, why, e, t, n)) => {
                same += *s as usize;
                for k in 0..4 {
                    eq[k] += e[k];
                }
                secs.push(*t);
                chunks += n;
                if !s || e[0] != e[1] || e[2] != e[3] {
                    lines.push(format!("  {}: ground {}, low {}/{}, full {}/{} {why}", c.token(), if *s { "equal" } else { "differs" }, e[0], e[1], e[2], e[3]));
                }
            }
            Err(e) => lines.push(format!("  {}: {e}", c.token())),
        }
    }
    lines.truncate(40);
    let n = res.len().max(1) as f64;
    let mean = |g: usize| secs.iter().map(|t| t[g]).sum::<f64>() / n;
    let max = |g: usize| secs.iter().map(|t| t[g]).fold(0.0, f64::max);
    let mut out = format!(
        "{} of {all} tiles checked ({} without a brick: {}); ground and cut equal in {same}; pictures equal at low {}/{}, at full {}/{}\n\
         building a brick's pictures: low {:.2} s mean, {:.2} s at most; full {:.2} s mean, {:.2} s at most ({:.0} ms per level-15 cell drawn at full, one thread per brick, {threads} bricks at once)\n{}",
        res.len(),
        missing.len(),
        missing.iter().take(5).cloned().collect::<Vec<_>>().join(" "),
        eq[0],
        eq[1],
        eq[2],
        eq[3],
        mean(0),
        max(0),
        mean(1),
        max(1),
        1000.0 * secs.iter().map(|t| t[1]).sum::<f64>() / chunks.max(1) as f64,
        lines.join("\n")
    );
    {
        let st = STAGES.lock().unwrap();
        let all: f64 = st[..4].iter().sum::<f64>().max(1e-9);
        out.push_str(&format!(
            "\nwhere the time goes (both geometries, summed over threads): tile from its brick {:.1} s ({:.0} %), physics surface {:.1} s ({:.0} %), drawing's shared part {:.1} s ({:.0} %), chunks {:.1} s ({:.0} %); {:.0} squares of 250 m built for {:.0} level-15 cells kept",
            st[0], 100.0 * st[0] / all, st[1], 100.0 * st[1] / all, st[2], 100.0 * st[2] / all, st[3], 100.0 * st[3] / all, st[4], st[5]
        ));
        let bd = BANDS.lock().unwrap();
        out.push_str(&format!(
            "\npictures equal within {:.0} m of their brick's edge: low {}/{}, full {}/{}; deeper inside: low {}/{}, full {}/{}",
            world::MARGIN, bd[0][1], bd[0][0], bd[2][1], bd[2][0], bd[1][1], bd[1][0], bd[3][1], bd[3][0]
        ));
        let dp = DEPTHS.lock().unwrap();
        for (g, name) in [(0, "low"), (1, "full")] {
            out.push_str(&format!(
                "\npictures equal at {name} by their least depth inside the brick: {}",
                (0..5).map(|k| format!("{}{} m: {}/{}", 32 * k, if k < 4 { format!("-{}", 32 * (k + 1)) } else { "+".into() }, dp[g][k][1], dp[g][k][0])).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    if let Some(dir) = payloads {
        let mut n = 0;
        for ((id, kind), sum) in &b.rows {
            let c = Cell::from_id(*id).unwrap();
            let rel = bricks::path(*kind, c, *sum);
            let o = Object::from_bytes(&std::fs::read(b.root.join(&rel)).map_err(|e| format!("{rel}: {e}"))?)?;
            let p = Path::new(dir).join(rel.replace('/', "_")).with_extension("bin");
            std::fs::write(&p, o.payload()).map_err(|e| format!("{}: {e}", p.display()))?;
            n += 1;
        }
        out += &format!("\n{n} payloads written to {dir}");
    }
    Ok(out + &format!("\nall in {:.0} s", t0.elapsed().as_secs_f64()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The coast road baked in the world frame with its ground as measured, if at hand
    /// (`$M7_SCENES/world-tusa-cefalu.m7scene` and `.heights`).
    fn area() -> Option<(RoadScene, Scene, S2Frame, u8)> {
        let dir = std::env::var("M7_SCENES").ok()?;
        let file = Path::new(&dir).join("world-tusa-cefalu.m7scene");
        let heights = Scene::load(&file.with_extension("heights")).ok()?;
        let (road, f, face) = world_bake::load_area(&file).ok()?;
        Some((road, heights, f, face))
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-bricks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn rows(root: &Path) -> BTreeMap<(u64, BKind), u64> {
        Bricks::open_uncached(root).unwrap().rows.into_iter().collect()
    }

    /// Bricks read back to the felt tiles of the area (the ground node for node), and their
    /// pictures are the area's, for bricks spread over the road; the same bake twice gives
    /// the same objects.
    #[test]
    fn bricks_read_back_and_draw_as_the_area() {
        let Some((road, heights, f, face)) = area() else {
            eprintln!("world-tusa-cefalu.m7scene and .heights not in $M7_SCENES: skipped");
            return;
        };
        let (a, b) = (scratch("a"), scratch("b"));
        bake_road(&road, &heights, &f, &a, None).unwrap();
        bake_road(&road, &heights, &f, &b, None).unwrap();
        assert_eq!(rows(&a), rows(&b), "the same bake twice gives other objects");
        let bricks = Bricks::open_uncached(&a).unwrap();
        let cells = world::tile_cells(&road.scene);
        let parked = crate::parking::for_road(&road);
        let sh_low = road_view::with_low(true, || road_view::shared(&road.terrain, &road.scene));
        let sh_full = road_view::with_low(false, || road_view::shared(&road.terrain, &road.scene));
        let sample = [cells[0], cells[cells.len() / 3], cells[cells.len() / 2], cells[cells.len() - 1]];
        for &c in sample.iter() {
            // (inside its brick a felt tile is the whole's cut; at the brick's edge, the cut of
            // the brick's)
            let inner = {
                let (t, k) = (world::grow(f.bbox(c), world::MARGIN), f.bbox(c.parent(BRICK_LEVEL)));
                t[0] >= k[0] && t[1] <= k[1] && t[2] >= k[2] && t[3] <= k[3]
            };
            let mut cut = if inner { world::cut(&road.scene, c, "", 0) } else { world::recut(&world::cut_in(&road.scene, c.parent(BRICK_LEVEL), "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN), c, world::MARGIN) };
            let bb = f.bbox(c);
            let m = world::MARGIN;
            cut.world.parked = parked
                .iter()
                .filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m)
                .map(|p| m7_scene::format::ParkedRec { kind: crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8, c: p.c, yaw: p.yaw })
                .collect();
            let (want, got) = (normalised(cut), normalised(bricks.tile_scene(c).unwrap()));
            assert!(want.to_bytes() == got.to_bytes(), "brick {}: {} differ", c.token(), what_differs(&want, &got));
        }
        for &c in sample.iter() {
            for (low, sh) in [(true, &sh_low), (false, &sh_full)] {
                let from_area = brick_pictures(&road, sh, &f, face, c, low);
                let from_brick = bricks.build_chunks(c, low).unwrap();
                // (the pieces deeper than `world::MARGIN` inside their brick: nearer its edge
                // the brick holds only `BRICK_MARGIN` of what lies beyond)
                let deep = |k: &(u32, u32)| {
                    let kc = Cell { face, level: CHUNK_LEVEL, i: k.0, j: k.1 };
                    f.corners(kc).iter().map(|p| world::depth_in(&f, c.parent(BRICK_LEVEL), p[0], p[1])).fold(f64::INFINITY, f64::min) >= world::MARGIN
                };
                let sums = |m: &BTreeMap<(u32, u32), MeshObject>| m.iter().filter(|(k, _)| deep(k)).map(|(k, o)| (*k, MeshObject::checksum(&o.to_bytes()))).collect::<Vec<_>>();
                assert_eq!(sums(&from_area), sums(&from_brick), "brick {} at {} geometry: pictures differ", c.token(), if low { "low" } else { "full" });
            }
        }
        let _ = (std::fs::remove_dir_all(&a), std::fs::remove_dir_all(&b));
    }

    /// Why a level-15 picture built from a brick differs from the area's (a measurement,
    /// run by hand): each tile of `$M7_DIAG_V10` (a v10 bake of the coast road) whose
    /// pictures at `low` differ when built from its brick (cut with `BRICK_MARGIN`) is built
    /// again from bricks cut with wider margins and from the whole area, and each differing
    /// piece is named with the narrowest margin that gives the area's picture.
    #[test]
    #[ignore]
    fn why_pictures_differ() {
        let (Some((road, _, f, face)), Ok(v10), Ok(v11)) = (area(), std::env::var("M7_DIAG_V10"), std::env::var("M7_DIAG_V11")) else {
            eprintln!("needs $M7_SCENES/world-tusa-cefalu.m7scene, $M7_DIAG_V10 and $M7_DIAG_V11");
            return;
        };
        let stored = Bricks::open_uncached(&resolve(&v11, bricks::FOLDER)).unwrap();
        let low = std::env::var("M7_DIAG_FULL").is_err();
        let whole = &road.scene;
        let r10 = resolve(&v10, &world::version_folder());
        let mut tiles: Vec<(Cell, Vec<u64>)> = std::fs::read_dir(r10.join(TILE_LEVEL.to_string()))
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                let mut p = n.strip_suffix(".m7t")?.split('.');
                let (tok, sum) = (p.next()?, p.next()?);
                let rel = format!("{TILE_LEVEL}/{n}");
                let t = world::Tile::read(&std::fs::read(r10.join(&rel)).ok()?, u64::from_str_radix(sum, 16).ok()?).ok()?;
                Some((Cell::from_token(tok)?, t.scene.world.kids.clone()))
            })
            .collect();
        tiles.sort_by_key(|t| t.0);
        let pass = crate::parking::for_road(&road);
        let rects = crate::junction_view::patch_rects(&road.terrain);
        // (a brick of margin `m` made ready to draw, as `Bricks::drawn` does)
        let made = |b: Cell, m: f64| -> (RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>) {
            let mut cut = world::cut_in(whole, b, "", 0, m, m.max(BRICK_GROUND_MARGIN));
            let (bn, tn) = world::cut_numbers(whole, b, m);
            let mut look = crate::scenery_view::Look::of(whole, &cut, bn, tn);
            look.low_skip = low_skip(&road, &cut);
            look.arrows = arrows(&road, &rects, &cut);
            let (g, gw) = world::tile_boxes(&f, b);
            cut.grid.far = world::mask_dense(&whole.grid.far, g);
            cut.cover.far = world::mask_dense(&whole.cover.far, g);
            cut.water = world::mask_dense(&whole.water, gw);
            let bb = f.bbox(b);
            let parked: Vec<crate::parking::Parked> = pass.iter().filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m).cloned().collect();
            let terrain = Arc::new(SceneTerrain::new(&cut));
            let r = RoadScene { scene: cut, terrain, path: PathBuf::new(), modified: None };
            crate::parking::preset(&r, parked);
            look.roads = r.scene.world.roads.iter().map(|p| (p.id, p.first, p.s0, p.s1)).collect();
            let look = Arc::new(look);
            let sh = crate::scenery_view::with_look(Some(look.clone()), || road_view::with_low(low, || road_view::shared(&r.terrain, &r.scene)));
            (r, sh, look)
        };
        let g = if low { 0 } else { 1 };
        let margins = [BRICK_MARGIN, 128.0, 512.0, 2048.0];
        let sh_whole = road_view::with_low(low, || road_view::shared(&road.terrain, &road.scene));
        let mut by_brick: BTreeMap<Cell, Vec<&(Cell, Vec<u64>)>> = BTreeMap::new();
        for t in &tiles {
            by_brick.entry(t.0.parent(BRICK_LEVEL)).or_default().push(t);
        }
        let mut tally: BTreeMap<String, usize> = BTreeMap::new();
        let mut lines = Vec::new();
        for (b, ts) in by_brick {
            // [margin] -> the brick made, built only once something differs at the margin before
            let mut ready: Vec<Option<(RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>)>> = vec![None, None, None, None];
            for &&(c, ref kids) in &ts {
                let want = |k: usize| kids.get(2 * k + g).copied().unwrap_or(0);
                let sums = |m: &BTreeMap<(u32, u32), MeshObject>, k: usize, kc: Cell| { let _ = k; m.get(&(kc.i, kc.j)).map_or(0, |o| MeshObject::checksum(&o.to_bytes())) };
                // (the pieces that differ as the bricks are stored and read)
                let first = stored.build_chunks(c, low).unwrap();
                let mut open: Vec<(usize, Cell)> = c.children(CHUNK_LEVEL - c.level).enumerate().filter(|&(k, kc)| sums(&first, k, kc) != want(k)).collect();
                let mut found: BTreeMap<usize, String> = BTreeMap::new();
                for (mi, &m) in margins.iter().enumerate() {
                    if open.is_empty() {
                        break;
                    }
                    if ready[mi].is_none() {
                        ready[mi] = Some(made(b, m));
                    }
                    let (r, sh, look) = ready[mi].as_ref().unwrap();
                    let built = crate::scenery_view::with_look(Some(look.clone()), || brick_pictures(r, sh, &f, face, c, low));
                    open.retain(|&(k, kc)| {
                        let w = want(k);
                        let got = sums(&built, k, kc);
                        if w == got {
                            found.insert(k, if mi == 0 { "the cut read back (not the cut)".into() } else { format!("margin {m} m") });
                            return false;
                        }
                        true
                    });
                }
                if !open.is_empty() {
                    let built = brick_pictures(&road, &sh_whole, &f, face, c, low);
                    for &(k, kc) in &open {
                        let w = want(k);
                        found.insert(k, if sums(&built, k, kc) == w { "the whole area only".into() } else { "not even the whole area".into() });
                    }
                }
                for (k, why) in found {
                    let kc = c.children(CHUNK_LEVEL - c.level).nth(k).unwrap();
                    let depth = f.corners(kc).iter().map(|p| world::depth_in(&f, b, p[0], p[1])).fold(f64::INFINITY, f64::min);
                    let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
                    let rel = format!("{}/{}.{:016x}.{}.m7m", kc.level, kc.token(), want(k), kind.name());
                    let theirs = std::fs::read(r10.join(&rel)).ok().and_then(|b| MeshObject::from_bytes(&b).ok());
                    *tally.entry(why.clone()).or_default() += 1;
                    lines.push(format!("{} (depth {:.0} m): {why}; at {BRICK_MARGIN} m: {}", kc.token(), depth, piece_diff(theirs.as_ref(), first.get(&(kc.i, kc.j)))));
                }
            }
            eprintln!("brick {} done ({} pieces differ so far)", b.token(), lines.len());
        }
        println!("WHY {} pieces at {}:", lines.len(), if low { "low" } else { "full" });
        for l in &lines {
            println!("WHY   {l}");
        }
        for (k, n) in tally {
            println!("WHY TALLY {k}: {n}");
        }
    }

    /// What differs, layer by layer, in the level-15 pictures `$M7_DIAG_PIECES` (tokens)
    /// built from the whole area and from bricks cut otherwise (`$M7_DIAG_VARIANTS`: `M/GM`
    /// cut with margin M and ground margin GM; `roads`, the brick with its roads whole,
    /// every sample from the first), at `low`, and whether they come out as the area's (a
    /// measurement, run by hand).
    #[test]
    #[ignore]
    fn why_far_pictures_differ() {
        let (Some((road, _, f, face)), Ok(list)) = (area(), std::env::var("M7_DIAG_PIECES")) else {
            eprintln!("needs $M7_SCENES/world-tusa-cefalu.m7scene and $M7_DIAG_PIECES");
            return;
        };
        let low = std::env::var("M7_DIAG_FULL").is_err();
        let whole = &road.scene;
        let pass = crate::parking::for_road(&road);
        let rects = crate::junction_view::patch_rects(&road.terrain);
        let pieces: Vec<Cell> = list.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| Cell::from_token(t).expect("a token")).collect();
        // (variants: `roads`, the brick with its roads whole; `M/GM`, cut with margin M and
        // ground margin GM)
        let variants: Vec<String> = std::env::var("M7_DIAG_VARIANTS").unwrap_or("32/128,roads".into()).split(',').map(str::to_string).collect();
        let made = |b: Cell, v: &str| -> (RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>) {
            // (`roads<`: from the first sample only; `roads>`: to the last only)
            let roads_whole = v.starts_with("roads");
            let (m, gm) = match v.split_once('/') {
                Some((a, g)) => (a.parse().unwrap(), g.parse().unwrap()),
                None => (BRICK_MARGIN, BRICK_GROUND_MARGIN),
            };
            let mut cut = world::cut_in(whole, b, "", 0, m, gm);
            if roads_whole {
                for (k, p) in cut.world.roads.iter_mut().enumerate() {
                    let all = &whole.roads[p.id as usize].samples;
                    let (lo, hi) = (p.first as usize, p.first as usize + cut.roads[k].samples.len() - 1);
                    let (a, z) = match v {
                        "roads<" => (0, hi),
                        "roads>" => (lo, all.len() - 1),
                        _ => (0, all.len() - 1),
                    };
                    cut.roads[k].samples = all[a..=z].to_vec();
                    p.first = a as u32;
                    p.cut = if a > 0 { m7_scene::format::cut::FIRST } else { 0 } | if z + 1 < all.len() { m7_scene::format::cut::LAST } else { 0 };
                }
            }
            let (bn, tn) = world::cut_numbers(whole, b, m);
            let mut look = crate::scenery_view::Look::of(whole, &cut, bn, tn);
            look.low_skip = low_skip(&road, &cut);
            look.arrows = arrows(&road, &rects, &cut);
            let (g, gw) = world::tile_boxes(&f, b);
            cut.grid.far = world::mask_dense(&whole.grid.far, g);
            cut.cover.far = world::mask_dense(&whole.cover.far, g);
            cut.water = world::mask_dense(&whole.water, gw);
            let bb = f.bbox(b);
            let parked: Vec<crate::parking::Parked> = pass.iter().filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m).cloned().collect();
            let terrain = Arc::new(SceneTerrain::new(&cut));
            let r = RoadScene { scene: cut, terrain, path: PathBuf::new(), modified: None };
            crate::parking::preset(&r, parked);
            look.roads = r.scene.world.roads.iter().map(|p| (p.id, p.first, p.s0, p.s1)).collect();
            let look = Arc::new(look);
            let sh = crate::scenery_view::with_look(Some(look.clone()), || road_view::with_low(low, || road_view::shared(&r.terrain, &r.scene)));
            (r, sh, look)
        };
        // (the pieces of level-15 cell `kc`, from every square meeting it)
        let out_of = |r: &RoadScene, sh: &road_view::Shared, kc: Cell| -> world_bake::CellOut {
            road_view::with_low(low, || {
                let bb = f.bbox(kc);
                let mut o = world_bake::CellOut::default();
                for k in (bb[2] / CHUNK).floor() as i32..=(bb[3] / CHUNK).floor() as i32 {
                    for i in (bb[0] / CHUNK).floor() as i32..=(bb[1] / CHUNK).floor() as i32 {
                        if let Some(co) = world_bake::chunk_pieces(r, sh, (i, k), &f, face).remove(&(kc.i, kc.j)) {
                            o.merge(co);
                        }
                    }
                }
                o
            })
        };
        let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
        let sum = |kc: Cell, o: world_bake::CellOut| world_bake::cell_object(&f, kc, kind, o).map_or(0, |(m, _)| MeshObject::checksum(&m.to_bytes()));
        let sh_whole = road_view::with_low(low, || road_view::shared(&road.terrain, &road.scene));
        let mut ready: BTreeMap<(Cell, String), (RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>)> = BTreeMap::new();
        for kc in pieces {
            let b = kc.parent(BRICK_LEVEL);
            let a = out_of(&road, &sh_whole, kc);
            let mut line = format!("{}:", kc.token());
            for v in &variants {
                let (r, sh, look) = ready.entry((b, v.clone())).or_insert_with(|| made(b, v));
                let o = crate::scenery_view::with_look(Some(look.clone()), || out_of(r, sh, kc));
                let (la, ca, ga) = a.sizes();
                let (lb, cb, gb) = o.sizes();
                let mut d: Vec<String> = la.keys().chain(lb.keys()).collect::<BTreeSet<_>>().into_iter().filter(|l| la.get(l) != lb.get(l)).map(|l| format!("layer {l} {}/{}", la.get(l).unwrap_or(&0), lb.get(l).unwrap_or(&0))).collect();
                if ca != cb {
                    d.push(format!("calls {ca:?}/{cb:?}"));
                }
                if ga != gb {
                    d.push(format!("grid tris {ga}/{gb}"));
                }
                // (where the triangles of the first layer that differs lie, in one and not the other)
                if let Some(l) = la.keys().chain(lb.keys()).find(|l| la.get(l) != lb.get(l)) {
                    let (ta, tb) = (a.tris(*l), o.tris(*l));
                    let key = |t: &[[f32; 3]; 3]| t.map(|p| p.map(|x| (x * 100.0).round() as i64));
                    let (ka, kb): (BTreeSet<_>, BTreeSet<_>) = (ta.iter().map(key).collect(), tb.iter().map(key).collect());
                    for (name, from, other) in [("only in the area's", &ta, &kb), ("only in the brick's", &tb, &ka)] {
                        let only: Vec<&[[f32; 3]; 3]> = from.iter().filter(|t| !other.contains(&key(t))).collect();
                        if let Some(c) = (!only.is_empty()).then(|| only.iter().fold([0.0f64; 3], |s, t| [s[0] + t[0][0] as f64, s[1] + t[0][1] as f64, s[2] + t[0][2] as f64]).map(|v| v / only.len() as f64)) {
                            let bx = only.iter().fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |b, t| [b[0].min(t[0][0]), b[1].max(t[0][0]), b[2].min(t[0][2]), b[3].max(t[0][2])]);
                            d.push(format!("layer {l}: {} triangles {name}, about x {:.1} y {:.1} z {:.1} (x {:.0}..{:.0}, z {:.0}..{:.0})", only.len(), c[0], c[1], c[2], bx[0], bx[1], bx[2], bx[3]));
                        }
                    }
                }
                let same = sum(kc, crate::scenery_view::with_look(Some(look.clone()), || out_of(r, sh, kc))) == sum(kc, out_of(&road, &sh_whole, kc));
                line.push_str(&format!(" | {v}: {} [{}]", if same { "equal" } else { "differs" }, d.join(", ")));
            }
            println!("WHYFAR {line}");
        }
    }

    /// The walls of the level-15 cells `$M7_DIAG_PIECES` in the whole area and in their
    /// brick (cut with `BRICK_MARGIN`): which wall's backfill, foot or ground differs on
    /// the segments the cell draws (a measurement, run by hand).
    #[test]
    #[ignore]
    fn why_walls_differ() {
        let (Some((road, _, f, _)), Ok(list)) = (area(), std::env::var("M7_DIAG_PIECES")) else {
            eprintln!("needs $M7_SCENES/world-tusa-cefalu.m7scene and $M7_DIAG_PIECES");
            return;
        };
        let whole = &road.scene;
        for kc in list.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| Cell::from_token(t).unwrap()) {
            let b = kc.parent(BRICK_LEVEL);
            let cut = world::cut_in(whole, b, "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN);
            let tb = SceneTerrain::new(&cut);
            let mine = |p: [f64; 2]| f.cell(p[0], p[1], CHUNK_LEVEL) == kc;
            let mut out = Vec::new();
            for (wi, w) in whole.walls.iter().enumerate() {
                if w.pts.len() < 2 || !(0..w.pts.len() - 1).any(|i| mine(w.pts[i])) {
                    continue;
                }
                let Some(wj) = cut.walls.iter().position(|x| x.pts == w.pts && x.kind == w.kind) else {
                    out.push(format!("wall {wi} (kind {}, {} points) not in the brick", w.kind, w.pts.len()));
                    continue;
                };
                let (ba, bb) = (road.terrain.backfill(wi), tb.backfill(wj));
                let mut d = Vec::new();
                if ba.is_some() != bb.is_some() {
                    d.push(format!("backfill {}/{}", ba.is_some(), bb.is_some()));
                }
                for i in (0..w.pts.len() - 1).filter(|&i| mine(w.pts[i])) {
                    if let (Some(x), Some(y)) = (ba, bb) {
                        if x.quads(i) != y.quads(i) {
                            d.push(format!("seg {i}: strip {}/{} quads", x.quads(i).len(), y.quads(i).len()));
                        }
                        if x.segs[i] != y.segs[i] {
                            d.push(format!("seg {i}: side, held {:?}/{:?}", x.segs[i], y.segs[i]));
                        }
                    }
                    let (fa, fb) = (crate::scenery_view::wall_bottom(&road.terrain, w, i), crate::scenery_view::wall_bottom(&tb, w, i));
                    if fa != fb {
                        d.push(format!("seg {i}: foot {fa:?}/{fb:?}"));
                    }
                    let m = [0.5 * (w.pts[i][0] + w.pts[i + 1][0]), 0.5 * (w.pts[i][1] + w.pts[i + 1][1])];
                    let (ga, gb) = (road.terrain.ground_at(m[0], m[1]), tb.ground_at(m[0], m[1]));
                    if ga != gb {
                        d.push(format!("seg {i}: ground {ga:.3}/{gb:.3}"));
                    }
                }
                if !d.is_empty() {
                    d.truncate(6);
                    out.push(format!("wall {wi} (kind {}, {} points, {:.0} m long): {}", w.kind, w.pts.len(), w.pts.windows(2).map(|p| dist2(p[0], p[1])).sum::<f64>(), d.join("; ")));
                }
            }
            // (the ground set's triangles each square of the cell keeps, by part: whole/brick)
            let bb = f.bbox(kc);
            for k in (bb[2] / CHUNK).floor() as i32..=(bb[3] / CHUNK).floor() as i32 {
                for i in (bb[0] / CHUNK).floor() as i32..=(bb[1] / CHUNK).floor() as i32 {
                    let parts = |t: &SceneTerrain| {
                        let mut m: BTreeMap<String, usize> = BTreeMap::new();
                        if let Some(g) = t.ground_chunk((i, k)) {
                            for tri in g.tris().iter().filter(|x| x.own && mine([(tri_mid(x.p))[0], tri_mid(x.p)[1]])) {
                                *m.entry(format!("{:?}", tri.part).split(['(', ' ', '{']).next().unwrap().to_string()).or_default() += 1;
                            }
                        }
                        m
                    };
                    let (pa, pb) = (parts(&road.terrain), parts(&tb));
                    if pa != pb {
                        out.push(format!("ground set of square ({i}, {k}) in the cell: {pa:?} / {pb:?}"));
                    }
                }
            }
            println!("WHYWALL {}: {}", kc.token(), if out.is_empty() { "no wall differs".into() } else { out.join(" | ") });
        }
        fn tri_mid(p: [[f64; 3]; 3]) -> [f64; 2] {
            [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][2] + p[1][2] + p[2][2]) / 3.0]
        }
        fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
            (a[0] - b[0]).hypot(a[1] - b[1])
        }
    }

    /// The middle of each level-15 cell `$M7_DIAG_PIECES` in the area's frame (x, z), for
    /// a picture of it (`7m --at X,Z,...`).
    #[test]
    #[ignore]
    fn where_pieces_are() {
        let (Some((_, _, f, _)), Ok(list)) = (area(), std::env::var("M7_DIAG_PIECES")) else {
            return;
        };
        for kc in list.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| Cell::from_token(t).unwrap()) {
            let b = f.bbox(kc);
            println!("WHERE {} {:.1},{:.1} ({:.0} x {:.0} m)", kc.token(), 0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3]), b[1] - b[0], b[3] - b[2]);
        }
    }

    fn copy_dir(from: &Path, to: &Path) {
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let t = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                std::fs::create_dir_all(&t).unwrap();
                copy_dir(&e.path(), &t);
            } else {
                std::fs::copy(e.path(), &t).unwrap();
            }
        }
    }

    /// A tree moved by a metre changes only the bricks within the margin of it (in both
    /// places), nothing coarse; and baked into the folder of the bake before, the seams
    /// with the bricks it does not make are checked.
    #[test]
    fn an_edit_changes_only_the_bricks_round_it() {
        let Some((road, heights, f, _)) = area() else {
            eprintln!("world-tusa-cefalu.m7scene and .heights not in $M7_SCENES: skipped");
            return;
        };
        let a = scratch("edit-a");
        bake_road(&road, &heights, &f, &a, None).unwrap();
        let mut scene = road.scene.clone();
        let k = scene.trees.len() / 2;
        let was = scene.trees[k].p;
        scene.trees[k].p[0] += 1.0;
        let now = scene.trees[k].p;
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let edited = RoadScene { scene, terrain, path: PathBuf::new(), modified: None };
        // (rebaked over the bake before, as an edit is published: a copy of it)
        let b = scratch("edit-b");
        std::fs::create_dir_all(&b).unwrap();
        copy_dir(&a, &b);
        bake_road(&edited, &heights, &f, &b, None).unwrap();
        let (ra, rb) = (rows(&a), rows(&b));
        let changed: Vec<Cell> = ra.iter().filter(|(k, v)| rb.get(k) != Some(v)).map(|(k, _)| Cell::from_id(k.0).unwrap()).collect();
        assert!(!changed.is_empty(), "the edit changed nothing");
        for c in &changed {
            assert_eq!(c.level, BRICK_LEVEL, "a coarse cell changed: {}", c.token());
            // (within the margin of the tree, or of a parked vehicle placed again round it)
            let near = |p: [f32; 3]| world::near_cell(&f, *c, p[0] as f64, p[2] as f64, BRICK_MARGIN + PARK_REACH);
            if !(near(was) || near(now)) {
                let (oa, ob) = (Bricks::open_uncached(&a).unwrap(), Bricks::open_uncached(&b).unwrap());
                let (xa, xb) = (oa.object(BKind::Brick, *c).unwrap().unwrap(), ob.object(BKind::Brick, *c).unwrap().unwrap());
                let tags: Vec<String> = xa.sections.iter().zip(&xb.sections).filter(|(p, q)| p != q).map(|(p, _)| String::from_utf8_lossy(&p.0).into_owned()).collect();
                let why = match (Scene::from_bytes(xa.get(SCEN).unwrap()), Scene::from_bytes(xb.get(SCEN).unwrap())) {
                    (Ok(p), Ok(q)) => what_differs(&p, &q),
                    _ => String::new(),
                };
                panic!("brick {} changed, beyond the margin of the tree: sections {tags:?} ({why})", c.token());
            }
        }
        // The edit baked as a section over the bake before: with every changed brick, its
        // seams agree; without one of them beside another, that seam differs and the bake
        // names it.
        let s = changed.clone();
        bake_road(&edited, &heights, &f, &a, Some(&s)).unwrap();
        let c = scratch("edit-c");
        bake_road(&road, &heights, &f, &c, None).unwrap();
        if let Some(&x) = changed.iter().find(|x| x.neighbours().into_iter().flatten().any(|n| changed.contains(&n))) {
            let part: Vec<Cell> = changed.iter().copied().filter(|&y| y != x).collect();
            let e = bake_road(&edited, &heights, &f, &c, Some(&part)).unwrap_err();
            assert!(e.contains(&x.token()), "{e}");
        }
        let _ = std::fs::remove_dir_all(&c);
        let _ = (std::fs::remove_dir_all(&a), std::fs::remove_dir_all(&b));
    }
}
