//! The globe's map: pictures of the world's cells from straight above
//! (`m7_scene::topview`; docs/superpowers/specs/2026-12-19-world-globe-design.md, 11).
//!
//! - [`bake`], `7m --bake-top DIR` (and the end of `7m --bake-world`): every tile in the
//!   folder drawn from its own chunks (full geometry where the tile lists it, else low;
//!   their records drawn by the game's own functions, `world_bake::expand`) and the lakes
//!   of the far object over it; then each mid cell's picture from its tiles', each far
//!   cell's from its mids'. Written beside the world's objects of their level, named by
//!   their own checksums as those are (`<level>/<token>.<checksum>.top.m7p`), with one
//!   list for each directory of the pictures of its cells (`5/<token>.top.m7l`). No
//!   window, no graphics card: the same bytes on every machine. In a folder of scene
//!   bricks each tile is drawn from its brick (`Bricks::draw_from_above`) and the pictures
//!   and lists lie in the map's set (`osm/`), written as `Made` says; the level-9 pictures
//!   are put together from several bricks', so it is run last, on the finished folder.
//! - [`Tops`]: the pictures the globe has in memory. A picture is read (from the folder,
//!   or fetched and kept in the cache) on a thread of its own when its cell comes into
//!   view at the zoom its level suits, and let go when many others have been wanted since.

use crate::globe_world::{Folder, Listing, Reader};
use crate::world_bake::{CHUNK_LEVEL, DIR_LEVEL, FAR_LEVEL, LAKE_GROUP, MID_LEVEL};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use m7_scene::meshfile::MeshObject;
use m7_scene::s2cell::Cell;
use m7_scene::topview::{Canvas, Form, Made, TopList, TopPicture, SIZE};
use m7_scene::world::TILE_LEVEL;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// The levels pictures are made for: tiles, mids, fars.
pub const LEVELS: [u8; 3] = [TILE_LEVEL, MID_LEVEL, FAR_LEVEL];

/// Chunk draw groups left out of the picture: lamps (11), the shallow-water band (12),
/// verge tufts and delineators (13): too small to see, or drawn over the sea only.
fn drawn_group(g: u8) -> bool {
    !matches!(g, 11..=13)
}

fn read_file(root: &Path, rel: &str) -> Result<Vec<u8>, String> {
    std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

/// One tile from above: its chunks, then the lakes. `root`: the version folder.
fn tile_picture(
    root: &Path,
    cell: Cell,
    sum: u64,
    fars: &HashMap<Cell, Arc<MeshObject>>,
) -> Result<TopPicture, String> {
    let rel = crate::globe_world::tile_name(cell, sum);
    let object = read_file(root, &rel)?;
    let file = m7_scene::world::object_scene_file(&object).map_err(|e| format!("{rel}: {e}"))?;
    let scene = m7_scene::Scene::from_bytes(&file).map_err(|e| format!("{rel}: {e}"))?;
    let frame = m7_scene::world::s2frame(&scene).ok_or(format!("{rel}: no frame"))?;
    let mut canvas = Canvas::new(cell, frame, SIZE);
    for (k, c) in cell.children(CHUNK_LEVEL - cell.level).enumerate() {
        // (the tile lists each chunk twice: at low geometry, then at full)
        let (low, full) = (
            scene.world.kids.get(2 * k).copied().unwrap_or(0),
            scene.world.kids.get(2 * k + 1).copied().unwrap_or(0),
        );
        let rel = match (full, low) {
            (0, 0) => continue,
            (0, s) => format!("{}/{}.{s:016x}.low.m7m", c.level, c.token()),
            (s, _) => format!("{}/{}.{s:016x}.full.m7m", c.level, c.token()),
        };
        let bytes = read_file(root, &rel)?;
        let mut o = MeshObject::from_bytes(&bytes).map_err(|e| format!("{rel}: {e}"))?;
        // A chunk stores its ground, trees and masonry as records of what to draw: drawn
        // here as the game draws them when it reads the chunk.
        let unknown = crate::world_bake::expand(&mut o, crate::world_bake::build_origin(&frame, c));
        if unknown > 0 {
            return Err(format!("{rel}: {unknown} records this build cannot draw"));
        }
        canvas.draw(&o, drawn_group);
    }
    if let Some(far) = fars.get(&cell.parent(FAR_LEVEL)) {
        canvas.draw(far, |g| g == LAKE_GROUP);
    }
    Ok(canvas.finish())
}

/// What a bake wrote: per level the pictures and their bytes.
#[derive(Default, Debug, PartialEq)]
pub struct Baked {
    pub pictures: [usize; 3],
    pub bytes: [usize; 3],
    /// The directories' lists written.
    pub lists: usize,
    /// Tiles with nothing to draw (no picture written).
    pub empty: usize,
    /// Older pictures and lists removed (not of this bake).
    pub removed: usize,
}

/// Bake the pictures of everything `folder`'s directories reach that is in the folder, area
/// by area: each area's pictures from its own objects, each directory's list holding one
/// part per area (`m7_scene::world::AreaParts`). `folder`: scene bricks or
/// a folder holding them (`world_fetch::version_root`), else the older objects' version
/// folder or one holding it (`world_bake::v10_root`). `made`: how a folder of bricks' pictures are made
/// (None: `Made::default`); the older objects' are always without loss, at full size.
pub fn bake(folder: &Path, made: Option<Made>) -> Result<Baked, String> {
    let bricks = crate::world_fetch::version_root(folder);
    let root = if crate::world_fetch::holds_bricks(&bricks) { bricks } else { crate::world_bake::v10_root(folder) };
    let all: Listing = crate::globe_world::list(&Folder(root.clone()));
    if all.bricks {
        return bake_bricks(&root, &all, made.unwrap_or_default());
    }
    if made.is_some() {
        return Err(format!("{}: --top-picture is for a folder of scene bricks", root.display()));
    }
    if all.dirs.is_empty() {
        return Err(format!(
            "{}: no world directory (5/): nothing to picture",
            root.display()
        ));
    }
    let mut areas: Vec<String> = all.areas.iter().map(|a| a.name.clone()).collect();
    areas.sort();
    areas.dedup();
    let mut out = Baked::default();
    let mut written: HashSet<String> = HashSet::new();
    let mut lists: BTreeMap<Cell, m7_scene::world::AreaParts> = BTreeMap::new();
    for area in &areas {
        let l = crate::globe_world::list_area(&Folder(root.clone()), Some(area));
        for (dir, list) in bake_area(&root, &l, &mut out, &mut written)? {
            let part = m7_scene::world::AreaParts::one(area, list.to_bytes());
            let e = lists.entry(dir).or_default();
            *e = e.merged(&part);
        }
    }
    // Each directory's list of the pictures of its cells, a part per area.
    for (dir, parts) in lists {
        let rel = TopList::path(dir);
        put_file(&root, &rel, &parts.to_bytes())?;
        written.insert(rel);
        out.lists += 1;
    }
    out.removed = remove_others(&root, &written);
    Ok(out)
}

fn put_file(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let file = root.join(rel);
    std::fs::create_dir_all(file.parent().unwrap())
        .map_err(|e| format!("{}: {e}", file.display()))?;
    std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))
}

/// The pictures of a folder of scene bricks: each tile's from its own brick
/// (`Bricks::draw_from_above`), each brick's from its tiles', each level-9 cell's from its
/// bricks'; one list for each level-5 cell. In the map's set (`osm/`).
fn bake_bricks(root: &Path, all: &Listing, made: Made) -> Result<Baked, String> {
    if let Some(e) = all.unread.first() {
        return Err(e.clone());
    }
    let regions = crate::world_bricks::regions(root).ok_or("not a folder of bricks")??;
    // (a list the regions left out as unreadable: its cell's pictures would be removed)
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{}: {e}", root.join(rel).display()));
    let mut of: BTreeMap<Cell, u64> = BTreeMap::new();
    for c in m7_scene::bricks::index_of(&read(m7_scene::bricks::INDEX)?)? {
        let rel = m7_scene::bricks::List::path(c);
        let b = read(&rel)?;
        m7_scene::bricks::List::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
        if !regions.iter().any(|r| r.cells.contains(&c)) {
            return Err(format!("{rel}: its bricks could not be opened"));
        }
        of.insert(c, m7_scene::format::fnv1a(&b));
    }
    // The tiles by level-9 cell: one such cell's pictures are in memory at a time.
    let mut groups: BTreeMap<Cell, Vec<(usize, Cell)>> = BTreeMap::new();
    for (k, r) in regions.iter().enumerate() {
        for b in r.brick_cells().into_iter().filter_map(Cell::from_id) {
            groups.entry(b.parent(FAR_LEVEL)).or_default().extend(b.children(TILE_LEVEL - b.level).map(|t| (k, t)));
        }
    }
    let mut out = Baked::default();
    let set = root.join(m7_scene::bricks::OSM);
    let mut written: HashSet<String> = HashSet::new();
    let mut lists: BTreeMap<Cell, Vec<(Cell, u64)>> = BTreeMap::new();
    for todo in groups.values() {
        // (on every core)
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done: Mutex<Vec<Result<TopPicture, String>>> = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(todo.len()) {
                s.spawn(|| loop {
                    let Some(&(k, c)) = todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                    let mut canvas = Canvas::new(c, regions[k].frame, SIZE);
                    let p = regions[k].draw_from_above(c, &mut canvas, drawn_group).map(|()| canvas.finish());
                    done.lock().unwrap().push(p);
                });
            }
        });
        let mut below: BTreeMap<Cell, TopPicture> = BTreeMap::new();
        for p in done.into_inner().unwrap() {
            let p = p?;
            if p.is_empty() {
                out.empty += 1;
            } else {
                below.insert(p.cell, p);
            }
        }
        for (k, level) in LEVELS.into_iter().enumerate() {
            if k > 0 {
                let mut parents: BTreeMap<Cell, Vec<&TopPicture>> = BTreeMap::new();
                for p in below.values() {
                    parents.entry(p.cell.parent(level)).or_default().push(p);
                }
                below = parents.into_iter().map(|(c, kids)| (c, TopPicture::mosaic(c, kids, SIZE))).collect();
            }
            for p in below.values() {
                // (drawn and put together at full size, made smaller only as it is written)
                let bytes = if made.size == p.size { p.to_bytes(made.form) } else { TopPicture::mosaic(p.cell, [p], made.size).to_bytes(made.form) };
                let sum = TopPicture::checksum(&bytes);
                let rel = TopPicture::path(p.cell, sum);
                put_file(&set, &rel, &bytes)?;
                written.insert(rel);
                out.pictures[k] += 1;
                out.bytes[k] += bytes.len();
                lists.entry(p.cell.parent(DIR_LEVEL)).or_default().push((p.cell, sum));
            }
        }
    }
    for (cell, mut pictures) in lists {
        pictures.sort();
        let rel = TopList::path(cell);
        let of = *of.get(&cell).ok_or(format!("{cell}: its bricks are in another cell's list"))?;
        put_file(&set, &rel, &TopList { cell, pictures, made: Some((made, of)) }.to_bytes())?;
        written.insert(rel);
        out.lists += 1;
    }
    out.removed = remove_others(&set, &written);
    Ok(out)
}

/// Pictures and lists under `root` that are not of this bake (`written`): gone.
fn remove_others(root: &Path, written: &HashSet<String>) -> usize {
    let mut removed = 0;
    for level in LEVELS.into_iter().chain([DIR_LEVEL]) {
        for e in std::fs::read_dir(root.join(level.to_string())).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let ours = name.ends_with(".top.m7p") || name.ends_with(".top.m7l");
            if ours && !written.contains(&format!("{level}/{name}")) && std::fs::remove_file(e.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// One area's pictures (`l`: its listing), written; its lists, by directory, returned.
fn bake_area(
    root: &Path,
    l: &Listing,
    out: &mut Baked,
    written: &mut HashSet<String>,
) -> Result<Vec<(Cell, TopList)>, String> {
    // The far objects over the tiles, for their lakes (the rest of them is not kept).
    let mut fars: HashMap<Cell, Arc<MeshObject>> = HashMap::new();
    for t in &l.on_disk {
        let fc = t.parent(FAR_LEVEL);
        if fars.contains_key(&fc) {
            continue;
        }
        let Some(&sum) = l.fars.get(&fc) else {
            continue;
        };
        let rel = format!("{}/{}.{sum:016x}.far.m7m", fc.level, fc.token());
        let mut o =
            MeshObject::from_bytes(&read_file(root, &rel)?).map_err(|e| format!("{rel}: {e}"))?;
        o.parts.retain(|p| p.group == LAKE_GROUP);
        fars.insert(fc, Arc::new(o));
    }
    // The tiles, on every core.
    let todo: Vec<(Cell, u64)> = l.on_disk.iter().map(|c| (*c, l.tiles[c])).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done: Mutex<Vec<Result<TopPicture, String>>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(todo.len().max(1));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(c, sum)) = todo.get(i) else { break };
                let p = tile_picture(root, c, sum, &fars);
                done.lock().unwrap().push(p);
            });
        }
    });
    let mut listed: BTreeMap<Cell, Vec<(Cell, u64)>> = BTreeMap::new();
    let mut write =
        |p: &TopPicture, out: &mut Baked, written: &mut HashSet<String>| -> Result<(), String> {
            let bytes = p.to_bytes(Form::Lossless);
            let sum = TopPicture::checksum(&bytes);
            let rel = TopPicture::path(p.cell, sum);
            put_file(root, &rel, &bytes)?;
            written.insert(rel);
            let k = LEVELS.iter().position(|&v| v == p.cell.level).unwrap();
            out.pictures[k] += 1;
            out.bytes[k] += bytes.len();
            listed
                .entry(p.cell.parent(DIR_LEVEL))
                .or_default()
                .push((p.cell, sum));
            Ok(())
        };
    let mut tiles: BTreeMap<Cell, TopPicture> = BTreeMap::new();
    for p in done.into_inner().unwrap() {
        let p = p?;
        if p.is_empty() {
            out.empty += 1;
            continue;
        }
        write(&p, out, written)?;
        tiles.insert(p.cell, p);
    }
    // Each coarser level from the one below it (where the area has that cell's object).
    let mut below = tiles;
    for (level, objects) in [(MID_LEVEL, &l.mids), (FAR_LEVEL, &l.fars)] {
        let mut here: BTreeMap<Cell, TopPicture> = BTreeMap::new();
        let mut groups: BTreeMap<Cell, Vec<&TopPicture>> = BTreeMap::new();
        for p in below.values() {
            groups.entry(p.cell.parent(level)).or_default().push(p);
        }
        for (c, kids) in groups {
            if !objects.contains_key(&c) {
                continue;
            }
            let p = TopPicture::mosaic(c, kids, SIZE);
            write(&p, out, written)?;
            here.insert(c, p);
        }
        below = here;
    }
    Ok(listed
        .into_iter()
        .map(|(cell, mut pictures)| {
            pictures.sort();
            (cell, TopList { cell, pictures, made: None })
        })
        .collect())
}

/// `--top-picture`'s value: `lossless` or `jpeg:QUALITY`, then `,SIDE` when not the full one.
pub fn made_of(v: &str) -> Result<Made, String> {
    let (form, size) = v.split_once(',').map_or((v, SIZE), |(f, s)| (f, s.parse().unwrap_or(0)));
    let form = match form.split_once(':') {
        None if form == "lossless" => Some(Form::Lossless),
        Some(("jpeg", q)) => q.parse().ok().filter(|q| (1..=100).contains(q)).map(Form::Jpeg),
        _ => None,
    };
    let form = form.ok_or(format!("{v:?}: lossless or jpeg:QUALITY (1 to 100), then ,SIDE"))?;
    if size < 64 || SIZE % size != 0 {
        return Err(format!("{v:?}: the side is 64, 128, 256 or {SIZE} pixels"));
    }
    Ok(Made { form, size })
}

/// `7m --bake-top DIR [--top-picture HOW]`: [`bake`], and what it did in words.
pub fn run(folder: &str, how: Option<&str>) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let b = bake(Path::new(folder), how.map(made_of).transpose()?)?;
    let mb = |n: usize| n as f64 / 1e6;
    Ok(format!(
        "{folder}: pictures from above: {} of tiles ({:.1} MB), {} of mid cells ({:.1} MB), {} of far cells ({:.1} MB), listed in {} directories; {} tiles with nothing to draw; {} older ones removed; {:.1} s",
        b.pictures[0],
        mb(b.bytes[0]),
        b.pictures[1],
        mb(b.bytes[1]),
        b.pictures[2],
        mb(b.bytes[2]),
        b.lists,
        b.empty,
        b.removed,
        t0.elapsed().as_secs_f64()
    ))
}

// ---- The globe's side ----------------------------------------------------------------

/// A cell's pictures are shown when the cell is at least this wide on screen [points]:
/// the finest level that is (a picture is then between half and twice its own size, on a
/// screen of two pixels a point about as it is).
pub const SHOWN_FROM: f64 = 256.0;
/// The coarsest level's pictures are shown from this width already [points].
pub const FAR_FROM: f64 = 64.0;
/// Pictures kept in memory at most (4 bytes a pixel: a megabyte each).
const KEEP: usize = 64;
/// The threads that read pictures.
const READERS: usize = 3;

/// The level whose pictures suit a view, from how wide each level's cells are on screen
/// [points] (`width(level)`).
pub fn level_for(width: impl Fn(u8) -> f64) -> Option<u8> {
    LEVELS
        .into_iter()
        .find(|&l| width(l) >= SHOWN_FROM)
        .or((width(FAR_LEVEL) >= FAR_FROM).then_some(FAR_LEVEL))
}

/// A picture in memory, ready to draw: the cell's patch and its material.
pub struct Shown {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    image: Handle<Image>,
    used: u64,
}

/// The pictures the globe knows and has in memory.
#[derive(Resource, Default)]
pub struct Tops {
    /// The pictures there are, with their checksums (`Listing::pictures`).
    pub sums: BTreeMap<Cell, u64>,
    /// In memory; None: that picture could not be read.
    shown: HashMap<Cell, Option<Shown>>,
    /// Asked of the readers and not shown yet.
    asked: HashSet<Cell>,
    /// To the readers, and what they have read since (`begin` collects it).
    ask: Option<Sender<(Cell, u64)>>,
    got: Option<Mutex<Receiver<(Cell, Option<TopPicture>)>>>,
    read: HashMap<Cell, Option<TopPicture>>,
    tick: u64,
}

impl Tops {
    /// The pictures of a listing, read through `reader` on threads of their own.
    /// None: no reader started.
    pub fn new(reader: Arc<dyn Reader>, l: &Listing) -> Tops {
        if l.pictures.is_empty() {
            return Tops::default();
        }
        let (ask, asked) = channel::<(Cell, u64)>();
        let (give, got) = channel::<(Cell, Option<TopPicture>)>();
        let asked = Arc::new(Mutex::new(asked));
        for _ in 0..READERS {
            let (asked, give, reader) = (asked.clone(), give.clone(), reader.clone());
            // (a folder of scene bricks keeps them in the map's set)
            let set = if l.bricks { format!("{}/", m7_scene::bricks::OSM) } else { String::new() };
            std::thread::spawn(move || loop {
                let Ok((c, sum)) = asked.lock().unwrap().recv() else {
                    return;
                };
                let p = reader
                    .whole(&format!("{set}{}", TopPicture::path(c, sum)))
                    .and_then(|b| TopPicture::from_bytes(&b))
                    .ok()
                    .filter(|p| p.cell == c);
                if give.send((c, p)).is_err() {
                    return;
                }
            });
        }
        Tops {
            sums: l.pictures.clone(),
            ask: Some(ask),
            got: Some(Mutex::new(got)),
            ..default()
        }
    }

    /// A new round of drawing: what the readers have read is taken in, and what is asked
    /// for from now on is in use.
    pub fn begin(&mut self) {
        self.tick += 1;
        if let Some(got) = &self.got {
            let got = got.lock().unwrap();
            self.read.extend(got.try_iter());
        }
    }

    /// The cells of a level that have pictures.
    pub fn cells(&self, level: u8) -> impl Iterator<Item = Cell> + '_ {
        self.sums.keys().copied().filter(move |c| c.level == level)
    }

    /// Whether the cell's picture is in memory.
    pub fn has(&self, c: Cell) -> bool {
        self.shown.get(&c).is_some_and(|s| s.is_some())
    }

    /// The picture of a cell. `Ok(None)`: there is none. `Err(())`: it is being read (it
    /// is asked for if it was not): ask again on a later frame. `make_mesh`: the cell's
    /// patch with the picture's 0 to 1 coordinates; `look`: the material that shows an
    /// image.
    #[allow(clippy::result_unit_err)]
    pub fn get(
        &mut self,
        c: Cell,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        make_mesh: impl FnOnce(Cell) -> Mesh,
        look: impl FnOnce(Handle<Image>) -> StandardMaterial,
    ) -> Result<Option<&Shown>, ()> {
        let Some(&sum) = self.sums.get(&c) else {
            return Ok(None);
        };
        if !self.shown.contains_key(&c) {
            let Some(read) = self.read.remove(&c) else {
                if self.asked.insert(c) {
                    if let Some(ask) = &self.ask {
                        let _ = ask.send((c, sum));
                    }
                }
                return Err(());
            };
            self.asked.remove(&c);
            let shown = read.map(|p| {
                let mut image = Image::new(
                    bevy::render::render_resource::Extent3d {
                        width: p.size,
                        height: p.size,
                        depth_or_array_layers: 1,
                    },
                    bevy::render::render_resource::TextureDimension::D2,
                    p.rgba,
                    bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD,
                );
                image.sampler = bevy::image::ImageSampler::linear();
                let image = images.add(image);
                Shown {
                    mesh: meshes.add(make_mesh(c)),
                    material: materials.add(look(image.clone())),
                    image,
                    used: self.tick,
                }
            });
            self.shown.insert(c, shown);
            self.forget(images, meshes, materials);
        }
        let tick = self.tick;
        Ok(self.shown.get_mut(&c).and_then(|s| s.as_mut()).map(|s| {
            s.used = tick;
            &*s
        }))
    }

    /// Let go of the pictures used longest ago, beyond `KEEP` (never one of this round).
    fn forget(
        &mut self,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) {
        let mut held: Vec<(u64, Cell)> = self
            .shown
            .iter()
            .filter_map(|(c, s)| s.as_ref().map(|s| (s.used, *c)))
            .collect();
        if held.len() <= KEEP {
            return;
        }
        held.sort();
        for (used, c) in held.iter().take(held.len() - KEEP) {
            if *used == self.tick {
                break;
            }
            if let Some(Some(s)) = self.shown.remove(c) {
                images.remove(&s.image);
                meshes.remove(&s.mesh);
                materials.remove(&s.material);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_follows_the_zoom() {
        // Widths of a tile on screen; a mid is 4 times as wide, a far 16 times.
        let at = |tile: f64| level_for(|l| tile * (1u32 << (TILE_LEVEL - l)) as f64);
        assert_eq!(at(300.0), Some(TILE_LEVEL));
        assert_eq!(at(255.0), Some(MID_LEVEL));
        assert_eq!(at(64.0), Some(MID_LEVEL));
        assert_eq!(at(63.0), Some(FAR_LEVEL));
        assert_eq!(at(4.0), Some(FAR_LEVEL));
        assert_eq!(at(3.9), None);
    }

    #[test]
    fn how_pictures_are_made_is_read_from_words() {
        let made = |form, size| Ok(Made { form, size });
        assert_eq!(made_of("lossless"), made(Form::Lossless, SIZE));
        assert_eq!(made_of("jpeg:75"), Ok(Made::default()));
        assert_eq!(made_of("jpeg:75,512"), Ok(Made::default()));
        assert_eq!(made_of("lossless,256"), made(Form::Lossless, 256));
        for no in ["", "jpeg", "jpeg:0", "jpeg:101", "png", "lossless:3", "jpeg:75,", "jpeg:75,300", "jpeg:75,1024", "jpeg:75,32"] {
            assert!(made_of(no).is_err(), "{no:?}");
        }
    }

    /// With a baked world (`M7_WORLD` a folder, else skipped), into a folder of its own that
    /// only links to it: every tile gets a picture, mostly drawn, under its own checksum;
    /// the levels above are their children's; each directory lists its cells' pictures; the
    /// folder still passes the world's check; a second bake writes the same bytes and
    /// removes a picture that is not its own.
    #[test]
    fn a_world_folder_is_pictured() {
        let Some(crate::world_fetch::Source::Folder(src)) = crate::world_fetch::source() else {
            eprintln!("no baked world folder (M7_WORLD): the pictures' test is skipped");
            return;
        };
        // (the older objects: a folder of scene bricks has no pictures baked)
        if crate::world_fetch::holds_bricks(&src) {
            eprintln!("M7_WORLD is a folder of scene bricks: the pictures' test is skipped");
            return;
        }
        let src = crate::world_bake::v10_root(&std::path::PathBuf::from(std::env::var_os("M7_WORLD").unwrap_or(src.into())));
        if !src.join("5").is_dir() {
            eprintln!("no baked world of format v10 (M7_WORLD): the pictures' test is skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("m7-globe-top-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        // Links to the world's objects, one by one (so that what is written goes here).
        for level in [5u8, 9, 11, 13, 15] {
            let to = dir.join(level.to_string());
            std::fs::create_dir_all(&to).unwrap();
            for e in std::fs::read_dir(src.join(level.to_string()))
                .unwrap()
                .flatten()
            {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.contains(".top.") {
                    std::os::unix::fs::symlink(e.path(), to.join(name)).unwrap();
                }
            }
        }
        let reader = Folder(dir.clone());
        let before = crate::globe_world::list(&reader);
        assert!(before.pictures.is_empty());
        let b = bake(&dir, None).unwrap();
        assert_eq!(b.pictures[0] + b.empty, before.on_disk.len());
        assert!(
            b.pictures[0] > 50 && b.pictures[1] >= 4 && b.pictures[2] >= 1,
            "{b:?}"
        );
        assert_eq!(
            b.lists,
            before
                .dirs
                .iter()
                .filter(|d| before.on_disk.iter().any(|t| d.contains(*t)))
                .count()
        );
        // Listed: every picture written, each under its checksum.
        let l = crate::globe_world::list(&reader);
        assert_eq!(l.pictures.len(), b.pictures.iter().sum::<usize>());
        let read = |c: Cell| {
            let bytes = reader.whole(&TopPicture::path(c, l.pictures[&c])).unwrap();
            assert_eq!(TopPicture::checksum(&bytes), l.pictures[&c]);
            (TopPicture::from_bytes(&bytes).unwrap(), bytes)
        };
        // A tile at the area's start: all of it drawn, and its mid's picture holds it in
        // its sixteenth.
        let tile = *l
            .on_disk
            .iter()
            .find(|c| {
                l.areas
                    .iter()
                    .any(|a| Cell::of_latlon(a.start[0], a.start[1], TILE_LEVEL) == **c)
            })
            .unwrap();
        let (p, first) = read(tile);
        assert_eq!((p.cell, p.size), (tile, SIZE));
        assert!(p.cover() > 0.99, "{}", p.cover());
        let mid = tile.parent(MID_LEVEL);
        let kids: Vec<TopPicture> = l
            .pictures
            .keys()
            .filter(|c| c.level == TILE_LEVEL && mid.contains(**c))
            .map(|c| read(*c).0)
            .collect();
        assert_eq!(read(mid).0, TopPicture::mosaic(mid, kids.iter(), SIZE));
        // The world's own check takes the pictures as listed objects.
        let checked = crate::world_bake::check_folder(&dir).unwrap();
        assert!(
            checked.contains(&format!("{} pictures", l.pictures.len())),
            "{checked}"
        );
        // Again: the same, nothing of its own removed; a picture that is not its own is.
        std::fs::write(
            dir.join("13")
                .join(format!("{}.{:016x}.top.m7p", tile.token(), 1)),
            b"old",
        )
        .unwrap();
        assert!(crate::world_bake::check_folder(&dir).is_err());
        let again = bake(&dir, None).unwrap();
        assert_eq!(
            (again.pictures, again.bytes, again.lists, again.removed),
            (b.pictures, b.bytes, b.lists, 1)
        );
        assert_eq!(read(tile).1, first);
        std::fs::remove_dir_all(&dir).ok();
    }
}
