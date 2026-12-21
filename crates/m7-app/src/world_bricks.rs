//! The world scene's bricks, format v11 (docs/superpowers/specs/2026-12-20-scene-bricks-v11.md):
//! written from a baked world area (`7m --bake-world FILE --world-format v11`), read by the
//! game, which builds the pictures from them with the chunk builder the real-road scenes use.
//!
//! - **Bricks (level 11, `BRICK_LEVEL`)**: per cell, in the map's set (`osm/11`, kind
//!   `brick`) the cell's cut of the scene (`world::cut_in`, `BRICK_MARGIN` beyond it)
//!   without its ground's heights and without the area's coarse grids, with the carving of
//!   its 2 m ground (zero runs, `bricks::carve_runs`), its parked vehicles and the look of its
//!   pictures (`scenery_view::Look`); in the heights' set (`open/11`, kind `heights`) its 2 m
//!   ground as measured. The cut's frame is the bake's: the level-5 cell's, its origin at
//!   the cell's centre (`geo::Tangent::cells`); a folder holds one frame (`bake_road`
//!   refuses another).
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
//! `world_store`) and `world_view` ask through `of`.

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
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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
/// measured beside it, `FILE.heights`, written by `m7-bake --world AREA --world-format v11`) as bricks into
/// `out/v11/`. A folder that holds bricks already takes these beside them: every seam with
/// a brick there that this bake does not make is checked first (`seams`), and the bake
/// stops, naming the neighbours to rebake, if they differ; then the objects, the lists
/// (this bake's rows win) and the index.
pub fn bake(file: &str, out: &str) -> Result<String, String> {
    let (road, f, _) = world_bake::load_area(Path::new(file))?;
    let hfile = Path::new(file).with_extension("heights");
    let heights = Scene::load(&hfile).map_err(|e| format!("{}: {e} (bake the area again with m7-bake --world AREA --world-format v11: it writes the ground as measured beside it)", hfile.display()))?;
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
    // (the bricks' frame is the level-5 cell's, from its centre: an area of format v10,
    // in a frame of its own, is baked again for them)
    {
        if !world_bake::in_cell_frame(&f) {
            return Err("the area is baked in a frame of its own (format v10): bake it again with m7-bake --world AREA --world-format v11".into());
        }
    }
    let published = if is_bricks(&root) { Some(Bricks::open_uncached(&root)?) } else { None };
    // (one frame per level-5 cell: a folder in another frame is not added to)
    if let Some(p) = &published {
        let bits = |g: &S2Frame| [g.p0, g.ex, g.ez].map(|v| v.map(f64::to_bits));
        if bits(&p.frame) != bits(&f) {
            let cell = |g: &S2Frame| g.cell(0.0, 0.0, m7_scene::geo::FRAME_LEVEL).token();
            return Err(format!(
                "{}: its bricks are in the frame of level-5 cell {}, this area in level-5 cell {}'s{}: bake it into another folder, or bake the folder's areas again with this baker",
                root.display(),
                cell(&p.frame),
                cell(&f),
                if cell(&p.frame) == cell(&f) { " (a frame of an older bake)" } else { "" }
            ));
        }
    }
    // (the area by its name, a region bake of it under the area's: `format::AreaRec`; a
    // whole area's scene written before the record, by its own name)
    let (area, region) = match &whole.world.area {
        Some(a) => (a.name.as_str(), a.region),
        None => (whole.name.as_str(), None),
    };
    // A region bake makes the bricks its data covers whole, each with the margins it
    // stores; a brick it reaches in part is left as published (or to the whole area's
    // bake, where none is).
    let mut partly = (0usize, 0usize);
    if let Some(r) = region {
        let g = road.terrain.grid();
        let data = [r[0].max(g.x0), r[1].min(g.x_max()), r[2].max(g.z0), r[3].min(g.z_max())];
        let reach = BRICK_MARGIN.max(BRICK_GROUND_MARGIN);
        cells.retain(|&c| {
            let b = world::grow(f.bbox(c), reach);
            let inside = b[0] >= data[0] && b[1] <= data[1] && b[2] >= data[2] && b[3] <= data[3];
            if !inside {
                partly.0 += 1;
                if !published.as_ref().is_some_and(|p| p.rows.contains_key(&(c.id(), BKind::Brick)) && p.rows.contains_key(&(c.id(), BKind::Heights))) {
                    partly.1 += 1;
                }
            }
            inside
        });
    }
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
                    // (the lattices on their own blocks: a brick's bytes do not name its area's
                    // grid)
                    let mut cut = world::cut_in(whole, c, "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN);
                    cut.grid.fine = world::rebased(&cut.grid.fine);
                    cut.cover.cells = world::rebased(&cut.cover.cells);
                    let mes = world::rebased(&world::cut_ground_in(&heights.grid.fine, &f, c, BRICK_GROUND_MARGIN));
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
    // (a coarse cell another area's bake made already is joined: each area's part kept,
    // this area's replaced, `coarse_object`)
    let own = [g.x0, g.x_max(), g.z0, g.z_max()];
    let had = |kind: BKind, c: Cell| -> Result<Option<Arc<Object>>, String> { published.as_ref().map_or(Ok(None), |p| p.coarse(kind, c)) };
    for &c in &mids {
        let b = world::grow(f.bbox(c), COARSE_MARGIN);
        let (fc, fm) = bricks::split_dense(&whole.grid.far, &heights.grid.far, b, bricks::cm)?;
        let water = Crop::of(&whole.water, b, |v| lake_q(v, &whole.waters));
        let mine = vec![(*FCRV, fc.to_bytes(false)), (*CFAR, Crop::of(&whole.cover.far, b, bricks::whole).to_bytes(false)), (*WATR, water.to_bytes(false))];
        objects.push(coarse_object(BKind::Coarse, c, had(BKind::Coarse, c)?.as_deref(), area, own, region, mine)?);
        objects.push(coarse_object(BKind::CoarseHeights, c, had(BKind::CoarseHeights, c)?.as_deref(), area, own, region, vec![(*FHGT, fm.to_bytes(true))])?);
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
        let mine = vec![(*PCRV, pc.to_bytes(false)), (*HEAD, head_of(whole, &f, c).to_bytes())];
        objects.push(coarse_object(BKind::Coarse, c, had(BKind::Coarse, c)?.as_deref(), area, own, region, mine)?);
        objects.push(coarse_object(BKind::CoarseHeights, c, had(BKind::CoarseHeights, c)?.as_deref(), area, own, region, vec![(*PHGT, pm.to_bytes(true))])?);
    }
    // A whole area's bake takes its part out of the published coarse cells it no longer
    // reaches: the other areas' parts joined again, a cell of its part alone dropped.
    let mut gone: HashSet<(u64, BKind)> = HashSet::new();
    let mut stale = (0usize, 0usize);
    if let (Some(p), None, None) = (&published, region, section) {
        let ours: HashSet<(u64, BKind)> = objects.iter().map(|o| (o.cell.id(), o.kind)).collect();
        let mut keys: Vec<(u64, BKind)> = p.rows.keys().filter(|k| matches!(k.1, BKind::Coarse | BKind::CoarseHeights) && !ours.contains(k)).copied().collect();
        keys.sort();
        for (id, kind) in keys {
            let Some(c) = Cell::from_id(id) else { continue };
            let Some(o) = p.object(kind, c)? else { continue };
            match without_area(&o, area)? {
                None => {}
                Some(None) => {
                    gone.insert((id, kind));
                    stale.1 += 1;
                }
                Some(Some(n)) => {
                    objects.push(n);
                    stale.0 += 1;
                }
            }
        }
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
    for (id, _) in &gone {
        lists.entry(Cell::from_id(*id).unwrap().parent(bricks::LIST_LEVEL)).or_default();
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
        let mut new = old.merge(l);
        new.rows.retain(|r| !gone.contains(&(r.id, r.kind)));
        write(&root, &rel, &new.to_bytes())?;
        held.push(*c);
    }
    write(&root, bricks::INDEX, &bricks::index_bytes(&held))?;
    Ok(format!(
        "{} bricks, {} coarse cells at level 11, {} at level 9 in {:.1} s (bricks {:.1} s){}{}\n{}\n{}\n{said}",
        cells.len(),
        mids.len(),
        fars.len(),
        t0.elapsed().as_secs_f64(),
        t_bricks,
        if region.is_some() {
            format!("\nthe region: {} bricks it reaches in part left as published{}", partly.0, if partly.1 > 0 { format!(" ({} of them not published: the whole area's bake makes them)", partly.1) } else { String::new() })
        } else {
            String::new()
        },
        if stale.0 + stale.1 > 0 { format!("\ncoarse cells the area no longer reaches: its part taken out of {}, {} dropped", stale.0, stale.1) } else { String::new() },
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
    // (the waters are numbered where the coarse cells' water cells are read)
    cut.waters = Vec::new();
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
    // (node for node, by position: another area's bake starts its lattice elsewhere on the
    // same nodes)
    let (a, b) = (ground, &cut.grid.fine);
    let (di, dk) = ((a.x0 - b.x0) / a.cell, (a.z0 - b.z0) / a.cell);
    if a.cell != b.cell || di.fract() != 0.0 || dk.fract() != 0.0 {
        out.extend([[a.x0, a.z0], [a.x_max(), a.z_max()], [b.x0, b.z0], [b.x_max(), b.z_max()]]);
    } else {
        let (di, dk) = (di as i64, dk as i64);
        let at_b = |i: usize, k: usize| {
            let (j, l) = (i as i64 + di, k as i64 + dk);
            (j >= 0 && l >= 0 && (j as usize) < b.nx && (l as usize) < b.nz && b.present(j as usize, l as usize)).then(|| b.get(j as usize, l as usize))
        };
        for (ti, tk) in a.tiles() {
            let (is, ks) = a.tile_nodes(ti, tk);
            for (i, k) in ks.flat_map(|k| is.clone().map(move |i| (i, k))) {
                let va = a.present(i, k).then(|| a.get(i, k));
                let differs = match (va, at_b(i, k)) {
                    (Some(x), Some(y)) => (x - y).abs() > 0.005,
                    (None, None) => false,
                    _ => true,
                };
                if differs {
                    out.push(a.pos(i, k));
                }
            }
        }
        // (the nodes only the cut holds)
        for (ti, tk) in b.tiles() {
            let (is, ks) = b.tile_nodes(ti, tk);
            for (j, l) in ks.flat_map(|k| is.clone().map(move |i| (i, k))) {
                let (i, k) = (j as i64 - di, l as i64 - dk);
                let held = i >= 0 && k >= 0 && (i as usize) < a.nx && (k as usize) < a.nz && a.present(i as usize, k as usize);
                if b.present(j, l) && !held {
                    out.push(b.pos(j, l));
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
    // (the waters are numbered where the coarse cells' water cells are read)
    h.waters = Vec::new();
    // (its area's start among the places, as a joined header lists every area's)
    h.places.push(m7_scene::format::Place { name: whole.title.clone(), kind: "start".into(), s: 0.0, p: [whole.start[0], whole.start[1]], start: Some(whole.start) });
    h
}

/// The level-9 headers of the areas in a cell (`heads`, in the order of the areas' names)
/// joined: the fine ground's and the land cover's geometry spanning all the areas' (their
/// nodes on the same places of the frame), the credits and the places of all (each area's
/// start among them, kind "start", named by its title: `head_of`), the sea's level the
/// highest of theirs (an inland area has none, `format::NO_SEA`), the first's frame and
/// start. Built from the areas' own headers each time, so an area baked again leaves
/// nothing of its older header.
fn join_heads(heads: &[Scene]) -> Result<Scene, String> {
    let span = |a: &Lattice, b: &Lattice| -> Result<Lattice, String> {
        if a.nx < 2 || a.nz < 2 {
            return Ok(geometry_of(b));
        }
        if b.nx < 2 || b.nz < 2 {
            return Ok(geometry_of(a));
        }
        let whole = |v: f64| (v / a.cell).fract() == 0.0;
        if a.cell.to_bits() != b.cell.to_bits() || !whole(b.x0 - a.x0) || !whole(b.z0 - a.z0) {
            return Err("two areas' ground whose nodes do not meet".into());
        }
        let (x0, z0) = (a.x0.min(b.x0), a.z0.min(b.z0));
        let (x1, z1) = (a.x_max().max(b.x_max()), a.z_max().max(b.z_max()));
        Ok(Lattice::new(x0, z0, a.cell, ((x1 - x0) / a.cell).round() as usize + 1, ((z1 - z0) / a.cell).round() as usize + 1, a.tile))
    };
    let (first, rest) = heads.split_first().ok_or("a level-9 cell without a header")?;
    let mut h = first.clone();
    for o in rest {
        h.grid.fine = span(&h.grid.fine, &o.grid.fine)?;
        h.cover.cells = span(&h.cover.cells, &o.cover.cells)?;
        h.sea_level = h.sea_level.max(o.sea_level);
        for a in &o.attribution {
            if !h.attribution.contains(a) {
                h.attribution.push(a.clone());
            }
        }
        for p in &o.places {
            if !h.places.iter().any(|q| q.name == p.name && q.p == p.p) {
                h.places.push(p.clone());
            }
        }
    }
    Ok(h)
}

/// The section of an area's sources listing the areas in a coarse object (`bricks::Source`).
const SRCS: &[u8; 4] = b"SRCS";

/// A coarse object of cell `c`: this bake's sections (`mine`, of `area`, an area known by
/// its name, whose fine ground is `own`) and the other areas' parts of the object published
/// there (`had`), this area's part replaced and the sections joined from all the parts: the
/// grids by `bricks::join_areas`, the header by `join_heads`. A bake of a region of the area
/// (its box `region`) replaces the area's part inside that box alone and keeps the rest of
/// it, its header and its box (`bricks::overlay`). An area whose ground overlaps another's
/// is refused: a place's ground is one area's. An object of one area holds its sections
/// once (its part names the area alone).
fn coarse_object(kind: BKind, c: Cell, had: Option<&Object>, area: &str, own: [f64; 4], region: Option<[f64; 4]>, mine: Vec<([u8; 4], Vec<u8>)>) -> Result<Object, String> {
    let diff = |tag: &[u8; 4]| tag == FHGT || tag == PHGT;
    let mut parts = match had {
        None => Vec::new(),
        Some(o) => parts_of(o)?,
    };
    let overlaps = |a: &[f64; 4], b: &[f64; 4]| a[0] < b[1] && b[0] < a[1] && a[2] < b[3] && b[2] < a[3];
    if let Some(p) = parts.iter().find(|p| p.area != area && overlaps(&p.own, &own)) {
        return Err(format!("the ground of area {area} overlaps area {}'s (coarse cell {}): bake the two as one area, or one as a region of the other", p.area, c.token()));
    }
    let tags: Vec<[u8; 4]> = mine.iter().map(|s| s.0).collect();
    let part = match (region, parts.iter().position(|p| p.area == area)) {
        (Some(r), Some(i)) => {
            let old = parts.remove(i);
            let mut sections = Vec::new();
            for (tag, b) in &mine {
                let was = part_section(&old, tag, c)?;
                let bytes = if tag == HEAD { was.to_vec() } else { bricks::overlay(&Crop::from_bytes(was)?, &Crop::from_bytes(b)?, r)?.to_bytes(diff(tag)) };
                sections.push((*tag, bytes));
            }
            bricks::Source { area: area.into(), own: old.own, sections }
        }
        _ => {
            parts.retain(|p| p.area != area);
            bricks::Source { area: area.into(), own, sections: mine }
        }
    };
    parts.push(part);
    joined_object(kind, c, parts, &tags)
}

/// The areas' parts of a coarse object (`bricks::Source`), each with its sections.
fn parts_of(o: &Object) -> Result<Vec<bricks::Source>, String> {
    let b = o.get(SRCS).ok_or(format!("coarse cell {}: no list of its areas (a folder of an older baker: bake its areas again)", o.cell.token()))?;
    let mut l = bricks::Source::list_of(b)?;
    if let [one] = l.as_mut_slice() {
        if one.sections.is_empty() {
            one.sections = o.sections.iter().filter(|s| &s.0 != SRCS).cloned().collect();
        }
    }
    Ok(l)
}

fn part_section<'a>(p: &'a bricks::Source, tag: &[u8; 4], c: Cell) -> Result<&'a [u8], String> {
    p.sections.iter().find(|s| &s.0 == tag).map(|s| s.1.as_slice()).ok_or(format!("coarse cell {}: area {} without its {}", c.token(), p.area, String::from_utf8_lossy(tag)))
}

/// A coarse object of cell `c` from its areas' `parts` (at least one): the sections `tags`
/// joined from all the parts (the grids by `bricks::join_areas`, the header by
/// `join_heads`), or one area's sections as they are.
fn joined_object(kind: BKind, c: Cell, mut parts: Vec<bricks::Source>, tags: &[[u8; 4]]) -> Result<Object, String> {
    let diff = |tag: &[u8; 4]| tag == FHGT || tag == PHGT;
    parts.sort_by(|a, b| a.area.cmp(&b.area));
    let mut o = Object::new(kind, c);
    if let [one] = parts.as_slice() {
        o.sections = one.sections.clone();
        o.put(SRCS, bricks::Source::list_bytes(&[bricks::Source { sections: Vec::new(), ..one.clone() }]));
        return Ok(o);
    }
    for tag in tags {
        let bytes = if tag == HEAD {
            join_heads(&parts.iter().map(|p| part_section(p, tag, c).and_then(Scene::from_bytes)).collect::<Result<Vec<_>, _>>()?)?.to_bytes()
        } else {
            let crops = parts.iter().map(|p| part_section(p, tag, c).and_then(Crop::from_bytes)).collect::<Result<Vec<_>, _>>()?;
            let joined = bricks::join_areas(&parts.iter().zip(&crops).map(|(p, c)| (p.own, c)).collect::<Vec<_>>())?;
            joined.to_bytes(diff(tag))
        };
        o.put(tag, bytes);
    }
    o.put(SRCS, bricks::Source::list_bytes(&parts));
    Ok(o)
}

/// The coarse object `o` with `area`'s part taken out, the other areas' parts joined again:
/// `None` when it holds no part of `area` (left as it is), `Some(None)` when that part was
/// its last (the cell goes).
fn without_area(o: &Object, area: &str) -> Result<Option<Option<Object>>, String> {
    let mut parts = parts_of(o)?;
    let n = parts.len();
    parts.retain(|p| p.area != area);
    if parts.len() == n {
        return Ok(None);
    }
    if parts.is_empty() {
        return Ok(Some(None));
    }
    let tags: Vec<[u8; 4]> = parts[0].sections.iter().map(|s| s.0).collect();
    Ok(Some(Some(joined_object(o.kind, o.cell, parts, &tags)?)))
}

/// A water cell as the coarse cells keep it, the same whichever area's list of waters
/// numbered it (`id`, 0 or 1 + its index in `waters`): 0 dry, else its lake's level, the
/// bits of the f32 the drawing and the shore band use, plus one (never 0 or `NONE_Q`, which
/// are NaNs' bits).
fn lake_q(id: f32, waters: &[m7_scene::format::Water]) -> i32 {
    if id.is_nan() {
        bricks::NONE_Q
    } else if id < 1.0 {
        0
    } else {
        waters.get(id as usize - 1).map_or(0, |w| (w.level as f32).to_bits().wrapping_add(1) as i32)
    }
}

/// The lake's level of a water cell kept by `lake_q` (none when dry or missing).
fn lake_level(q: i32) -> Option<f32> {
    (q != 0 && q != bricks::NONE_Q).then(|| f32::from_bits((q as u32).wrapping_sub(1)))
}

/// Water cells kept by `lake_q` put together and numbered as a scene numbers them: its
/// list of waters, one per level, lowest first, and the cells 0 (dry, or held by no cell:
/// between two areas' windows) or 1 + a water's index.
fn lakes_numbered(crops: &[Crop]) -> Result<Option<(Vec<m7_scene::format::Water>, Dense)>, String> {
    let mut qs: Vec<i32> = crops.iter().flat_map(|c| c.v.iter().copied()).filter(|&q| lake_level(q).is_some()).collect();
    qs.sort_by(|a, b| lake_level(*a).unwrap().total_cmp(&lake_level(*b).unwrap()));
    qs.dedup();
    let waters = qs.iter().map(|&q| lake_level(q).unwrap() as f64).map(|level| m7_scene::format::Water { name: format!("water at {level:.2} m"), level }).collect();
    let id = |q: i32| qs.iter().position(|&w| w == q).map_or(0.0, |n| (n + 1) as f32);
    Ok(bricks::put_together(crops, id)?.map(|mut d| {
        for v in d.h.iter_mut().filter(|v| v.is_nan()) {
            *v = 0.0;
        }
        (waters, d)
    }))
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

/// The coarse grids round a box (`Bricks::coarse_grids`).
#[derive(Default)]
struct Coarse {
    far: Dense,
    cover: Dense,
    water: Dense,
    waters: Vec<m7_scene::format::Water>,
}

/// How many coarse objects a run keeps (estimate: the level-11 cells the middle view
/// reaches round the car and the level-9 cells of the far view, both sets, with room).
const COARSE_HELD: usize = 96;

/// How many felt tiles' pictures a run keeps, by geometry (estimate: the felt tiles whose
/// pictures are drawn round the car, about 3 by 3, at both geometries while the setting
/// changes, with room; each is asked for once per level-15 cell).
const CHUNKS_HELD: usize = 32;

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
    // (node for node where both hold the ground: two areas' lattices start at other
    // places of the same nodes, `world::GRID_ANCHOR`)
    let (la, lb) = (&pa.ground, &pb.ground);
    let (di, dk) = ((la.x0 - lb.x0) / la.cell, (la.z0 - lb.z0) / la.cell);
    if la.cell.to_bits() != lb.cell.to_bits() || di.fract() != 0.0 || dk.fract() != 0.0 {
        return Some(format!("the ground's nodes lie elsewhere (a lattice from ({}, {}) every {} m against ({}, {}) every {} m)", la.x0, la.z0, la.cell, lb.x0, lb.z0, lb.cell));
    }
    let (di, dk) = (di as i64, dk as i64);
    for (ti, tk) in la.tiles() {
        let (is, ks) = la.tile_nodes(ti, tk);
        for (i, k) in ks.flat_map(|k| is.clone().map(move |i| (i, k))) {
            let (j, l) = (i as i64 + di, k as i64 + dk);
            if j < 0 || l < 0 || j >= lb.nx as i64 || l >= lb.nz as i64 {
                continue;
            }
            let (j, l) = (j as usize, l as usize);
            if la.present(i, k) && lb.present(j, l) && la.get(i, k).to_bits() != lb.get(j, l).to_bits() {
                let p = la.pos(i, k);
                return Some(format!("ground at ({:.0}, {:.0}): {} m against {} m", p[0], p[1], la.get(i, k), lb.get(j, l)));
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
    coarse: Mutex<Vec<((u64, BKind), Arc<Object>)>>,
    full: Mutex<Vec<(Cell, Arc<Full>)>>,
    drawn: Mutex<Vec<(Cell, bool, Arc<OnceLock<Result<Arc<Drawn>, String>>>)>>,
    chunks: Mutex<Vec<((Cell, bool), Arc<OnceLock<Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String>>>)>>,
}

static OPEN: Mutex<Vec<Arc<Bricks>>> = Mutex::new(Vec::new());

/// The folders found not to hold bricks this run (`of`): the answer is kept for the whole
/// run, so a folder that becomes one of bricks while the game runs (a bake into it) is
/// seen as one at the next start.
static NOT_BRICKS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The folder of bricks at `root` (opened once per run), or None when `root` is not one
/// (a `v10` folder: found once per run).
pub fn of(root: &Path) -> Option<Result<Arc<Bricks>, String>> {
    if let Some(b) = OPEN.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|b| b.root == root) {
        return Some(Ok(b.clone()));
    }
    if NOT_BRICKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|r| r == root) {
        return None;
    }
    if is_bricks(root) {
        Some(open(root))
    } else {
        NOT_BRICKS.lock().unwrap_or_else(|e| e.into_inner()).push(root.to_path_buf());
        None
    }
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
        let b = Bricks { root: root.to_path_buf(), rows, frame, face: first.face, head, coarse: Mutex::new(Vec::new()), full: Mutex::new(Vec::new()), drawn: Mutex::new(Vec::new()), chunks: Mutex::new(Vec::new()) };
        Ok(b)
    }

    /// The object of `kind` of `c`, if listed (read and checked against its row).
    pub fn object(&self, kind: BKind, c: Cell) -> Result<Option<Object>, String> {
        read_listed(&self.root, &self.rows, kind, c)
    }

    fn coarse(&self, kind: BKind, c: Cell) -> Result<Option<Arc<Object>>, String> {
        let key = (c.id(), kind);
        if let Some((_, o)) = self.coarse.lock().unwrap().iter().find(|(k, _)| *k == key) {
            return Ok(Some(o.clone()));
        }
        let Some(o) = self.object(kind, c)? else { return Ok(None) };
        let o = Arc::new(o);
        let mut held = self.coarse.lock().unwrap();
        held.retain(|(k, _)| *k != key);
        held.push((key, o.clone()));
        if held.len() > COARSE_HELD {
            held.remove(0);
        }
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
        // (stored on its present tiles: laid back in the areas' ground its level-9 cell's
        // header gives, which decides where the near ground is drawn, `road_view::near_extent`)
        let head = self.head_of_cell(b)?;
        scene.grid.fine = world::placed(&ground, &head.grid.fine).unwrap_or(ground);
        if let Some(c) = world::placed(&scene.cover.cells, &head.cover.cells) {
            scene.cover.cells = c;
        }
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

    /// The far field, its land cover and the water cells with their list of waters round box
    /// `b` (the level-11 cells meeting it put together, `bricks::put_together`: in the area's
    /// grids' geometry, zero elsewhere; the waters numbered by `lakes_numbered`); none where
    /// no level-11 cell meets it (a far view beyond the area's far field).
    fn coarse_grids(&self, b: [f64; 4]) -> Result<Option<Coarse>, String> {
        let (mut far, mut cover, mut water) = (Vec::new(), Vec::new(), Vec::new());
        for c in self.frame.cells_in(b, MID_LEVEL, 1000.0) {
            let (Some(osm), Some(open)) = (self.coarse(BKind::Coarse, c)?, self.coarse(BKind::CoarseHeights, c)?) else { continue };
            let sec = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("coarse cell {}: no {}", c.token(), String::from_utf8_lossy(t))).and_then(Crop::from_bytes);
            let (fc, fm) = (sec(&osm, FCRV)?, sec(&open, FHGT)?);
            far.push(fc.zip(&fm, |c, m| if c == bricks::NONE_Q || m == bricks::NONE_Q { c } else { c.wrapping_add(m) })?);
            cover.push(sec(&osm, CFAR)?);
            water.push(sec(&osm, WATR)?);
        }
        Ok(match (bricks::put_together(&far, bricks::from_cm)?, bricks::put_together(&cover, bricks::from_whole)?, lakes_numbered(&water)?) {
            (Some(far), Some(cover), Some((waters, water))) => Some(Coarse { far, cover, water, waters }),
            _ => None,
        })
    }

    /// The panorama round box `b` (the level-9 cells meeting it).
    fn panorama(&self, b: [f64; 4]) -> Result<Dense, String> {
        let mut all = Vec::new();
        for c in self.frame.cells_in(b, FAR_LEVEL, 4000.0) {
            let (Some(osm), Some(open)) = (self.coarse(BKind::Coarse, c)?, self.coarse(BKind::CoarseHeights, c)?) else { continue };
            let sec = |o: &Object, t: &[u8; 4]| o.get(t).ok_or(format!("coarse cell {}: no {}", c.token(), String::from_utf8_lossy(t))).and_then(Crop::from_bytes);
            all.push(sec(&osm, PCRV)?.zip(&sec(&open, PHGT)?, |c, m| if c == bricks::NONE_Q || m == bricks::NONE_Q { c } else { c.wrapping_add(m) })?);
        }
        Ok(bricks::put_together(&all, bricks::from_dm)?.unwrap_or_default())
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
        let k = self.coarse_grids(world::grow(gw, 3.0 * 16.0))?.ok_or("no coarse cell round a brick")?;
        scene.grid.far = world::mask_dense(&k.far, g);
        scene.cover.far = world::mask_dense(&k.cover, g);
        scene.water = world::mask_dense(&k.water, gw);
        scene.waters = k.waters;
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
    /// The last `CHUNKS_HELD` built are kept.
    pub fn chunks(&self, c: Cell, low: bool) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
        let slot = {
            let mut held = self.chunks.lock().unwrap();
            match held.iter().find(|(k, _)| *k == (c, low)) {
                Some((_, s)) => s.clone(),
                None => {
                    let s: Arc<OnceLock<_>> = Arc::default();
                    held.push(((c, low), s.clone()));
                    if held.len() > CHUNKS_HELD {
                        held.remove(0);
                    }
                    s
                }
            }
        };
        slot.get_or_init(|| self.build_chunks(c, low).map(Arc::new)).clone()
    }

    pub fn build_chunks(&self, c: Cell, low: bool) -> Result<BTreeMap<(u32, u32), MeshObject>, String> {
        let t = std::time::Instant::now();
        let d = self.drawn(c.parent(BRICK_LEVEL), low)?;
        let t1 = t.elapsed().as_secs_f64();
        let out = crate::meshes::with_origin(world_bake::build_origin(&self.frame, c), || crate::scenery_view::with_look(Some(d.look.clone()), || d.pictures(&self.frame, self.face, c, low)));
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
            let k = self.coarse_grids(world::grow(gw, 3.0 * 16.0))?.ok_or("no coarse cell round a brick")?;
            scene.grid.far = world::mask_dense(&k.far, g);
            scene.cover.far = world::mask_dense(&k.cover, g);
            scene.water = world::mask_dense(&k.water, gw);
            scene.waters = k.waters;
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

    /// The header of the level-9 cell holding `c` (of the area that baked it: its fine
    /// ground's geometry tells that area's ground from beyond), or the folder's first.
    fn head_of_cell(&self, c: Cell) -> Result<Scene, String> {
        let nine = if c.level > FAR_LEVEL { c.parent(FAR_LEVEL) } else { c };
        match self.coarse(BKind::Coarse, nine)? {
            Some(o) => Scene::from_bytes(o.get(HEAD).ok_or(format!("level-9 cell {} without its header", nine.token()))?),
            None => Ok(self.head.clone()),
        }
    }

    /// A coarse scene of distant cell `c` round box `b` for the distant views: its header,
    /// the far field, its cover, the water and the panorama there.
    fn coarse_road(&self, c: Cell, b: [f64; 4]) -> Result<RoadScene, String> {
        let mut scene = self.head_of_cell(c)?;
        // (beyond the far field: the panorama alone)
        let k = self.coarse_grids(b)?.unwrap_or_default();
        scene.grid.far = k.far;
        scene.cover.far = k.cover;
        scene.water = k.water;
        scene.waters = k.waters;
        scene.panorama = self.panorama(b)?;
        let terrain = Arc::new(SceneTerrain::new(&scene));
        Ok(RoadScene { scene, terrain, path: PathBuf::new(), modified: None })
    }

    /// The middle (level 11) or far (level 9) view of `c`, built from the coarse cells as
    /// the bake builds them from the whole area (`world_bake::distant_object`): its ground
    /// from the 16 m far field and the panorama, its children listed by identity.
    pub fn distant(&self, c: Cell) -> Result<MeshObject, String> {
        let (kind, cell, patch, kid) = if c.level == MID_LEVEL { (Kind::Mid, MID_CELL, CHUNK_LEVEL, TILE_LEVEL) } else { (Kind::Far, FAR_CELL, MID_LEVEL, MID_LEVEL) };
        let road = self.coarse_road(c, world::grow(self.frame.bbox(c), 3.0 * cell))?;
        let land = world_bake::Land { road: &road, cell, gaps: true };
        let lakes = (kind == Kind::Far).then(|| world_bake::lakes_from(&road, world_bake::build_origin(&self.frame, c)));
        let kids = c.children(kid - c.level).map(|k| self.identity(k)).collect();
        Ok(world_bake::distant_object(&land, &self.frame, c, kind, patch, lakes.as_ref(), kids))
    }

    /// The level-11 cells of the folder's bricks (where its areas' ground is).
    pub fn brick_cells(&self) -> std::collections::HashSet<u64> {
        self.rows.keys().filter(|k| k.1 == BKind::Brick).map(|k| k.0).collect()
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
        // (where the sky's sun and stars are seen from: the start's latitude and longitude)
        d.origin_latlon = m7_scene::s2cell::latlon_of_xyz(self.frame.xyz(start[0], start[1]));
        let dc = self.frame.cell(start[0], start[1], world_bake::DIR_LEVEL);
        let ids: HashMap<Cell, u64> = self.far_cells().into_iter().collect();
        d.world.tile = Some(m7_scene::format::TileRec { face: dc.face, level: dc.level, i: dc.i, j: dc.j, area: String::new(), margin: 0.0, bake: 0 });
        d.world.kids = dc.children(FAR_LEVEL - dc.level).map(|k| ids.get(&k).copied().unwrap_or(0)).collect();
        d
    }
}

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

/// The level-15 pictures of brick `c` drawn from `road` (a brick's scene, or the whole
/// area), as the bake draws them: every square chunk meeting the brick, the pieces of the
/// brick's own cells merged row by row, skirts added.
#[cfg(test)]
pub(crate) fn brick_pictures(road: &RoadScene, sh: &road_view::Shared, f: &S2Frame, face: u8, c: Cell, low: bool) -> BTreeMap<(u32, u32), MeshObject> {
    let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
    // (from the brick's corner, as the bricks build them: `world_bake::build_origin`)
    crate::meshes::with_origin(world_bake::build_origin(f, c), || road_view::with_low(low, || {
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
    }))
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
    // (the grids on the nodes that hold data alone: a brick's grids are in their own
    // windows, a v10 tile's in its area's grid's geometry)
    let trimmed = |d: &Dense| -> Dense {
        let has = |i: usize, k: usize| d.h[k * d.nx + i] != 0.0 && !d.h[k * d.nx + i].is_nan();
        let is: Vec<usize> = (0..d.nx).filter(|&i| (0..d.nz).any(|k| has(i, k))).collect();
        let ks: Vec<usize> = (0..d.nz).filter(|&k| (0..d.nx).any(|i| has(i, k))).collect();
        let (Some(&i0), Some(&i1), Some(&k0), Some(&k1)) = (is.first(), is.last(), ks.first(), ks.last()) else { return Dense::default() };
        let (nx, nz) = (i1 - i0 + 1, k1 - k0 + 1);
        let h = (0..nx * nz).map(|j| d.h[(k0 + j / nx) * d.nx + i0 + j % nx]).map(|v| if v.is_nan() { 0.0 } else { v }).collect();
        Dense { x0: d.x0 + i0 as f64 * d.cell, z0: d.z0 + k0 as f64 * d.cell, cell: d.cell, nx, nz, h }
    };
    s.grid.fine = world::rebased(&s.grid.fine);
    s.cover.cells = world::rebased(&s.cover.cells);
    s.grid.far = trimmed(&s.grid.far);
    s.cover.far = trimmed(&s.cover.far);
    // (the water cells by their lake's level: a brick's scene numbers its waters itself)
    let by_level = |d: &Dense, w: &[m7_scene::format::Water]| Dense { h: d.h.iter().map(|&v| lake_level(lake_q(v, w)).unwrap_or(if v.is_nan() { f32::NAN } else { 0.0 })).collect(), ..d.clone() };
    s.water = trimmed(&by_level(&s.water, &s.waters));
    s.waters = Vec::new();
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
#[path = "world_bricks_diag.rs"]
mod diag;

#[cfg(test)]
mod tests {
    use super::*;

    /// The coast road baked in the world frame with its ground as measured, if at hand
    /// (`$M7_SCENES/world-tusa-cefalu.m7scene` and `.heights`).
    pub(super) fn area() -> Option<(RoadScene, Scene, S2Frame, u8)> {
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

    /// Ground of the made-up areas below, the same function of the frame's (x, z) in every
    /// area [m].
    fn made_up_height(x: f64, z: f64) -> f64 {
        120.0 + 0.004 * x + 0.003 * z + 3.0 * (x / 97.0).sin() * (z / 131.0).cos()
    }

    /// A made-up world area of `size` metres square round `at` in the frame of `t` (a
    /// level-5 cell's), laid out as `m7-bake --world --world-format v11` lays one out (grids from whole
    /// multiples of `world::GRID_ANCHOR`): ground, far field, cover, panorama, with `trees`
    /// one every 500 m of the frame, and a road along the line through `road.0` in
    /// direction `road.1`, `road.2` metres either side of it at most (a sample every 2 m
    /// of the line, where the area holds it). With
    /// its ground as measured (the same: nothing carved).
    fn made_up_area(t: m7_scene::geo::Tangent, at: [f64; 2], size: f64, trees: bool, road: ([f64; 2], [f64; 2], f64)) -> (RoadScene, Scene, S2Frame) {
        made_up_area_moved(t, at, size, trees, road, [0.0, 0.0])
    }

    /// `made_up_area` with its ground's shape moved by `by` [m] (the same ground at another
    /// place of the frame).
    fn made_up_area_moved(t: m7_scene::geo::Tangent, at: [f64; 2], size: f64, trees: bool, road: ([f64; 2], [f64; 2], f64), by: [f64; 2]) -> (RoadScene, Scene, S2Frame) {
        let made_up_height = |x: f64, z: f64| made_up_height(x - by[0], z - by[1]);
        use m7_scene::format::{CoverGrid, FrameRec, Grid, Road, RoadKind, RoadSample, RoughSpec, Tree, WorldExt};
        let f = S2Frame::of(&t);
        let a = world::GRID_ANCHOR;
        let (x0, z0) = (((at[0] - size / 2.0) / a).floor() * a, ((at[1] - size / 2.0) / a).floor() * a);
        // (whole anchors, at least `size / 2` beyond `at` on every side)
        let size = size + a;
        let hf = |x: f64, z: f64| made_up_height(x, z) as f32;
        let dense = |cell: f64, off: f64, v: &dyn Fn(f64, f64) -> f32| {
            let n = (size / cell) as usize + 1;
            Dense { x0: x0 + off, z0: z0 + off, cell, nx: n, nz: n, h: (0..n * n).map(|k| v(x0 + off + (k % n) as f64 * cell, z0 + off + (k / n) as f64 * cell)).collect() }
        };
        let n = (size / 2.0) as usize + 1;
        let mut grid = Grid::dense(x0, z0, 2.0, n, n, dense(2.0, 0.0, &hf).h);
        grid.far = dense(16.0, 0.0, &hf);
        let n4 = (size / 4.0) as usize;
        let mut cover = CoverGrid::dense(x0, z0, 4.0, n4, n4, vec![3; n4 * n4]);
        cover.far = dense(32.0, 16.0, &|_, _| 3.0);
        let pa = 60.0;
        let (px, pz) = (((x0 - 2000.0) / pa).floor() * pa, ((z0 - 2000.0) / pa).floor() * pa);
        let pn = ((size + 4000.0) / pa) as usize + 2;
        let panorama = Dense { x0: px, z0: pz, cell: pa, nx: pn, nz: pn, h: (0..pn * pn).map(|k| hf(px + (k % pn) as f64 * pa, pz + (k / pn) as f64 * pa)).collect() };
        let mut tr = Vec::new();
        if trees {
            let (i0, i1) = (((x0 + 8.0) / 500.0).ceil() as i64, ((x0 + size - 8.0) / 500.0).floor() as i64);
            let (k0, k1) = (((z0 + 8.0) / 500.0).ceil() as i64, ((z0 + size - 8.0) / 500.0).floor() as i64);
            for k in k0..=k1 {
                for i in i0..=i1 {
                    let (x, z) = (i as f64 * 500.0, k as f64 * 500.0);
                    tr.push(Tree { p: [x as f32, hf(x, z), z as f32], height: 8.0, kind: 0 });
                }
            }
        }
        let (o, d, reach) = road;
        let inside = |p: [f64; 2]| p[0] > x0 + 20.0 && p[0] < x0 + size - 20.0 && p[1] > z0 + 20.0 && p[1] < z0 + size - 20.0;
        let samples: Vec<RoadSample> = (-20_000..20_000)
            .map(|k| (k, [o[0] + 2.0 * k as f64 * d[0], o[1] + 2.0 * k as f64 * d[1]]))
            .filter(|(k, p)| inside(*p) && 2.0 * (*k as f64).abs() <= reach)
            .map(|(k, p)| RoadSample { s: 40_000.0 + 2.0 * k as f64, p, n: [-d[1], d[0]], y: made_up_height(p[0], p[1]), dy: 0.0, hw: [3.5, 3.5], verge: 0.5, crown: 0.0, slope: 0.0, median: 0.0, flags: 0, kerb: [1.5, 1.5], surf: 0 })
            .collect();
        let scene = Scene {
            // (an area is known by its name in the coarse cells it shares; the titles alike)
            name: format!("made-up at {:.0}, {:.0}", at[0], at[1]),
            title: "made-up".into(),
            attribution: Vec::new(),
            notes: Vec::new(),
            drawing: m7_scene::format::DRAWING_TOWN,
            zone: 33,
            origin_utm: [0.0, 0.0],
            origin_latlon: [t.lat0, t.lon0],
            start: [at[0], at[1], 0.0],
            sea_level: m7_scene::format::NO_SEA,
            waters: Vec::new(),
            water: Dense::default(),
            grid,
            cover,
            roads: vec![Road { name: "made-up road".into(), kind: RoadKind::Main, osm: Vec::new(), lanes: 2, oneway: false, samples }],
            rails: Vec::new(),
            barriers: Vec::new(),
            railway: Vec::new(),
            minor: Vec::new(),
            trees: tr,
            structures: Vec::new(),
            patches: Vec::new(),
            islands: Vec::new(),
            paint: Vec::new(),
            buildings: Vec::new(),
            walls: Vec::new(),
            props: Vec::new(),
            scenery: Vec::new(),
            bridge_groups: Vec::new(),
            places: Vec::new(),
            panorama,
            rough: RoughSpec::default(),
            world: WorldExt { frame: Some(FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez }), ..Default::default() },
        };
        let scene = Scene::from_bytes(&scene.to_bytes()).unwrap();
        let mut heights = world::bare_scene(&scene, "made-up.heights");
        heights.grid = scene.grid.clone();
        heights.panorama = scene.panorama.clone();
        let heights = Scene::from_bytes(&heights.to_bytes()).unwrap();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        (RoadScene { scene, terrain, path: PathBuf::new(), modified: None }, heights, f)
    }

    /// A road with its kerbed pavements drawn about 136 km from the frame's centre (the
    /// pictures measured from their corner, `meshes::with_origin`) lands where the same road
    /// does at the centre, vertex for vertex within half a millimetre, and on its felt
    /// ground as closely: drawn in the world's f32 numbers it would be off by up to 4 mm.
    #[test]
    fn drawn_far_from_the_frame_centre_as_at_it() {
        let t = m7_scene::geo::Tangent::cells(37.98, 14.23);
        // (moved by whole 250 m squares, 256 m blocks and 60 m panorama cells)
        let by = [96_000.0, 96_000.0];
        let near = [1000.0, 700.0];
        let far = [near[0] + by[0], near[1] + by[1]];
        let built = |q: [f64; 2], moved: [f64; 2]| {
            let (road, _, _) = made_up_area_moved(t, q, 1024.0, false, (q, [1.0, 0.0], 1e6), moved);
            let key = ((q[0] / CHUNK).floor() as i32, (q[1] / CHUNK).floor() as i32);
            let o = [key.0 as f64 * CHUNK, key.1 as f64 * CHUNK];
            crate::meshes::with_origin(o, || {
                let sh = road_view::shared(&road.terrain, &road.scene);
                let (x0, z0) = (o[0], o[1]);
                let tiles = road_view::chunk_tiles(&road, &sh, key, road_view::Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]));
                let mut by_layer: BTreeMap<u8, Vec<[f64; 3]>> = BTreeMap::new();
                for ((_, _, layer), b) in tiles.into_layers() {
                    by_layer.entry(layer).or_default().extend(b.pos.iter().map(|p| [p[0] as f64 + o[0] - moved[0], p[1] as f64, p[2] as f64 + o[1] - moved[1]]));
                }
                // (how far the drawn road surface is off the felt one, near the road's line)
                let mut off = 0.0f64;
                for ps in by_layer.values() {
                    for p in ps.iter().filter(|p| (p[2] - (q[1] - moved[1])).abs() < 3.0) {
                        let (x, z) = (p[0] + moved[0], p[2] + moved[1]);
                        off = off.max((p[1] - road.terrain.height_at(x, z)).abs());
                    }
                }
                (by_layer, off)
            })
        };
        let (a, off_a) = built(near, [0.0, 0.0]);
        let (b, off_b) = built(far, by);
        assert!(off_b <= off_a + 5e-4, "drawn road surface off the felt one by {off_b} m far from the centre, {off_a} m at it");
        let mut compared = 0;
        for (layer, pa) in &a {
            let Some(pb) = b.get(layer) else { panic!("layer {layer} drawn at the centre only") };
            assert_eq!(pa.len(), pb.len(), "layer {layer}: {} vertices at the centre, {} far from it", pa.len(), pb.len());
            let worst = pa.iter().zip(pb).map(|(p, q)| (p[0] - q[0]).abs().max((p[2] - q[2]).abs())).fold(0.0, f64::max);
            assert!(worst < 5e-4, "layer {layer}: a vertex {:.2} mm from the centre's", worst * 1000.0);
            compared += pa.len();
        }
        assert!(compared > 1000, "{compared} vertices");
    }

    /// `area` with lakes and a sea: `waters`, and the squares [x0, x1, z0, z1] each (its
    /// number, 1 + its index) covers in the water cells (on the panorama's nodes).
    fn with_lakes(area: &RoadScene, waters: Vec<m7_scene::format::Water>, squares: &[(usize, [f64; 4])], sea: f64) -> RoadScene {
        let mut scene = area.scene.clone();
        let p = &scene.panorama;
        let mut water = Dense { h: vec![0.0; p.nx * p.nz], ..p.clone() };
        for k in 0..p.nz {
            for i in 0..p.nx {
                let (x, z) = (p.x0 + i as f64 * p.cell, p.z0 + k as f64 * p.cell);
                if let Some((id, _)) = squares.iter().find(|(_, b)| world::inside(b, x, z)) {
                    water.h[k * p.nx + i] = *id as f32;
                }
            }
        }
        scene.water = water;
        scene.waters = waters;
        scene.sea_level = sea;
        let scene = Scene::from_bytes(&scene.to_bytes()).unwrap();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        RoadScene { scene, terrain, path: PathBuf::new(), modified: None }
    }

    /// `r` as a region bake of `of`'s area, its box `region` [x0, x1, z0, z1]
    /// (`format::AreaRec`).
    fn as_region_of(r: &RoadScene, of: &RoadScene, region: [f64; 4]) -> RoadScene {
        let mut scene = r.scene.clone();
        scene.world.area = Some(m7_scene::format::AreaRec { name: of.scene.name.clone(), region: Some(region) });
        let scene = Scene::from_bytes(&scene.to_bytes()).unwrap();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        RoadScene { scene, terrain, path: PathBuf::new(), modified: None }
    }

    /// Two places under one level-9 cell, far from their level-5 cell's centre, whose ground
    /// lies in bricks of its own (as `two_areas_share_the_frame_and_draw_in_place`).
    fn two_places() -> (m7_scene::geo::Tangent, [f64; 2], [f64; 2]) {
        let ta = m7_scene::geo::Tangent::cells(37.98, 14.23);
        let qa = ta.latlon_to_local(37.98, 14.23);
        let f0 = S2Frame::of(&ta);
        let bricks_round = |q: [f64; 2]| -> std::collections::HashSet<Cell> { (-5..=5).flat_map(|i| (-5..=5).map(move |k| (i, k))).map(|(i, k)| f0.cell(q[0] + 200.0 * i as f64, q[1] + 200.0 * k as f64, BRICK_LEVEL)).collect() };
        let qb = [6144.0, 9216.0]
            .into_iter()
            .flat_map(|r| [[r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]])
            .map(|d| [qa[0] + d[0], qa[1] + d[1]])
            .find(|q| f0.cell(q[0], q[1], FAR_LEVEL) == f0.cell(qa[0], qa[1], FAR_LEVEL) && bricks_round(*q).is_disjoint(&bricks_round(qa)))
            .expect("a place beside the first under its level-9 cell, in other bricks");
        (ta, qa, qb)
    }

    /// Two areas with lakes, numbered each in its own list, whose coarse cells meet: baked
    /// in either order the folder holds the same bytes; each lake has its own level in the
    /// felt tiles and the far views on both sides (and its surface in the far view, in
    /// place far from the frame's centre); the joined header's sea is the coastal area's.
    /// Baked again with a lake raised, its ground beyond moved up and its start moved, the
    /// area's lake, panorama and start are the new ones where it is nearest, the other
    /// area's as they were.
    #[test]
    fn two_areas_lakes_join_in_either_order_and_rebake_in_place() {
        use m7_scene::format::{Water, NO_SEA};
        let (ta, qa, qb) = two_places();
        let f = S2Frame::of(&ta);
        let l = (qb[0] - qa[0]).hypot(qb[1] - qa[1]);
        let d = [(qb[0] - qa[0]) / l, (qb[1] - qa[1]) / l];
        let (a0, ha, _) = made_up_area(ta, qa, 1536.0, false, (qa, d, 1e6));
        let (b0, hb, _) = made_up_area(ta, qb, 1536.0, false, (qa, d, 1e6));
        // (each lake beside its area's fine ground, inside a felt tile's water margin; the
        // same number 1 is another level in the other area)
        let beyond = |r: &RoadScene| {
            let g = r.terrain.grid();
            let x = g.x_max() + 120.0;
            [x, x + 300.0, 0.5 * (g.z0 + g.z_max()) - 150.0, 0.5 * (g.z0 + g.z_max()) + 150.0]
        };
        let (sa, sb) = (beyond(&a0), beyond(&b0));
        let w = |name: &str, level: f64| Water { name: name.into(), level };
        let a = with_lakes(&a0, vec![w("a lake", 150.0)], &[(1, sa)], 0.0);
        let b = with_lakes(&b0, vec![w("a pond", 90.0), w("b lake", 200.0)], &[(2, sb)], NO_SEA);
        let (r1, r2) = (scratch("lakes-ab"), scratch("lakes-ba"));
        bake_road(&a, &ha, &f, &r1, None).unwrap();
        bake_road(&b, &hb, &f, &r1, None).unwrap();
        bake_road(&b, &hb, &f, &r2, None).unwrap();
        bake_road(&a, &ha, &f, &r2, None).unwrap();
        assert_eq!(rows(&r1), rows(&r2), "baked in the other order: other objects");
        let shared = f.cell(qa[0], qa[1], FAR_LEVEL);
        let bricks = Bricks::open_uncached(&r1).unwrap();
        let centre = |s: [f64; 4]| [0.5 * (s[0] + s[1]), 0.5 * (s[2] + s[3])];
        let (xa, xb) = ([a0.terrain.grid().x_max(), qa[1]], [b0.terrain.grid().x_max(), qb[1]]);
        let level_at = |br: &Bricks, q: [f64; 2]| {
            // (the far view's scene there, and the felt tile at the fine ground's edge beside it)
            let far = br.coarse_road(shared, world::grow([q[0], q[0], q[1], q[1]], 2000.0)).unwrap();
            let x = if (q[0] - xa[0]).hypot(q[1] - xa[1]) < (q[0] - xb[0]).hypot(q[1] - xb[1]) { xa[0] } else { xb[0] };
            let edge = f.cell(x - 50.0, q[1], TILE_LEVEL);
            let tile = SceneTerrain::new(&br.tile_scene(edge).unwrap());
            (far.terrain.water_at(q[0], q[1]), tile.water_at(q[0], q[1]))
        };
        let (ca, cb) = (centre(sa), centre(sb));
        assert_eq!(level_at(&bricks, ca), (Some(150.0), Some(150.0)), "the first area's lake");
        assert_eq!(level_at(&bricks, cb), (Some(200.0), Some(200.0)), "the second area's lake");
        assert_eq!(bricks.head_of_cell(shared).unwrap().sea_level, 0.0, "the coastal area's sea");
        // (the far view draws each lake where it is, at its level)
        let lakes = |br: &Bricks, s: [f64; 4]| -> Vec<[f64; 3]> {
            let mut out = Vec::new();
            for c in [f.cell(centre(s)[0], centre(s)[1], FAR_LEVEL)] {
                let o = br.distant(c).unwrap();
                for p in o.parts.iter().filter(|p| p.group == world_bake::LAKE_GROUP) {
                    out.extend(p.pos.iter().map(|v| [v[0] as f64 + o.reference[0], v[1] as f64, v[2] as f64 + o.reference[2]]));
                }
            }
            out
        };
        for (s, level) in [(sa, 150.0), (sb, 200.0)] {
            let near: Vec<[f64; 3]> = lakes(&bricks, s).into_iter().filter(|v| (v[1] - level).abs() < 0.01).collect();
            assert!(!near.is_empty(), "no lake at {level} m in the far view");
            let out = near.iter().filter(|v| !world::inside(&world::grow(s, 61.0), v[0], v[2])).count();
            assert_eq!(out, 0, "the lake at {level} m drawn beyond its square: {out} of {} corners", near.len());
        }
        // Rebaked: the first area's lake raised, its panorama up 5 m, its start moved.
        let mut moved = a.scene.clone();
        moved.waters[0].level = 155.0;
        for v in moved.panorama.h.iter_mut() {
            *v += 5.0;
        }
        moved.start = [qa[0] + 100.0, qa[1], 0.0];
        let moved = Scene::from_bytes(&moved.to_bytes()).unwrap();
        let mut hm = ha.clone();
        hm.panorama = moved.panorama.clone();
        let terrain = Arc::new(SceneTerrain::new(&moved));
        let a2 = RoadScene { scene: moved, terrain, path: PathBuf::new(), modified: None };
        let pano_at = |br: &Bricks, q: [f64; 2]| br.panorama(world::grow([q[0], q[0], q[1], q[1]], 500.0)).unwrap().sample(q[0] + 31.0, q[1] - 17.0);
        let (pa, pb) = (pano_at(&bricks, qa), pano_at(&bricks, qb));
        bake_road(&a2, &hm, &f, &r1, None).unwrap();
        let after = Bricks::open_uncached(&r1).unwrap();
        assert_eq!(level_at(&after, ca), (Some(155.0), Some(155.0)), "the first area's lake baked again");
        assert_eq!(level_at(&after, cb), (Some(200.0), Some(200.0)), "the second area's lake");
        assert!((pano_at(&after, qa) - pa - 5.0).abs() < 0.11, "the first area's panorama {} m, before {pa} m", pano_at(&after, qa));
        assert_eq!(pano_at(&after, qb), pb, "the second area's panorama");
        let starts: Vec<[f64; 2]> = after.head_of_cell(shared).unwrap().places.iter().filter(|p| p.kind == "start").map(|p| p.p).collect();
        assert_eq!(starts.len(), 2, "{starts:?}");
        assert!(starts.contains(&[qa[0] + 100.0, qa[1]]) && !starts.contains(&qa) && starts.contains(&qb), "{starts:?}");
        let _ = (std::fs::remove_dir_all(&r1), std::fs::remove_dir_all(&r2));
    }

    /// A region of an area baked into the folder holding the area changes the area's far
    /// field and panorama inside the region's box alone, keeps the area's header (no second
    /// start on the globe) and its one part; an area of another name whose ground overlaps
    /// it is refused, naming both.
    #[test]
    fn a_region_bake_changes_its_area_inside_the_region_alone() {
        let (ta, qa, _) = two_places();
        let f = S2Frame::of(&ta);
        let line = (qa, [1.0, 0.0], 1e6);
        let (a, ha, _) = made_up_area(ta, qa, 2048.0, false, line);
        // (the region: the same ground, its far field and panorama 5 m higher)
        let (r0, hr0, _) = made_up_area(ta, [qa[0] + 256.0, qa[1]], 1024.0, false, line);
        let raise = |d: &mut Dense| d.h.iter_mut().for_each(|v| *v += 5.0);
        let mut rs = r0.scene.clone();
        raise(&mut rs.grid.far);
        raise(&mut rs.panorama);
        let mut hr = hr0.clone();
        raise(&mut hr.grid.far);
        raise(&mut hr.panorama);
        let raised = RoadScene { terrain: Arc::new(SceneTerrain::new(&rs)), scene: rs, path: PathBuf::new(), modified: None };
        let g = raised.terrain.grid();
        let rb = [g.x0 + 128.0, g.x_max() - 128.0, g.z0 + 128.0, g.z_max() - 128.0];
        let region = as_region_of(&raised, &a, rb);
        let root = scratch("region");
        bake_road(&a, &ha, &f, &root, None).unwrap();
        let ga = a.terrain.grid();
        let (p_in, p_out, p_far) = ([0.5 * (rb[0] + rb[1]) + 5.3, qa[1] - 7.1], [ga.x0 + 100.0, qa[1] - 7.1], [ga.x_max() + 1500.0, qa[1] - 7.1]);
        let far_at = |br: &Bricks, q: [f64; 2]| br.coarse_grids(world::grow([q[0], q[0], q[1], q[1]], 100.0)).unwrap().unwrap().far.sample(q[0], q[1]);
        let pano_at = |br: &Bricks, q: [f64; 2]| br.panorama(world::grow([q[0], q[0], q[1], q[1]], 500.0)).unwrap().sample(q[0], q[1]);
        let nine = f.cell(qa[0], qa[1], FAR_LEVEL);
        let before = Bricks::open_uncached(&root).unwrap();
        let (fi, fo, pi, po, pf) = (far_at(&before, p_in), far_at(&before, p_out), pano_at(&before, p_in), pano_at(&before, p_out), pano_at(&before, p_far));
        let head = before.head_of_cell(nine).unwrap();
        bake_road(&region, &hr, &f, &root, None).unwrap();
        let after = Bricks::open_uncached(&root).unwrap();
        assert!((far_at(&after, p_in) - fi - 5.0).abs() < 0.011, "far field in the region {} m, before {fi} m", far_at(&after, p_in));
        assert!((pano_at(&after, p_in) - pi - 5.0).abs() < 0.11, "panorama in the region {} m, before {pi} m", pano_at(&after, p_in));
        assert_eq!((far_at(&after, p_out), pano_at(&after, p_out), pano_at(&after, p_far)), (fo, po, pf), "outside the region: the area's as it was");
        assert_eq!(after.head_of_cell(nine).unwrap(), head, "the area's header kept");
        let o = after.coarse(BKind::Coarse, nine).unwrap().unwrap();
        let parts = bricks::Source::list_of(o.get(SRCS).unwrap()).unwrap();
        assert_eq!(parts.iter().map(|p| p.area.as_str()).collect::<Vec<_>>(), [a.scene.name.as_str()], "one part, the area's");
        // (another area over the first's ground: refused)
        let (o, ho, _) = made_up_area(ta, [qa[0] + 900.0, qa[1]], 1024.0, false, line);
        let e = bake_road(&o, &ho, &f, &root, None).unwrap_err();
        assert!(e.contains(&a.scene.name) && e.contains(&o.scene.name), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A region bake writes the bricks its data covers whole with their stored margins,
    /// both sets, and leaves every brick it reaches in part as published, byte for byte; into
    /// a folder without them it makes none of those and says so.
    #[test]
    fn a_region_bake_writes_the_bricks_it_covers_whole_alone() {
        let (ta, qa, _) = two_places();
        let f = S2Frame::of(&ta);
        let c = f.cell(qa[0], qa[1], BRICK_LEVEL);
        let bb = f.bbox(c);
        let mid = [0.5 * (bb[0] + bb[1]), 0.5 * (bb[2] + bb[3])];
        // (the area: the brick and 400 m round it; its road away from the change below)
        let size = (bb[1] - bb[0]).max(bb[3] - bb[2]) + 800.0;
        let line = ([mid[0], mid[1] + 1200.0], [1.0, 0.0], 1e6);
        let (a, ha, _) = made_up_area(ta, mid, size, true, line);
        // (the region: the same area within 500 m of the brick's middle, its map's ground 2 m
        // higher and its measured heights 1 m: both sets change)
        let raise = |l: &mut Lattice, by: f32| {
            for k in 0..l.nz {
                for i in 0..l.nx {
                    let p = l.pos(i, k);
                    if l.present(i, k) && (p[0] - mid[0]).hypot(p[1] - mid[1]) < 500.0 {
                        l.set(i, k, l.get(i, k) + by);
                    }
                }
            }
        };
        let mut rs = a.scene.clone();
        raise(&mut rs.grid.fine, 2.0);
        let mut hr = ha.clone();
        raise(&mut hr.grid.fine, 1.0);
        let raised = RoadScene { terrain: Arc::new(SceneTerrain::new(&rs)), scene: rs, path: PathBuf::new(), modified: None };
        let g = raised.terrain.grid();
        let region = as_region_of(&raised, &a, [g.x0, g.x_max(), g.z0, g.z_max()]);
        let all = brick_cells(&a, &f);
        assert!(all.len() > 1 && all.contains(&c), "{} bricks", all.len());
        let partly = all.len() - 1;
        let bricks_of = |r: &BTreeMap<(u64, BKind), u64>| -> BTreeMap<(u64, BKind), u64> { r.iter().filter(|(k, _)| matches!(k.1, BKind::Brick | BKind::Heights)).map(|(k, v)| (*k, *v)).collect() };
        // (a folder without the area: the brick covered whole alone)
        let fresh = scratch("region-fresh");
        let said = bake_road(&region, &hr, &f, &fresh, None).unwrap();
        assert!(said.contains(&format!("the region: {partly} bricks it reaches in part left as published ({partly} of them not published")), "{said}");
        assert_eq!(bricks_of(&rows(&fresh)).keys().copied().collect::<Vec<_>>(), [(c.id(), BKind::Brick), (c.id(), BKind::Heights)]);
        // (the area's folder: the brick covered whole made again, both sets; the rest as they were)
        let root = scratch("region-whole");
        bake_road(&a, &ha, &f, &root, None).unwrap();
        let before = bricks_of(&rows(&root));
        assert_eq!(before.len(), 2 * all.len());
        let said = bake_road(&region, &hr, &f, &root, None).unwrap();
        assert!(said.contains(&format!("the region: {partly} bricks it reaches in part left as published\n")), "{said}");
        let after = bricks_of(&rows(&root));
        assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
        for (k, sum) in &before {
            if k.0 == c.id() {
                assert_ne!(after[k], *sum, "the brick covered whole, {:?}: made again", k.1);
            } else {
                assert_eq!(after[k], *sum, "brick {} ({:?}), reached in part: as published", Cell::from_id(k.0).unwrap().token(), k.1);
            }
        }
        let _ = (std::fs::remove_dir_all(&fresh), std::fs::remove_dir_all(&root));
    }

    /// An area baked again smaller takes its part out of the coarse cells it no longer
    /// reaches: a cell the other area shares holds the other's part alone again (as the
    /// other baked alone), a cell of its own is dropped, and the other area's cells are as
    /// they were.
    #[test]
    fn an_area_baked_smaller_leaves_the_coarse_cells_beyond_its_reach() {
        let (ta, qa, qb) = two_places();
        let f = S2Frame::of(&ta);
        let l = (qb[0] - qa[0]).hypot(qb[1] - qa[1]);
        // (each area's road across it, square to the line between the two)
        let d = [(qa[1] - qb[1]) / l, (qb[0] - qa[0]) / l];
        let (a, ha, _) = made_up_area(ta, qa, 1536.0, false, (qa, d, 1e6));
        let (b, hb, _) = made_up_area(ta, qb, 1536.0, false, (qb, d, 1e6));
        let coarse = |r: BTreeMap<(u64, BKind), u64>| -> BTreeMap<(u64, BKind), u64> { r.into_iter().filter(|(k, _)| matches!(k.1, BKind::Coarse | BKind::CoarseHeights)).collect() };
        let (ra, ra2, rb, root) = (scratch("smaller-a"), scratch("smaller-a2"), scratch("smaller-b"), scratch("smaller-ab"));
        bake_road(&a, &ha, &f, &ra, None).unwrap();
        bake_road(&b, &hb, &f, &rb, None).unwrap();
        let (old_a, only_b) = (coarse(rows(&ra)), coarse(rows(&rb)));
        // (the area smaller: in the same bricks, so that no brick of its older bake is left
        // beside its new ones, and leaving coarse cells it shares with the other)
        let (a2, ha2, new_a) = [1280.0, 1024.0, 768.0, 512.0, 256.0]
            .into_iter()
            .find_map(|size| {
                let (a2, ha2, _) = made_up_area(ta, qa, size, false, (qa, d, 1e6));
                if brick_cells(&a2, &f) != brick_cells(&a, &f) {
                    return None;
                }
                let _ = std::fs::remove_dir_all(&ra2);
                bake_road(&a2, &ha2, &f, &ra2, None).unwrap();
                let new_a = coarse(rows(&ra2));
                old_a.keys().any(|k| !new_a.contains_key(k) && only_b.contains_key(k)).then_some((a2, ha2, new_a))
            })
            .expect("a smaller area in the same bricks leaving a coarse cell it shares");
        let left: Vec<_> = old_a.keys().filter(|k| !new_a.contains_key(k)).collect();
        let (shared, alone) = (left.iter().filter(|k| only_b.contains_key(k)).count(), left.iter().filter(|k| !only_b.contains_key(k)).count());
        eprintln!("the area {:.0} m across, then {:.0} m: it leaves {shared} coarse cells shared with the other, {alone} its own", a.terrain.grid().x_max() - a.terrain.grid().x0, a2.terrain.grid().x_max() - a2.terrain.grid().x0);
        // (the area alone in its folder, baked again smaller: its coarse cells as the smaller
        // area's alone, every cell it left dropped)
        let said = bake_road(&a2, &ha2, &f, &ra, None).unwrap();
        assert!(said.contains(&format!("its part taken out of 0, {} dropped", left.len())), "{said}");
        assert_eq!(coarse(rows(&ra)), new_a, "the area baked again smaller: its coarse cells as baked smaller afresh");
        bake_road(&a, &ha, &f, &root, None).unwrap();
        bake_road(&b, &hb, &f, &root, None).unwrap();
        let said = bake_road(&a2, &ha2, &f, &root, None).unwrap();
        assert!(said.contains(&format!("its part taken out of {shared}, {alone} dropped")), "{said}");
        let after = coarse(rows(&root));
        let br = Bricks::open_uncached(&root).unwrap();
        for (k, sum) in &after {
            let o = br.object(k.1, Cell::from_id(k.0).unwrap()).unwrap().unwrap();
            let names: Vec<String> = parts_of(&o).unwrap().into_iter().map(|p| p.area).collect();
            if !new_a.contains_key(k) {
                assert_eq!(only_b.get(k), Some(sum), "cell {} beyond the smaller area's reach: the other area's alone ({names:?})", Cell::from_id(k.0).unwrap().token());
            } else {
                assert!(names.contains(&a.scene.name), "{names:?}");
            }
        }
        for (k, sum) in &only_b {
            if !new_a.contains_key(k) {
                assert_eq!(after.get(k), Some(sum), "the other area's cell {} as it was", Cell::from_id(k.0).unwrap().token());
            }
        }
        for k in &left {
            assert!(only_b.contains_key(k) || !after.contains_key(k), "cell {} of the area alone: dropped", Cell::from_id(k.0).unwrap().token());
        }
        let _ = [ra, ra2, rb, root].iter().map(std::fs::remove_dir_all).count();
    }

    /// The bytes of the folders' objects: (coarse objects, all).
    fn folder_bytes(root: &Path) -> (u64, u64) {
        rows(root).into_iter().fold((0, 0), |(c, a), ((id, kind), sum)| {
            let n = std::fs::metadata(root.join(bricks::path(kind, Cell::from_id(id).unwrap(), sum))).unwrap().len();
            (c + if matches!(kind, BKind::Coarse | BKind::CoarseHeights) { n } else { 0 }, a + n)
        })
    }

    /// What the coarse cells two areas share cost: each area baked alone, and both into one
    /// folder (each area's part kept beside the joined grids).
    #[test]
    #[ignore = "a measurement: prints the cost of two areas' shared coarse cells"]
    fn shared_coarse_cells_cost() {
        let (ta, qa, qb) = two_places();
        let f = S2Frame::of(&ta);
        let l = (qb[0] - qa[0]).hypot(qb[1] - qa[1]);
        let d = [(qb[0] - qa[0]) / l, (qb[1] - qa[1]) / l];
        let (a, ha, _) = made_up_area(ta, qa, 1536.0, true, (qa, d, 1e6));
        let (b, hb, _) = made_up_area(ta, qb, 1536.0, true, (qa, d, 1e6));
        let (ra, rb, rab) = (scratch("cost-a"), scratch("cost-b"), scratch("cost-ab"));
        bake_road(&a, &ha, &f, &ra, None).unwrap();
        bake_road(&b, &hb, &f, &rb, None).unwrap();
        bake_road(&a, &ha, &f, &rab, None).unwrap();
        bake_road(&b, &hb, &f, &rab, None).unwrap();
        let ((ca, xa), (cb, xb), (cab, xab)) = (folder_bytes(&ra), folder_bytes(&rb), folder_bytes(&rab));
        let (rowa, rowb) = (rows(&ra), rows(&rb));
        let shared = rowa.keys().filter(|k| matches!(k.1, BKind::Coarse | BKind::CoarseHeights) && rowb.contains_key(k)).count();
        eprintln!(
            "coarse objects: A alone {ca} B, B alone {cb} B, both in one folder {cab} B ({:+} B, {:+.1} % of the coarse bytes); all objects: {xa} + {xb} = {} B alone, {xab} B together ({:+.2} %); {shared} coarse objects of both areas",
            cab as i64 - (ca + cb) as i64,
            100.0 * (cab as f64 / (ca + cb) as f64 - 1.0),
            xa + xb,
            100.0 * (xab as f64 / (xa + xb) as f64 - 1.0)
        );
        let _ = (std::fs::remove_dir_all(&ra), std::fs::remove_dir_all(&rb), std::fs::remove_dir_all(&rab));
    }

    /// An estimate of the coarse cells the coast road's bricks would share with Etna's (the
    /// level-9 cells of the panorama's reach round Etna's fine ground, the level-11 ones of the
    /// middle view's) and what the coast road's objects in them weigh.
    #[test]
    #[ignore = "a measurement: needs the coast road's bricks in $M7_SCENES/a (7m --bake-world ... --world-format v11)"]
    fn coast_road_and_etna_share() {
        use m7_scene::geo::{Tangent, FRAME_LEVEL};
        let root = Path::new(&std::env::var("M7_SCENES").unwrap()).join("a").join(bricks::FOLDER);
        let t = Tangent::cells(38.02, 14.137);
        let f = S2Frame::of(&t);
        let same = Cell::of_latlon(38.02, 14.137, FRAME_LEVEL) == Cell::of_latlon(37.70, 15.06, FRAME_LEVEL);
        let e = t.latlon_to_local(37.70, 15.06);
        // (Etna's fine ground: at most 9.1 km from its point, the spec's figure)
        let reach = |m: f64| [e[0] - 9_100.0 - m, e[0] + 9_100.0 + m, e[1] - 9_100.0 - m, e[1] + 9_100.0 + m];
        let mut etna: std::collections::HashSet<u64> = f.cells_in(reach(m7_scene::bake::panorama::PANO_REACH), FAR_LEVEL, 4000.0).iter().map(|c| c.id()).collect();
        etna.extend(f.cells_in(reach(MID_REACH), MID_LEVEL, 1000.0).iter().map(|c| c.id()));
        let (coast, all) = folder_bytes(&root);
        let mut n = 0;
        let mut bytes = 0;
        for ((id, kind), sum) in rows(&root) {
            if matches!(kind, BKind::Coarse | BKind::CoarseHeights) && etna.contains(&id) {
                n += 1;
                bytes += std::fs::metadata(root.join(bricks::path(kind, Cell::from_id(id).unwrap(), sum))).unwrap().len();
            }
        }
        let c = t.latlon_to_local(38.02, 14.137);
        eprintln!("Etna under the coast road's level-5 cell: {same}; Etna {:.1} km from the coast road's point; coarse objects shared: {n}, the coast road's {bytes} B of them ({:.2} % of its {all} B; its coarse objects {coast} B)", (e[0] - c[0]).hypot(e[1] - c[1]) / 1000.0, 100.0 * bytes as f64 / all as f64);
    }

    /// A coarse object's header baked again for one of its areas holds that area's new
    /// places, start and ground alone (none of its older header's), the other area's as
    /// they were: the same as the two headers joined afresh.
    #[test]
    fn an_area_baked_again_replaces_its_header_entries() {
        use m7_scene::format::Place;
        let (base, _, _) = made_up_area(m7_scene::geo::Tangent::cells(37.98, 14.23), [0.0, 0.0], 256.0, false, ([0.0, 0.0], [1.0, 0.0], 100.0));
        let head = |title: &str, start: [f64; 2], places: &[(&str, [f64; 2])], x0: f64, n: usize| {
            let mut s = world::bare_scene(&base.scene, "");
            s.title = title.into();
            s.start = [start[0], start[1], 0.0];
            s.grid.fine = Lattice::new(x0, 0.0, 2.0, n, n, 16);
            s.cover.cells = Lattice::new(x0, 0.0, 4.0, n / 2, n / 2, 16);
            s.places = places.iter().map(|(name, p)| Place { name: (*name).into(), kind: "village".into(), s: 0.0, p: *p, start: None }).collect();
            s.places.push(Place { name: title.into(), kind: "start".into(), s: 0.0, p: start, start: Some(s.start) });
            s
        };
        let c = Cell::of_latlon(37.98, 14.23, FAR_LEVEL);
        let obj = |h: &Scene, had: Option<&Object>| coarse_object(BKind::Coarse, c, had, &h.title, [h.grid.fine.x0, h.grid.fine.x_max(), 0.0, h.grid.fine.z_max()], None, vec![(*HEAD, h.to_bytes())]).unwrap();
        let a = head("a", [10.0, 10.0], &[("Old Town", [50.0, 50.0])], 0.0, 1025);
        let b = head("b", [9000.0, 10.0], &[("Other", [9050.0, 50.0])], 8192.0, 513);
        let ab = obj(&b, Some(&obj(&a, None)));
        assert_eq!(ab, obj(&a, Some(&obj(&b, None))), "the other order");
        // (the first area again: smaller, its start moved, its old place gone)
        let a2 = head("a", [20.0, 30.0], &[("New Town", [60.0, 60.0])], 512.0, 257);
        let again = obj(&a2, Some(&ab));
        assert_eq!(again, obj(&b, Some(&obj(&a2, None))), "baked again: as the two joined afresh");
        let h = Scene::from_bytes(again.get(HEAD).unwrap()).unwrap();
        let names: Vec<&str> = h.places.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"New Town") && names.contains(&"Other") && !names.contains(&"Old Town"), "{names:?}");
        assert_eq!(h.places.iter().filter(|p| p.kind == "start").count(), 2);
        assert_eq!((h.grid.fine.x0, h.grid.fine.x_max()), (512.0, 8192.0 + 1024.0), "the ground's span shrinks with the area");
    }

    /// The parked vehicles of a brick far from its frame's centre are in its pictures, in
    /// place, at both geometries (the cars' meshes drawn from the build origin as the rest).
    #[test]
    fn parked_vehicles_drawn_in_place_far_from_the_frame_centre() {
        let (ta, qa, _) = two_places();
        let (road, h, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let kind = crate::vehicles::VehicleKind::ALL[0];
        let c = [qa[0] + 40.0, qa[1] + 6.5];
        let y = made_up_height(c[0], c[1]);
        let rot = bevy::math::Quat::from_rotation_y(0.3);
        let car = crate::parking::Parked { kind, colour: 0, c, yaw: 0.3, pos: [c[0], y, c[1]], rot, area: crate::parking::Area::Street, road: 0 };
        crate::parking::preset(&road, vec![car.clone()]);
        let root = scratch("parked");
        bake_road(&road, &h, &f, &root, None).unwrap();
        let bricks = Bricks::open_uncached(&root).unwrap();
        let tile = f.cell(c[0], c[1], TILE_LEVEL);
        let vm = crate::parking::mesh(kind, 0);
        for (low, group, parts) in [(false, crate::stream::layer_group(crate::parking::LAYER_VEHICLES), vec![&vm.body]), (true, crate::stream::layer_group(crate::scenery_view::LAYER_BUILDINGS), vec![&vm.body, &vm.glass])] {
            let drawn: Vec<[f64; 3]> = bricks
                .build_chunks(tile, low)
                .unwrap()
                .values()
                .flat_map(|o| o.parts.iter().filter(|p| p.group == group).flat_map(|p| p.pos.iter().map(|v| [v[0] as f64 + o.reference[0], v[1] as f64, v[2] as f64 + o.reference[2]])).collect::<Vec<_>>())
                .collect();
            let want: Vec<[f64; 3]> = parts.iter().flat_map(|m| m.pos.iter()).map(|p| rot.as_dquat() * bevy::math::Vec3::from(*p).as_dvec3() + bevy::math::DVec3::from(car.pos)).map(|v| v.to_array()).collect();
            assert!(drawn.len() >= want.len(), "{} geometry: {} vertices drawn, the car has {}", if low { "low" } else { "full" }, drawn.len(), want.len());
            let worst = want.iter().step_by(7).map(|w| drawn.iter().map(|d| (d[0] - w[0]).abs().max((d[1] - w[1]).abs()).max((d[2] - w[2]).abs())).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
            assert!(worst < 2e-3, "{} geometry: a vertex of the car {:.1} mm from where it stands", if low { "low" } else { "full" }, worst * 1000.0);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Two areas under one level-5 cell are baked in the same frame, whatever their place:
    /// baked into one folder, the bricks of each read back where the area has them (its
    /// ground and its trees in place), with their pictures and distant views; an area
    /// beside one already there meets it node for node on the seam; an area under another
    /// level-5 cell is refused.
    #[test]
    fn two_areas_share_the_frame_and_draw_in_place() {
        use m7_scene::geo::{Tangent, FRAME_LEVEL};
        // (two places under one level-9 cell, far from the level-5 cell's centre, whose
        // ground lies in bricks of its own: a brick is made whole by one bake)
        let pa = (37.98, 14.23);
        let ta = Tangent::cells(pa.0, pa.1);
        let qa = ta.latlon_to_local(pa.0, pa.1);
        assert!(qa[0].hypot(qa[1]) > 50_000.0, "{qa:?}");
        let f0 = S2Frame::of(&ta);
        let bricks_round = |q: [f64; 2]| -> std::collections::HashSet<Cell> { (-5..=5).flat_map(|i| (-5..=5).map(move |k| (i, k))).map(|(i, k)| f0.cell(q[0] + 200.0 * i as f64, q[1] + 200.0 * k as f64, BRICK_LEVEL)).collect() };
        let qb = [6144.0, 9216.0]
            .into_iter()
            .flat_map(|r| [[r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]])
            .map(|d| [qa[0] + d[0], qa[1] + d[1]])
            .find(|q| f0.cell(q[0], q[1], FAR_LEVEL) == f0.cell(qa[0], qa[1], FAR_LEVEL) && bricks_round(*q).is_disjoint(&bricks_round(qa)))
            .expect("a place beside the first under its level-9 cell, in other bricks");
        let pb = ta.local_to_latlon(qb[0], qb[1]);
        let pb = (pb[0], pb[1]);
        assert_eq!(Cell::of_latlon(pa.0, pa.1, FRAME_LEVEL), Cell::of_latlon(pb.0, pb.1, FRAME_LEVEL), "the two places under one level-5 cell");
        let tb = Tangent::cells(pb.0, pb.1);
        assert_eq!(ta, tb, "two frames under one level-5 cell");
        // (one road through both, from the first towards the second: the same source data
        // where their bricks meet)
        let l = (qb[0] - qa[0]).hypot(qb[1] - qa[1]);
        let d = [(qb[0] - qa[0]) / l, (qb[1] - qa[1]) / l];
        let (a, ha, fa) = made_up_area(ta, qa, 1536.0, true, (qa, d, 1e6));
        let (b, hb, fb) = made_up_area(tb, qb, 1536.0, true, (qa, d, 1e6));
        assert_eq!(a.scene.title, b.scene.title, "two areas of one title, kept apart by their names");
        let root = scratch("two-areas");
        bake_road(&a, &ha, &fa, &root, None).unwrap();
        // (the first area's far field and distant views, before the second is baked)
        let mid_a = fa.cell(qa[0], qa[1], MID_LEVEL);
        let far_at = |br: &Bricks, q: [f64; 2]| br.coarse_grids(world::grow([q[0], q[0], q[1], q[1]], 100.0)).unwrap().map(|g| g.far.sample(q[0] + 5.3, q[1] - 7.1));
        let before = {
            let br = Bricks::open_uncached(&root).unwrap();
            assert!(!br.distant(mid_a).unwrap().parts.is_empty(), "the first area's middle view");
            far_at(&br, qa).expect("the first area's far field")
        };
        bake_road(&b, &hb, &fb, &root, None).unwrap();
        let bricks = Bricks::open_uncached(&root).unwrap();
        assert_eq!(bricks.frame, fa);
        // (after the second: the first area's far field as it was, the second's beside it,
        // the views of both drawn, the shared level-9 cell's header with both starts)
        let after = far_at(&bricks, qa).expect("the first area's far field after the second");
        assert!((after - before).abs() < 1e-6, "the first area's far field {before} m, after the second's bake {after} m");
        let want_b = b.terrain.grid().far.sample(qb[0] + 5.3, qb[1] - 7.1);
        let got_b = far_at(&bricks, qb).expect("the second area's far field");
        assert!((got_b - want_b).abs() < 0.01, "the second area's far field {got_b} m, its own {want_b} m");
        for q in [qa, qb] {
            let mid = fa.cell(q[0], q[1], MID_LEVEL);
            assert!(!bricks.distant(mid).unwrap().parts.is_empty(), "the middle view of {}", mid.token());
            assert!(!bricks.distant(mid.parent(FAR_LEVEL)).unwrap().parts.is_empty(), "the far view of {}", mid.parent(FAR_LEVEL).token());
        }
        let head = bricks.head_of_cell(mid_a).unwrap();
        assert_eq!(head.places.iter().filter(|p| p.kind == "start").count(), 2, "{:?}", head.places);
        // (a jump: each area's place found in the folder, wherever it is in the level-5
        // cell; 20 km from both, no ground)
        let af = crate::world_store::AreaFrame { name: AREA.into(), frame: bricks.frame, bricks: Some(Arc::new(bricks.brick_cells())) };
        for (p, q) in [(pa, qa), (pb, qb)] {
            let (n, at) = crate::globe_jump::area_for(std::slice::from_ref(&af), [p.0, p.1]).expect("a place of an area");
            assert_eq!(n, AREA);
            assert!((at[0] - q[0]).hypot(at[1] - q[1]) < 1e-3, "{at:?} against {q:?}");
        }
        let gap = ta.local_to_latlon(qa[0] + 20_000.0, qa[1] + 20_000.0);
        assert!(crate::globe_jump::area_for(std::slice::from_ref(&af), gap).is_none(), "a place with no brick");
        for area in [&a, &b] {
            let cells = world::tile_cells(&area.scene);
            let g = area.terrain.grid();
            for &c in [cells[0], cells[cells.len() / 2], cells[cells.len() - 1]].iter() {
                let t = bricks.tile_scene(c).unwrap();
                let terrain = SceneTerrain::new(&t);
                let bb = fa.bbox(c);
                for (x, z) in [(0.5 * (bb[0] + bb[1]), 0.5 * (bb[2] + bb[3])), (bb[0] + 7.3, bb[2] + 11.1), (bb[1] - 5.9, bb[3] - 3.7)] {
                    if x > g.x0 + 4.0 && x < g.x_max() - 4.0 && z > g.z0 + 4.0 && z < g.z_max() - 4.0 {
                        let (want, got) = (g.sample(x, z), terrain.grid().sample(x, z));
                        assert!((want - got).abs() < 0.01, "felt tile {} at ({x:.0}, {z:.0}): ground {got} m, the area's {want} m", c.token());
                    }
                }
                for tr in area.scene.trees.iter().filter(|tr| fa.cell(tr.p[0] as f64, tr.p[2] as f64, TILE_LEVEL) == c) {
                    assert!(t.trees.contains(tr), "felt tile {}: the tree at {:?} not in place", c.token(), tr.p);
                }
                bricks.build_chunks(c, true).unwrap();
                bricks.distant(c.parent(MID_LEVEL)).unwrap();
            }
        }
        // (an area across the edge between brick X and its neighbour Y, and another across it
        // from Y's side, each a grid of its own: Y baked from the second beside X from the
        // first meets it node for node)
        let x = fa.cell(ta.latlon_to_local(pa.0, pa.1)[0], ta.latlon_to_local(pa.0, pa.1)[1], BRICK_LEVEL);
        let y = Cell { i: x.i + 1, ..x };
        let (cx, cy) = (fa.corners(x), fa.corners(y));
        let shared: Vec<[f64; 2]> = cx.iter().filter(|p| cy.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-3)).copied().collect();
        assert_eq!(shared.len(), 2, "bricks {} and {} share an edge", x.token(), y.token());
        let q = [0.5 * (shared[0][0] + shared[1][0]), 0.5 * (shared[0][1] + shared[1][1])];
        let mid = |c: [[f64; 2]; 4]| [c.iter().map(|p| p[0]).sum::<f64>() / 4.0, c.iter().map(|p| p[1]).sum::<f64>() / 4.0];
        let toward = |m: [f64; 2]| {
            let (dx, dz) = (m[0] - q[0], m[1] - q[1]);
            let l = dx.hypot(dz);
            [q[0] + 300.0 * dx / l, q[1] + 300.0 * dz / l]
        };
        // (one road across the edge at its middle, the same 300 m in both)
        let across = {
            let (m, n) = (mid(cx), mid(cy));
            let l = (n[0] - m[0]).hypot(n[1] - m[1]);
            (q, [(n[0] - m[0]) / l, (n[1] - m[1]) / l], 150.0)
        };
        let (e, he, fe) = made_up_area(ta, toward(mid(cx)), 1024.0, false, across);
        // (the second a region of the first's area, its ground overlapping the first's and
        // holding Y whole with its margins: a region bake makes the bricks it covers whole)
        let by = fa.bbox(y);
        let (w, hw, fw) = made_up_area(ta, mid(cy), (by[1] - by[0]).max(by[3] - by[2]) + 800.0, false, across);
        let gw0 = w.terrain.grid();
        let w = as_region_of(&w, &e, [gw0.x0 + 64.0, gw0.x_max() - 64.0, gw0.z0 + 64.0, gw0.z_max() - 64.0]);
        let (ge, gw) = (&e.scene.grid.fine, &w.scene.grid.fine);
        assert!(ge.x0 != gw.x0 || ge.z0 != gw.z0, "the two grids start at one place");
        let edge = scratch("two-areas-edge");
        bake_road(&e, &he, &fe, &edge, None).unwrap();
        let said = bake_road(&w, &hw, &fw, &edge, Some(&[y])).unwrap();
        assert!(said.contains("all agree") && !said.contains("seams: 0 "), "{said}");
        // (an area under another level-5 cell: refused)
        let tc = Tangent::cells(45.885, 10.842);
        let qc = tc.latlon_to_local(45.885, 10.842);
        let (d, hd, fd) = made_up_area(tc, qc, 512.0, false, (qc, [1.0, 0.0], 1e6));
        let err = bake_road(&d, &hd, &fd, &root, None).unwrap_err();
        assert!(err.contains("frame"), "{err}");
        let _ = (std::fs::remove_dir_all(&root), std::fs::remove_dir_all(&edge));
    }

    /// Bricks read back to the felt tiles of the area (the ground node for node), and their
    /// pictures are the area's, for bricks spread over the road; the same bake twice gives
    /// the same objects.
    #[test]
    #[ignore = "needs world-tusa-cefalu.m7scene and .heights in $M7_SCENES (the coast road baked with m7-bake --world tusa-cefalu --world-format v11); takes minutes"]
    fn bricks_read_back_and_draw_as_the_area() {
        let (road, heights, f, face) = area().expect("world-tusa-cefalu.m7scene and .heights in $M7_SCENES");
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
    #[ignore = "needs world-tusa-cefalu.m7scene and .heights in $M7_SCENES (the coast road baked with m7-bake --world tusa-cefalu --world-format v11); takes minutes"]
    fn an_edit_changes_only_the_bricks_round_it() {
        let (road, heights, f, _) = area().expect("world-tusa-cefalu.m7scene and .heights in $M7_SCENES");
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
