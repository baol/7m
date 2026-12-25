//! Which world the car is in: the parking lot (built in), or a real road baked by
//! `m7-bake` into `assets/scenes/<name>.m7scene`. The baked file is not part of the
//! repository or the release packages (the regional terrain licence is unverified), so it
//! may be missing: then the road scene is simply not offered.

use crate::world_store::World;
use m7_scene::{places::{List, Place}, s2cell::Cell, Scene, SceneTerrain};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SceneId {
    #[default]
    Lot,
    TusaCefalu,
    /// A region bake of Tusa - Cefalu (`m7-bake --region village`: the village of Castel
    /// di Tusa only, for quick map edits; not in the shipped scenes).
    TusaVillage,
    /// A region bake of Tusa - Cefalu (`m7-bake --region cefalu`: the drivable streets of
    /// Cefal\u{f9} only, for quick map edits; not in the shipped scenes).
    CefaluTown,
    /// The Busa between Riva del Garda and Arco (the SS45bis).
    Busa,
    /// The world scene: the bricks of every world area (the coast road, the Busa, Etna)
    /// in one folder or bucket (`world_store`), not a single file; opened in one area at a
    /// time (`m7_scene::bake::spec::WORLD`'s first there, or the one a jump goes to).
    World,
}

/// Whether this run asked for the world scene (a beta): see `SceneId::offered`.
static WORLD_ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The world scene offered with the others this run (`--scene world`, `--globe`,
/// `--baked-url`, a dive from the globe).
pub fn ask_for_world() {
    WORLD_ASKED.store(true, std::sync::atomic::Ordering::Relaxed);
}

impl SceneId {
    /// Every scene, in the order the N key cycles through them.
    pub const ALL: [SceneId; 6] = [SceneId::Lot, SceneId::TusaCefalu, SceneId::TusaVillage, SceneId::CefaluTown, SceneId::Busa, SceneId::World];

    pub fn parse(s: &str) -> Option<SceneId> {
        SceneId::ALL.into_iter().find(|id| id.key() == s)
    }
    pub fn key(self) -> &'static str {
        match self {
            SceneId::Lot => "lot",
            SceneId::TusaCefalu => "tusa-cefalu",
            SceneId::TusaVillage => "tusa-village",
            SceneId::CefaluTown => "cefalu-town",
            SceneId::Busa => "busa",
            SceneId::World => "world",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SceneId::Lot => "parking lot",
            SceneId::TusaCefalu => "SS113 Castel di Tusa \u{2013} Cefal\u{f9} (real road)",
            SceneId::TusaVillage => "Castel di Tusa village (region bake)",
            SceneId::CefaluTown => "Cefal\u{f9} town (region bake)",
            SceneId::Busa => "Busa, Riva del Garda \u{2013} Arco (real road)",
            SceneId::World => "World: baked bricks (beta)",
        }
    }
    /// Its name in a table's column (the drawer's list of challenges): a few words.
    pub fn short(self) -> &'static str {
        match self {
            SceneId::Lot => "parking lot",
            SceneId::TusaCefalu => "SS113 coast road",
            SceneId::TusaVillage => "Castel di Tusa",
            SceneId::CefaluTown => "Cefal\u{f9} town",
            SceneId::Busa => "Busa",
            SceneId::World => "world",
        }
    }
    /// The baked file of a road scene.
    pub fn file(self) -> Option<String> {
        (self != SceneId::Lot && self != SceneId::World).then(|| format!("{}.m7scene", self.key()))
    }
    /// Whether this scene can be loaded (the lot always; a road scene when its file exists).
    pub fn available(self) -> bool {
        if self == SceneId::World {
            #[cfg(target_arch = "wasm32")]
            return false;
            #[allow(unreachable_code)]
            // (a baked folder; or the bucket, once its index and a list are in the cache: the
            // scene key does not wait for the network; or the world open last)
            return crate::world_store::is_open() || crate::world_fetch::ready();
        }
        match self.file() {
            None => true,
            #[cfg(target_arch = "wasm32")]
            Some(_) => web_bytes::has(self),
            #[cfg(not(target_arch = "wasm32"))]
            Some(f) => candidates(&f).iter().any(|p| p.is_file()),
        }
    }
    /// Whether the scene is offered (the next-scene key, the touch menu): the world scene,
    /// a beta, only when this run asked for it (`--scene world`, `--globe`, `--baked-url`, a
    /// place driven to from the globe: `ask_for_world`); every other scene always.
    pub fn offered(self) -> bool {
        self != SceneId::World || WORLD_ASKED.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// The next available scene after this one that is offered (next-scene key, G by
    /// default).
    pub fn next(self) -> SceneId {
        let i = SceneId::ALL.iter().position(|&s| s == self).unwrap_or(0);
        (1..=SceneId::ALL.len())
            .map(|k| SceneId::ALL[(i + k) % SceneId::ALL.len()])
            .find(|s| s.offered() && s.available())
            .unwrap_or(SceneId::Lot)
    }
}

/// The places of the scene of bricks `w`, of every region of its folder, that have their
/// starting brick there, and every challenge on the earth whose start box does and whose
/// course the world builds (`offered`), in G's order
/// (`m7_scene::places`): the listed ones, with the headers' for bricks no list answers for.
/// None: not a scene of bricks, or one baked before places were listed.
pub fn places(w: &World) -> Option<Vec<Place>> {
    listed(w).map(|v| offered(v, w))
}

/// The places of `places` that the bricks themselves list, without the challenges.
fn listed(w: &World) -> Option<Vec<Place>> {
    let regions = crate::world_bricks::regions(&w.root)?.ok()?;
    let headers = header_places(&regions);
    let lists: Vec<&(Cell, List)> = regions.iter().flat_map(|b| &b.places).collect();
    let of = |(c, l): &&(Cell, List)| l.places(&headers.iter().filter(|h| c.contains(h.home())).cloned().collect::<Vec<_>>());
    let unlisted = headers.iter().filter(|h| !lists.iter().any(|(c, _)| c.contains(h.home()))).cloned();
    (!lists.is_empty()).then(|| lists.iter().flat_map(of).chain(unlisted).collect())
}

/// The bricks' own place called `name` (their lists', or the headers' where none is
/// listed).
pub fn baked_place(w: &World, name: &str) -> Option<Place> {
    let regions = crate::world_bricks::regions(&w.root)?.ok()?;
    let v = listed(w).unwrap_or_else(|| header_places(&regions));
    v.into_iter().find(|p| p.name == name)
}

/// The places G stops at in the scene of bricks `w`: of `places`, or, where none are
/// listed, of the headers'. None: `w` is not a scene of bricks.
pub fn stops(w: &World) -> Option<Vec<Place>> {
    let regions = crate::world_bricks::regions(&w.root)?.ok()?;
    let mut v = places(w).unwrap_or_else(|| offered(header_places(&regions), w));
    v.retain(|p| p.stop);
    Some(v)
}

/// The places with a start the bricks' headers name, each on the road nearest it.
fn header_places(regions: &[Arc<crate::world_bricks::Bricks>]) -> Vec<Place> {
    let of = |b: &Arc<crate::world_bricks::Bricks>| -> Vec<Place> {
        let dir = b.directory();
        let named = dir.places.iter().filter(|p| p.start.is_some() && p.kind != "start");
        let at = |p: [f64; 2]| m7_scene::s2cell::latlon_of_xyz(b.frame.xyz(p[0], p[1]));
        named.map(|p| Place::new(&p.name, &p.kind, at(p.p), None)).collect()
    };
    regions.iter().flat_map(of).collect()
}

/// `v` and the challenges on the earth whose course a world of bricks builds
/// (`course_run::world_builds`), those whose brick `w`'s folder holds, in G's
/// order: G and `--at` stop at no box with no run.
fn offered(mut v: Vec<Place>, w: &World) -> Vec<Place> {
    let list = crate::challenge_list::list();
    v.extend(
        list.iter()
            .filter(|e| e.on_earth() && crate::course_run::world_builds(e, w))
            .map(|e| Place::new(&e.name, "challenge", e.start.at, Some(e.start.deg))),
    );
    v.retain(|p| w.area_of(p.brick).is_some());
    v.sort_by(|a, b| a.order().cmp(&b.order()));
    v
}

/// A loaded road scene: the baked data (for drawing) and the physics surface over it.
pub struct RoadScene {
    pub scene: Scene,
    pub terrain: Arc<SceneTerrain>,
    pub path: PathBuf,
    /// The file's modification time when it was read (`--watch-scene` reads a newer one;
    /// none in the browser).
    pub modified: Option<std::time::SystemTime>,
    /// The file's format version and checksum (`FileId`), for the HUD's scene readout.
    pub file: FileId,
}

/// (A scene pack: one part, the whole scene.)
impl m7_scene::roads::Part for RoadScene {
    fn scene(&self) -> &Scene {
        &self.scene
    }
    fn terrain(&self) -> &SceneTerrain {
        &self.terrain
    }
}

/// A scene file's format version (its header's) and checksum (its last 8 bytes, the
/// FNV-1a 64 of the rest, `m7_scene::format`): what the HUD's scene readout names it by.
/// Zero for a scene not read from a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileId {
    pub format: u32,
    pub sum: u64,
}

impl FileId {
    /// From a scene file's bytes (zero if too short to be one).
    pub fn of_bytes(b: &[u8]) -> FileId {
        if b.len() < 20 {
            return FileId::default();
        }
        FileId {
            format: u32::from_le_bytes(b[8..12].try_into().unwrap_or_default()),
            sum: u64::from_le_bytes(b[b.len() - 8..].try_into().unwrap_or_default()),
        }
    }
}

/// `packaging/scenes.txt`, the scene pack the release carries, compiled in.
pub(crate) const PACK_LIST: &str = include_str!("../../../packaging/scenes.txt");

/// The number of the scene pack whose file `name` is, by its checksum `sum`: the list's
/// "fnv1a N SUM  FILE" lines (a pack's lines are kept when the next pack's are added, so
/// an older pack's file is named too). None: no pack's file (a bake of one's own).
pub fn pack_of(list: &str, name: &str, sum: u64) -> Option<u32> {
    fnv_lines(list).find(|&(_, s, f)| s == sum && f == name).map(|(n, _, _)| n)
}

/// The list's "fnv1a N SUM  FILE" lines: (pack, checksum, file).
pub fn fnv_lines(list: &str) -> impl Iterator<Item = (u32, u64, &str)> {
    list.lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        (w.next()? == "fnv1a").then_some(())?;
        Some((w.next()?.parse().ok()?, u64::from_str_radix(w.next()?, 16).ok()?, w.next()?))
    })
}

/// The pack the list pins: the number in its `base` address (".../scenes-N").
#[cfg(test)]
pub fn pinned_pack(list: &str) -> Option<u32> {
    let base = list.lines().find_map(|l| l.trim().strip_prefix("base")?.trim().strip_prefix('=').map(str::trim))?;
    base.rsplit("scenes-").next()?.trim_end_matches('/').parse().ok()
}

/// This release's scene pack's number for file `name` with checksum `sum` (`pack_of` on
/// `packaging/scenes.txt`).
pub fn release_pack(name: &str, sum: u64) -> Option<u32> {
    pack_of(PACK_LIST, name, sum)
}

/// Where a baked scene file may be: `$M7_SCENES/`, `./assets/scenes/`, `assets/scenes/`
/// next to (or above) the executable (also the iOS bundle, `7m.app/assets/scenes/`), the
/// packaged places (`Resources/scenes/` of the macOS bundle, `share/7m/scenes/` of the
/// Linux AppDir), and `scenes/` in the user data folder.
pub fn candidates(file: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(d) = std::env::var_os("M7_SCENES").filter(|v| !v.is_empty()) {
        out.push(PathBuf::from(d).join(file));
        // (The tests read the scenes from `M7_SCENES` alone when it is set: an older copy
        // elsewhere is never taken for the pack being tested.)
        if cfg!(test) {
            return out;
        }
    }
    out.push(PathBuf::from("assets/scenes").join(file));
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(5) {
            out.push(dir.join("assets/scenes").join(file));
        }
        for dir in exe.ancestors().skip(2).take(1) {
            out.push(dir.join("Resources/scenes").join(file));
            out.push(dir.join("share/7m/scenes").join(file));
        }
    }
    out.push(crate::paths::dirs().data.join("scenes").join(file));
    out
}

/// Whether `file` is one of the scene pack's (`packaging/scenes.txt`).
#[cfg(test)]
fn in_pack(file: &str) -> bool {
    include_str!("../../../packaging/scenes.txt")
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .any(|l| l.split_whitespace().nth(1) == Some(file))
}

/// The names of a road scene's places (`--at NAME`, `--help`), read from its baked file
/// (no physics surface built; in the browser from the scene handed over).
pub fn place_names(id: SceneId) -> Result<Vec<String>, String> {
    #[cfg(target_arch = "wasm32")]
    return road(id).map(|r| r.scene.places.iter().map(|p| p.name.clone()).collect());
    #[allow(unreachable_code)]
    let Some(file) = id.file() else {
        return Err("the parking lot is not a road scene".into());
    };
    let path = candidates(&file)
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| format!("{file} not found"))?;
    let scene = Scene::load(&path)?;
    Ok(scene.places.into_iter().map(|p| p.name).collect())
}

/// Whether `scene` is drawn with the Cefalù town work's look. Four changes of the drawing
/// came with the town and are held back from the scenes players have (scene pack 3:
/// `tusa-cefalu`, `busa`); there everything is drawn as before them:
/// - `low`: buildings and walls drawn to 200 m, not 350 m (`quality::Preset::range`);
/// - `low`: junction and square paving on a 3 m grid away from retaining walls, not 1.5 m
///   everywhere (`junction_view::patch_surface`);
/// - a bare-stone building 10 m or taller drawn as a monument, not as a house or a row of
///   houses (`scenery_view::is_monument`);
/// - a wall's foot lowered by the deepest ground along both its faces, not along its line
///   alone (`scenery_view::wall_mesh`);
///
/// and two fixes of drawing faults that showed only with the town (on pack 3 they would
/// move cuts and ground vertices where nothing was wrong):
/// - a long block's cuts kept 1.05 m clear of its footprint's corners
///   (`scenery_view::long_block`);
/// - the ground inside a formation held under a rising strip's line
///   (`road_view::edge_pull`).
///
/// Read from the scene file: the drawing rules the baker wrote (`Scene::drawing`, format
/// v9, from the scene's spec), so every scene baked today is drawn with this look, and a file of
/// format v8 or older (scene pack 3) as before it, whatever the game's version. (Before format v9 this was keyed on
/// the scene's name, `cefalu-town`: nothing else told pack 3 from a bake with the town.)
pub(crate) fn town_look(scene: &Scene) -> bool {
    scene.drawing >= m7_scene::format::DRAWING_TOWN
}

/// The loaded road scenes, one slot per scene: filled on first use, replaced by `replace`
/// (`--watch-scene`).
fn cache(id: SceneId) -> &'static Mutex<Option<Result<Arc<RoadScene>, String>>> {
    static CACHE: OnceLock<[Mutex<Option<Result<Arc<RoadScene>, String>>>; SceneId::ALL.len()]> = OnceLock::new();
    let caches = CACHE.get_or_init(Default::default);
    &caches[SceneId::ALL.iter().position(|&s| s == id).unwrap_or(0)]
}

/// A road scene, loaded once (later calls return the same result, until `replace`).
pub fn road(id: SceneId) -> Result<Arc<RoadScene>, String> {
    // (held while loading: two callers never read the file twice)
    let mut slot = cache(id).lock().unwrap_or_else(|e| e.into_inner());
    slot.get_or_insert_with(|| read(id)).clone()
}

/// Read a road scene from its file now and build its physics surface (not cached: see
/// `replace`).
pub fn read(id: SceneId) -> Result<Arc<RoadScene>, String> {
    let Some(file) = id.file() else { return Err("the parking lot is not a road scene".into()) };
    #[cfg(target_arch = "wasm32")]
    return web_bytes::load(id, &file);
    #[allow(unreachable_code)]
    let cands = candidates(&file);
    let Some(path) = cands.iter().find(|p| p.is_file()) else {
        // A file of the scene pack missing in a test fails it, naming where it was
        // looked for: a test that skipped would pass having tested nothing.
        #[cfg(test)]
        if in_pack(&file) {
            panic!(
                "{file} not found in {}: the tests need the scene pack (`M7_SCENES`, scripts/fetch-scenes.sh)",
                cands.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
            );
        }
        return Err(format!(
            "{} scene not baked ({file} not found). Bake it from the map data with `cargo run --release -p m7-scene --bin m7-bake -- --scene {}` (see docs/real-roads.md)",
            id.key(),
            id.key()
        ));
    };
    let t0 = bevy::platform::time::Instant::now();
    // (taken before the read: a file replaced while it is read is read again)
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let scene = Scene::from_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let file = FileId::of_bytes(&bytes);
    drop(bytes);
    let t1 = t0.elapsed().as_secs_f64();
    let terrain = Arc::new(SceneTerrain::new(&scene));
    terrain.warm();
    eprintln!("scene {}: read {} in {:.2} s, physics surface built in {:.2} s", id.key(), path.display(), t1, t0.elapsed().as_secs_f64() - t1);
    Ok(Arc::new(RoadScene { scene, terrain, path: path.clone(), modified, file }))
}

/// Make `road` the scene `id` from now on (a scene read again after its file changed:
/// `--watch-scene`). Whoever holds the old one keeps it until they ask again.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn replace(id: SceneId, road: Arc<RoadScene>) {
    *cache(id).lock().unwrap_or_else(|e| e.into_inner()) = Some(Ok(road));
}

/// The web build: scene files are downloaded by the page before the game starts
/// (`web::start`) and handed over here as bytes; a road scene is available when its bytes
/// came (no file system to look in).
#[cfg(target_arch = "wasm32")]
pub mod web_bytes {
    use super::*;
    use std::sync::Mutex;

    /// (scene, its file's bytes until `road` has read them)
    static GIVEN: Mutex<Vec<(SceneId, Option<Vec<u8>>)>> = Mutex::new(Vec::new());

    pub fn provide(id: SceneId, bytes: Vec<u8>) {
        GIVEN.lock().unwrap().push((id, Some(bytes)));
    }

    pub fn has(id: SceneId) -> bool {
        GIVEN.lock().unwrap().iter().any(|(s, _)| *s == id)
    }

    pub(super) fn load(id: SceneId, file: &str) -> Result<Arc<RoadScene>, String> {
        let bytes = GIVEN
            .lock()
            .unwrap()
            .iter_mut()
            .find(|(s, _)| *s == id)
            .and_then(|(_, b)| b.take())
            .ok_or_else(|| format!("{} scene not loaded by the page (add ?scene={} to the address)", id.key(), id.key()))?;
        let path = PathBuf::from("assets/scenes").join(file);
        let t0 = bevy::platform::time::Instant::now();
        let scene = Scene::from_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = FileId::of_bytes(&bytes);
        drop(bytes);
        let t1 = t0.elapsed().as_secs_f64();
        let terrain = Arc::new(SceneTerrain::new(&scene));
        terrain.warm();
        bevy::log::info!("scene {}: read in {:.2} s, physics surface built in {:.2} s", id.key(), t1, t0.elapsed().as_secs_f64() - t1);
        Ok(Arc::new(RoadScene { scene, terrain, path, modified: None, file }))
    }
}

/// Right-hand lane centre offset of a cross-section (see the baker).
pub fn lane_offset(s: &m7_scene::RoadSample) -> f64 {
    m7_scene::bake::lane_offset(s)
}

#[cfg(test)]
mod offered_tests {
    use super::*;

    /// The world scene, a beta, is not among the scenes G and the touch menu offer unless
    /// the run asked for it; the others always are.
    #[test]
    fn the_world_scene_is_offered_only_when_asked_for() {
        // (no test asks for it: `ask_for_world` is only called from `main`)
        assert!(!SceneId::World.offered());
        assert!(SceneId::ALL.iter().filter(|&&s| s != SceneId::World).all(|s| s.offered()));
        for s in SceneId::ALL {
            assert_ne!(s.next(), SceneId::World);
        }
    }
}
