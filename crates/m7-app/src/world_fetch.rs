//! The world scene's objects, fetched and kept in a cache on disk (design:
//! `docs/world-publishing.md`; the objects: docs/superpowers/specs/2026-12-19-world-scene-design.md,
//! 9 and 10.4). One entry point, `Fetcher::get`: an object's bytes by its name under the folder of
//! the scene bricks (`v11/`, `m7_scene::bricks::FOLDER`), checked.
//!
//! - The source is `--baked-url`, else `M7_WORLD` (a folder, or an `http(s)://` address),
//!   else the scene bricks in `assets/world` (here, or beside the program: a package's). The
//!   `base = URL` line of `packaging/world.txt`, compiled in, is the online side's: read once
//!   the player chooses it on the globe, never on its own (`side`). A bucket's base or a folder
//!   holding `v11/` is read in its `v11/`; an address ending in `/v11`, or a folder holding
//!   the bricks' index itself, is read as given (`version_url`, `version_root`). Another
//!   version is refused (`wrong_version`). Every area is in that one folder.
//! - The directories are found by name (`directories`): a bucket does not list. The folder's
//!   index (`index.m7i`, `m7_scene::world::WorldIndex`) names them all; without one, from the
//!   places the game knows to be in the world (`seeds`), each one's level-5 cell, then the
//!   neighbours of every directory found, a neighbour that is not there answering 404.
//! - From a folder: read as it is (the bake checked it), nothing copied.
//! - From a zip of scene bricks (a scene pack as one file, `m7_scene::brick_zip`): each
//!   object read from it when asked for, nothing unpacked (`zip`).
//! - Over HTTP (native: ureq, rustls): a cached object is used without asking the network
//!   (its name carries its checksum). Otherwise it is downloaded (10 s to connect, 30 s for
//!   the object, at most `DOWNLOADS` at once, three tries 1 and 2 s apart; a 4xx answer is
//!   not tried again), checked, written beside its place as `.part` and renamed into place:
//!   a file in the cache is always whole and checked.
//! - A directory (level 5, a fixed name) is asked for once a run, with the ETag it was last
//!   given (`If-None-Match`). Without an answer the cached copy is used and `out_of_date`
//!   says so.
//! - One run may read two sources (`Side`, the globe's switch): the one above, and beside it
//!   this machine's folder or the online bricks. A folder read is told by its root, so each
//!   open world goes on reading from its own (`fetched_at`).
//! - The cache is kept under `CACHE_LIMIT` by deleting the files used longest ago (their
//!   modification time is set when they are used), never one used in this run.
//! - The web build: the browser's `fetch` and its HTTP cache; `get` never blocks there (see
//!   `web`).

// (the web build has no world store yet: what only the store uses is not used there)
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use m7_scene::s2cell::Cell;
use std::path::PathBuf;

use m7_scene::bricks::{FOLDER, INDEX};
use m7_scene::topview::{TopList, TopPicture};
use m7_scene::world::is_version_folder;

/// `packaging/world.txt`: the bucket's base, when there is one.
const LIST: &str = include_str!("../../../packaging/world.txt");

/// The cache's size limit [bytes]: 4 GB, the owner's choice. The Busa whole is 610 MB of
/// objects, both geometries (meshfile version 2).
pub const CACHE_LIMIT: u64 = 4_000_000_000;

/// Downloads at once (the design's four download threads).
pub const DOWNLOADS: usize = 4;

/// The largest object accepted [bytes]. The largest of the Busa is 2.7 MB (a chunk at full
/// geometry); this only stops a wrong answer from filling memory.
const MAX_OBJECT: u64 = 64 << 20;

/// A picture from above of a folder of scene bricks by its name there
/// (`osm/<level>/<token>.<sum>.top.m7p`): its cell and checksum.
fn picture_of(rel: &str) -> Option<(Cell, u64)> {
    TopPicture::parse_path(rel.strip_prefix(m7_scene::bricks::OSM)?.strip_prefix('/')?)
}

type Zip = m7_scene::brick_zip::BrickZip<std::fs::File>;

/// The zip of scene bricks at `root`, opened once per run; None when `root` is no file (a
/// folder, or nothing there).
pub fn zip(root: &std::path::Path) -> Option<Result<std::sync::Arc<Zip>, String>> {
    static OPEN: std::sync::Mutex<Vec<(PathBuf, std::sync::Arc<Zip>)>> = std::sync::Mutex::new(Vec::new());
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, z)) = open.iter().find(|(p, _)| p == root) {
        return Some(Ok(z.clone()));
    }
    if !root.is_file() {
        return None;
    }
    let z = std::fs::File::open(root).map_err(|e| e.to_string()).and_then(Zip::open);
    Some(match z {
        Ok(z) => {
            let z = std::sync::Arc::new(z);
            open.push((root.to_path_buf(), z.clone()));
            Ok(z)
        }
        Err(e) => Err(format!("{}: {e}", root.display())),
    })
}

/// The source of this run: `--baked-url`, else `M7_WORLD`, else a baked world in
/// `assets/world`. The online bricks are not among them unless their address was given: they
/// are read once the player chooses them on the globe (`side`).
#[cfg(not(target_arch = "wasm32"))]
pub fn source() -> Option<Source> {
    own_source(given().as_deref(), local_world())
}

fn own_source(given: Option<&str>, local: Option<PathBuf>) -> Option<Source> {
    choose_source(given, local, "")
}

/// The source given for this run: `--baked-url`, else `M7_WORLD`.
#[cfg(not(target_arch = "wasm32"))]
fn given() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    crate::cli::value(&args, "--baked-url").or_else(|| std::env::var("M7_WORLD").ok())
}

/// Why a source given (`--baked-url`, `M7_WORLD`) is not one this build reads: an address
/// or a folder naming another version's folder (`.../v10`), or a folder holding another
/// version's bricks and none of this build's. None when it may be read.
pub fn wrong_version(given: &str) -> Option<String> {
    let g = given.trim();
    let web = g.starts_with("http://") || g.starts_with("https://");
    // (the last part of the address, or of the folder's path by this system's rules: a
    // Windows path's `\`)
    let p = std::path::Path::new(g);
    let last = match web {
        true => g.trim_end_matches('/').rsplit('/').next().map(str::to_string),
        false => p.components().next_back().map(|c| c.as_os_str().to_string_lossy().to_string()),
    };
    if let Some(n) = last.filter(|n| is_version_folder(n) && n != FOLDER) {
        return Some(format!("{given} is the world's {n}/: this build reads {FOLDER}/"));
    }
    if web || holds_bricks(&version_root(p)) {
        return None;
    }
    let mut others: Vec<String> = std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| is_version_folder(n) && p.join(n).join("5").is_dir())
        .collect();
    others.sort();
    if others.is_empty() {
        // (the directories of an older version, in a folder of another name)
        return p.join("5").is_dir().then(|| format!("{given} holds a world of an older version: this build reads {FOLDER}/"));
    }
    Some(format!("{given} holds the world's {}/ and no {FOLDER}/: this build reads {FOLDER}/", others.join("/, ")))
}

/// A baked world beside the game: `assets/world` here, or next to (or above) the program, or
/// a package's (`Contents/Resources/world` of the app, `usr/share/7m/world`); the first holding
/// `v11/index.m7i`; its `v11`.
#[cfg(not(target_arch = "wasm32"))]
fn local_world() -> Option<PathBuf> {
    let mut c = vec![PathBuf::from("assets/world")];
    if let Ok(exe) = std::env::current_exe() {
        c.extend(
            exe.ancestors()
                .skip(1)
                .take(5)
                .map(|d| d.join("assets/world")),
        );
        c.extend(exe.ancestors().nth(2).map(|d| d.join("Resources/world")));
        c.extend(exe.ancestors().nth(2).map(|d| d.join("share/7m/world")));
    }
    baked_in(c)
}

/// The scene bricks of the first of `folders` that holds them (their index in its `v11`).
#[cfg(not(target_arch = "wasm32"))]
fn baked_in(folders: Vec<PathBuf>) -> Option<PathBuf> {
    folders.iter().map(|p| p.join(FOLDER)).find(|p| holds_bricks(p))
}

/// Whether a folder holds the scene bricks' index (an older version's has the same name).
pub fn holds_bricks(p: &std::path::Path) -> bool {
    std::fs::read(p.join(INDEX)).is_ok_and(|b| m7_scene::bricks::index_of(&b).is_ok())
}

/// The folder of scene bricks a local folder names: itself when it holds their index or its
/// name is a version's (`v11`), else the one in it (`DIR/v11`).
pub fn version_root(p: &std::path::Path) -> PathBuf {
    let named = p
        .file_name()
        .is_some_and(|n| is_version_folder(&n.to_string_lossy()));
    match named || holds_bricks(p) {
        true => p.to_path_buf(),
        false => p.join(FOLDER),
    }
}

/// The version folder an address names: itself when its last part is a version's folder
/// (`.../v11`), else its folder of scene bricks (a bucket's base: `BASE/v11`).
pub fn version_url(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    match b.rsplit('/').next().is_some_and(is_version_folder) {
        true => b.to_string(),
        false => format!("{b}/{FOLDER}"),
    }
}

/// The two sources the globe switches between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The folder or zip given to the run, else a baked world in `assets/world`.
    Local,
    /// The address given to the run, else the bucket `packaging/world.txt` names.
    Online,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Local => Side::Online,
            Side::Online => Side::Local,
        }
    }
}

/// Which side this run's own source is (`source`).
#[cfg(not(target_arch = "wasm32"))]
pub fn own_side() -> Side {
    side_of(source().as_ref())
}

fn side_of(source: Option<&Source>) -> Side {
    match source {
        Some(Source::Http(_)) => Side::Online,
        _ => Side::Local,
    }
}

/// The source of `side`, given this run's own: that one when it is of the side, else the
/// baked world beside the game (`local`) or the bucket of `list`.
fn source_of_side(side: Side, own: Option<Source>, local: Option<PathBuf>, list: &str) -> Option<Source> {
    match side {
        _ if own.is_some() && side_of(own.as_ref()) == side => own,
        Side::Local => local.map(Source::Folder),
        Side::Online => choose_source(None, None, list),
    }
}

/// The sources read beside this run's own: made when first asked for, kept for the run.
#[cfg(not(target_arch = "wasm32"))]
static BESIDE: std::sync::Mutex<Vec<std::sync::Arc<Fetcher>>> = std::sync::Mutex::new(Vec::new());

/// What reads `side`; making it asks nothing of the network. The online side's is made when
/// the player chooses it: before that, a run with no address given has no reader of an
/// address at all, and so asks no host.
#[cfg(not(target_arch = "wasm32"))]
pub fn side(side: Side) -> Result<std::sync::Arc<Fetcher>, String> {
    if source().is_some_and(|s| side_of(Some(&s)) == side) {
        return fetcher();
    }
    let source = source_of_side(side, source(), local_world(), LIST).ok_or(match side {
        Side::Local => "no bricks on this machine",
        Side::Online => "no address of online bricks",
    })?;
    let mut beside = BESIDE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(f) = beside.iter().find(|f| *f.source() == source) {
        return Ok(f.clone());
    }
    let f = std::sync::Arc::new(Fetcher::new(source, cache_folder(), CACHE_LIMIT));
    beside.push(f.clone());
    Ok(f)
}

/// The folder of the caches' version folders.
#[cfg(not(target_arch = "wasm32"))]
fn cache_folder() -> PathBuf {
    crate::paths::dirs().data.join("scenes").join("world")
}

/// The download whose cache `folder` is, if it is one's: what is read from it is to be
/// fetched (`Fetcher::get`), not only read.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetched_at(folder: &std::path::Path) -> Option<std::sync::Arc<Fetcher>> {
    let is = |f: &std::sync::Arc<Fetcher>| matches!(f.source(), Source::Http(_)) && f.home() == folder;
    if let Some(f) = fetcher().ok().filter(is) {
        return Some(f);
    }
    BESIDE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|f| is(f)).cloned()
}

/// A source read beside the run's own (the tests' own).
#[cfg(test)]
pub fn beside(f: Fetcher) {
    BESIDE.lock().unwrap().push(std::sync::Arc::new(f));
}

/// The version folder this run reads: the source's when it is a folder, the cache's when
/// it is a download.
#[cfg(not(target_arch = "wasm32"))]
pub fn home() -> Option<PathBuf> {
    fetcher().ok().map(|f| f.home())
}

/// Whether `folder` is the cache of a download (`fetched_at`).
#[cfg(not(target_arch = "wasm32"))]
pub fn is_fetched(folder: &std::path::Path) -> bool {
    fetched_at(folder).is_some()
}

/// Of a download's cache, whether a directory was taken from it because the network did not
/// answer (the world may be out of date); None: `folder` is no download's.
#[cfg(not(target_arch = "wasm32"))]
pub fn download_at(folder: &std::path::Path) -> Option<bool> {
    fetched_at(folder).map(|f| f.out_of_date())
}

/// Whether this run's own source has a world to open: a folder with its index, a zip that
/// opens, or an address given for the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn ready() -> bool {
    fetcher().is_ok_and(|f| match f.source() {
        Source::Zip(file) => zip(file).is_some_and(|z| z.is_ok()),
        Source::Http(_) => true,
        Source::Folder(root) => holds_bricks(root),
    })
}

/// Why there is no world to open: the source given is refused, or none is known.
#[cfg(not(target_arch = "wasm32"))]
pub fn no_world() -> String {
    fetcher().err().unwrap_or_else(|| "no world".into())
}

/// Places known to be in the world (latitude, longitude): the world areas' own points
/// (`m7_scene::bake::spec::WORLD`).
pub fn seeds() -> Vec<[f64; 2]> {
    m7_scene::bake::spec::WORLD
        .iter()
        .map(|a| a.latlon)
        .collect()
}

/// A directory's name under the version folder.
pub fn directory_name(c: Cell) -> String {
    format!("{}/{}.m7t", c.level, c.token())
}

#[cfg(not(target_arch = "wasm32"))]
fn fetcher() -> Result<std::sync::Arc<Fetcher>, String> {
    static F: std::sync::OnceLock<Result<std::sync::Arc<Fetcher>, String>> = std::sync::OnceLock::new();
    F.get_or_init(|| {
        if let Some(e) = given().as_deref().and_then(wrong_version) {
            return Err(e);
        }
        let source = source().ok_or("no bricks on this machine: put a baked world in assets/world, or give a folder or a zip of scene bricks with --baked-url; or choose the online ones on the globe (M, then Space)")?;
        Ok(std::sync::Arc::new(Fetcher::new(source, cache_folder(), CACHE_LIMIT)))
    })
    .clone()
}

/// The web build has no world store yet: what the store asks beyond `get` is not there.
#[cfg(target_arch = "wasm32")]
mod no_store {
    use super::*;
    pub fn home() -> Option<PathBuf> {
        None
    }
    pub fn is_fetched(_: &std::path::Path) -> bool {
        false
    }
    pub fn download_at(_: &std::path::Path) -> Option<bool> {
        None
    }
    pub fn ready() -> bool {
        false
    }
    pub fn no_world() -> String {
        NOT.into()
    }
    pub fn source() -> Option<Source> {
        None
    }
    pub fn own_side() -> Side {
        side_of(None)
    }
}
#[cfg(target_arch = "wasm32")]
#[allow(unused_imports)]
pub use no_store::*;

#[cfg(target_arch = "wasm32")]
#[allow(unused_imports)] // (called by the world store once it runs in the browser)
pub use web::{get, is_pending};

/// An object's name under the version folder, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub level: u8,
    pub token: String,
    /// The checksum in the name (none for a directory, level 5).
    pub sum: Option<u64>,
    pub kind: ObjKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObjKind {
    /// `5/<token>.m7t`
    Directory,
    /// `9/<token>.<sum>.far.m7m`
    Far,
    /// `11/<token>.<sum>.mid.m7m`
    Mid,
    /// `13/<token>.<sum>.m7t`
    Tile,
    /// `15/<token>.<sum>.low.m7m`
    ChunkLow,
    /// `15/<token>.<sum>.full.m7m`
    ChunkFull,
    /// `9|11|13/<token>.<sum>.top.m7p`: a cell's picture from above (`m7_scene::topview`).
    Top,
    /// `5/<token>.top.m7l`: the pictures of a directory's cells (a fixed name, as the
    /// directory's).
    TopList,
    /// `index.m7i`: every directory of the folder (`m7_scene::world::WorldIndex`; a fixed
    /// name, as a directory's).
    Index,
}

impl Name {
    /// `<level>/<token>[.<sum>][.<kind>].<ext>`, nothing else: no other folder, no `..`.
    pub fn parse(rel: &str) -> Result<Name, String> {
        let bad = || format!("{rel:?} is not a world object's name");
        if rel == m7_scene::world::INDEX_NAME {
            return Ok(Name {
                level: 0,
                token: "index".into(),
                sum: None,
                kind: ObjKind::Index,
            });
        }
        let (level, file) = rel.split_once('/').ok_or_else(bad)?;
        let level: u8 = match level {
            "5" | "9" | "11" | "13" | "15" => level.parse().unwrap(),
            _ => return Err(bad()),
        };
        let parts: Vec<&str> = file.split('.').collect();
        let kind = match (level, parts.as_slice()) {
            (5, [_, "m7t"]) => ObjKind::Directory,
            (5, [_, "top", "m7l"]) => ObjKind::TopList,
            (9 | 11 | 13, [_, _, "top", "m7p"]) => ObjKind::Top,
            (9, [_, _, "far", "m7m"]) => ObjKind::Far,
            (11, [_, _, "mid", "m7m"]) => ObjKind::Mid,
            (13, [_, _, "m7t"]) => ObjKind::Tile,
            (15, [_, _, "low", "m7m"]) => ObjKind::ChunkLow,
            (15, [_, _, "full", "m7m"]) => ObjKind::ChunkFull,
            _ => return Err(bad()),
        };
        let hex = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        let token = parts[0];
        if !hex(token) || token.len() > 16 {
            return Err(bad());
        }
        let sum = match kind {
            ObjKind::Directory | ObjKind::TopList => None,
            _ if parts[1].len() == 16 && hex(parts[1]) => {
                Some(u64::from_str_radix(parts[1], 16).unwrap())
            }
            _ => return Err(bad()),
        };
        Ok(Name {
            level,
            token: token.to_string(),
            sum,
            kind,
        })
    }
}

/// A body followed by the FNV-1a 64 of the rest, as scene files and picture objects end:
/// that checksum, if the body matches it.
fn sealed_sum(b: &[u8]) -> Option<u64> {
    let (body, tail) = b.split_at_checked(b.len().checked_sub(8)?)?;
    let sum = u64::from_le_bytes(tail.try_into().ok()?);
    (m7_scene::format::fnv1a(body) == sum).then_some(sum)
}

/// Whether `bytes` are the object `name` says: whole, and with the checksum in its name.
/// A picture object (`.m7m`) ends with its checksum; a scene object (`.m7t`) is checked
/// inside, on the scene file it holds; a picture from above and a list of them end with
/// theirs. A directory's name and a list's carry no checksum: they are only checked to be
/// whole, with every area's part in them (`m7_scene::world::AreaParts`).
pub fn verify(name: &Name, bytes: &[u8]) -> Result<(), String> {
    let sealed_as = |magic: &[u8]| {
        bytes
            .starts_with(magic)
            .then(|| sealed_sum(bytes))
            .flatten()
    };
    let got = match name.kind {
        ObjKind::Tile => m7_scene::world::object_scene_file(bytes)
            .ok()
            .and_then(|f| sealed_sum(&f)),
        ObjKind::Directory | ObjKind::TopList => {
            // (a bare one, an area's first bake's, is its area's one part)
            let bare = !bytes.starts_with(m7_scene::world::AREAS_MAGIC);
            let parts = m7_scene::world::AreaParts::any(bytes)
                .map_err(|e| format!("damaged or truncated ({e})"))?;
            for (area, part) in &parts.parts {
                let whole = match name.kind {
                    ObjKind::Directory => m7_scene::world::object_scene_file(part)
                        .ok()
                        .and_then(|f| sealed_sum(&f))
                        .is_some(),
                    _ => TopList::from_bytes(part).is_ok(),
                };
                if !whole {
                    return Err(format!("damaged or truncated (the part of {area})"));
                }
            }
            match (bare, name.kind) {
                (true, ObjKind::Directory) => m7_scene::world::object_scene_file(bytes).ok().and_then(|f| sealed_sum(&f)),
                _ => sealed_sum(bytes),
            }
        }
        ObjKind::Index => m7_scene::world::WorldIndex::from_bytes(bytes).ok().and_then(|_| sealed_sum(bytes)),
        ObjKind::Top => sealed_as(m7_scene::topview::MAGIC),
        _ => sealed_as(m7_scene::meshfile::MAGIC),
    };
    match (got, name.sum) {
        (None, _) => Err("damaged or truncated".into()),
        (Some(g), Some(want)) if g != want => {
            Err(format!("checksum {g:016x}, its name says {want:016x}"))
        }
        _ => Ok(()),
    }
}

/// Where the objects come from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A version folder on this disk (holding `5/`, `9/`, ...).
    Folder(PathBuf),
    /// A zip of scene bricks on this disk.
    Zip(PathBuf),
    /// The `http(s)://` address of a version folder.
    Http(String),
}

/// The source: `given` when set (`--baked-url`, else `M7_WORLD`: a folder, a zip of scene
/// bricks or an `http(s)://` address), else `local` (a baked world beside the game: its version folder),
/// else the `base = URL` line of `packaging/world.txt`; an address or a folder in its
/// version folder (`version_url`, `version_root`).
pub fn choose_source(given: Option<&str>, local: Option<PathBuf>, list: &str) -> Option<Source> {
    let http = |s: &str| Source::Http(version_url(s));
    match given.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if s.starts_with("http://") || s.starts_with("https://") => Some(http(s)),
        Some(s) if std::path::Path::new(s).is_file() => Some(Source::Zip(s.into())),
        Some(s) => Some(Source::Folder(version_root(std::path::Path::new(s)))),
        None if local.is_some() => local.map(Source::Folder),
        None => list
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("base")?
                    .trim_start()
                    .strip_prefix('=')
                    .map(str::trim)
            })
            .filter(|s| !s.is_empty())
            .map(http),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::Fetcher;

/// The tests' own guard on the one place a host is asked: every address is noted, and one
/// outside this machine is refused, so that no test reaches a host.
#[cfg(test)]
pub mod asked {
    use std::sync::Mutex;

    static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub(super) fn allow(url: &str) -> Result<(), String> {
        if url.starts_with("http://127.0.0.1:") {
            return Ok(());
        }
        ASKED.lock().unwrap().push(url.into());
        Err(format!("{url}: no test asks a host"))
    }

    /// The addresses of other machines asked for so far, in order.
    pub fn hosts() -> Vec<String> {
        ASKED.lock().unwrap().clone()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::collections::HashSet;
    use std::path::Path;
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, SystemTime};

    /// Downloads and the cache. One per run (`get`); the tests make their own.
    pub struct Fetcher {
        source: Source,
        /// The cache's version folder (`<user data>/scenes/world/v11`): one folder per
        /// format, so a game of another format keeps its own.
        cache: PathBuf,
        /// Bytes the cache is kept under.
        limit: u64,
        /// The pauses between tries of one object (three tries).
        pub(super) waits: Vec<Duration>,
        agent: ureq::Agent,
        state: Mutex<State>,
        /// Downloads under way (at most `DOWNLOADS`).
        busy: (Mutex<usize>, Condvar),
    }

    #[derive(Default)]
    struct State {
        /// Objects asked for in this run: never deleted to make room.
        used: HashSet<String>,
        /// Fixed names (directories, lists, the index) already asked of the network in this run.
        dirs: HashSet<String>,
        /// The cache's size, once counted [bytes].
        total: Option<u64>,
        /// The size at which the cache is trimmed next: the limit, or more when the last trim
        /// could not get under it (everything left was used in this run).
        trim_at: Option<u64>,
        out_of_date: bool,
    }

    enum Got {
        Body(Vec<u8>, Option<String>),
        NotModified,
    }

    enum Fail {
        /// Worth another try (no connection, a cut transfer, a server error, damaged bytes).
        Again(String),
        /// Not (the server says the object is not there, or not to be had).
        Final(String),
    }

    impl Fetcher {
        /// `cache`: the folder holding the cache's version folders.
        pub fn new(source: Source, cache: PathBuf, limit: u64) -> Fetcher {
            // (one folder a version, named by the address: another version's stays as it is)
            let cache = cache.join(match &source {
                Source::Http(b) => b.trim_end_matches('/').rsplit('/').next().filter(|n| is_version_folder(n)).unwrap_or(FOLDER).to_string(),
                Source::Folder(p) => p.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| is_version_folder(n)).unwrap_or(FOLDER.into()),
                Source::Zip(_) => FOLDER.to_string(),
            });
            let tls = ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::WebPki)
                .build();
            let agent = ureq::Agent::config_builder()
                .tls_config(tls)
                .timeout_connect(Some(Duration::from_secs(10)))
                .timeout_global(Some(Duration::from_secs(30)))
                .http_status_as_error(false)
                .user_agent(format!("7m/{}", env!("CARGO_PKG_VERSION")))
                .build()
                .new_agent();
            Fetcher {
                source,
                cache,
                limit,
                waits: vec![Duration::from_secs(1), Duration::from_secs(2)],
                agent,
                state: Mutex::default(),
                busy: (Mutex::new(0), Condvar::new()),
            }
        }

        /// An object's bytes by its name under the version folder, checked.
        pub fn get(&self, rel: &str) -> Result<Vec<u8>, String> {
            if let Source::Zip(file) = &self.source {
                return zip(file).ok_or_else(|| format!("{}: not there any more", file.display()))??.read(rel);
            }
            if self.cache.ends_with(m7_scene::bricks::FOLDER) {
                return self.get_brick(rel);
            }
            let name = Name::parse(rel)?;
            let base = match &self.source {
                // (the bake's folder, checked when it was written: not inflated again here)
                Source::Folder(root) => {
                    return std::fs::read(root.join(rel))
                        .map_err(|e| format!("{rel}: {e}"))
                }
                Source::Zip(_) => unreachable!("read above"),
                Source::Http(base) => base,
            };
            let file = self.cache.join(rel);
            // (a fixed name: asked once a run, with the ETag it was last given)
            if name.sum.is_none() {
                return self.directory(base, rel, &name, &file);
            }
            if let Ok(b) = std::fs::read(&file) {
                self.used(rel, &file);
                return Ok(b);
            }
            match self.download(base, rel, &name, None)? {
                Got::Body(b, _) => {
                    self.store(rel, &file, &b)?;
                    Ok(b)
                }
                Got::NotModified => Err(format!("{rel}: 304 to a plain request")),
            }
        }

        /// A scene brick's object, list or index (`v11/`, `world_bricks`) by its name, from
        /// the address: an object (its checksum in its name) from the cache when it is there,
        /// else downloaded and checked; the lists and the index (fixed names) asked once a
        /// run, the cache's copy used when the address does not answer. The globe's pictures
        /// (`topview`) are objects like the others and their lists asked as the places are:
        /// a folder may have none.
        fn get_brick(&self, rel: &str) -> Result<Vec<u8>, String> {
            use m7_scene::bricks;
            let named = bricks::parse_path(rel);
            let of_five = |end: &str| rel.strip_prefix(&format!("{}/5/", bricks::OSM)).and_then(|t| t.strip_suffix(end)).and_then(Cell::from_token).is_some_and(|c| c.level == bricks::LIST_LEVEL);
            let (places, tops) = (of_five(".places"), of_five(".top.m7l"));
            let picture = picture_of(rel);
            let fixed = rel == bricks::INDEX || places || tops || of_five(".list");
            if named.is_none() && picture.is_none() && !fixed {
                return Err(format!("{rel:?} is not a scene brick's name"));
            }
            let base = match &self.source {
                Source::Folder(root) => return std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}")),
                Source::Zip(_) => unreachable!("read in `get`"),
                Source::Http(base) => base,
            };
            let file = self.cache.join(rel);
            // (asked once a run; and once the address has not answered, the cache's lists are
            // taken at once: each would wait out its tries)
            let asked = fixed && {
                let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
                s.dirs.contains(rel) || s.out_of_date
            };
            let good = |b: &[u8]| match named {
                Some((kind, c, sum)) => bricks::Object::checksum(b) == sum && bricks::Object::from_bytes(b).is_ok_and(|o| o.kind == kind && o.cell == c),
                None if rel == bricks::INDEX => bricks::index_of(b).is_ok(),
                None if places => m7_scene::places::List::from_bytes(b).is_ok(),
                None if tops => TopList::from_bytes(b).is_ok(),
                None if picture.is_some() => picture.is_some_and(|(c, sum)| b.len() > 8 && TopPicture::checksum(b) == sum && TopPicture::from_bytes(b).is_ok_and(|p| p.cell == c)),
                None => bricks::List::from_bytes(b).is_ok(),
            };
            if !fixed || asked {
                if let Ok(b) = std::fs::read(&file) {
                    // (an object kept damaged is deleted and fetched again)
                    if fixed || good(&b) {
                        self.used(rel, &file);
                        return Ok(b);
                    }
                    let _ = std::fs::remove_file(&file);
                }
            }
            let url = format!("{base}/{rel}");
            let mut last = String::new();
            // (places are asked for once: without them the headers' are there; and so are the
            // pictures' lists: without them the bricks are shown plain)
            let spare = places || tops;
            let waits = if spare { &[][..] } else { &self.waits[..] };
            for k in 0..=waits.len() {
                if k > 0 {
                    std::thread::sleep(waits[k - 1]);
                }
                let got = {
                    let _slot = self.slot();
                    self.ask(&url, None)
                };
                match got {
                    Ok(Got::Body(b, _)) if good(&b) => {
                        self.store(rel, &file, &b)?;
                        if fixed {
                            self.state.lock().unwrap_or_else(|e| e.into_inner()).dirs.insert(rel.to_string());
                        }
                        return Ok(b);
                    }
                    Ok(Got::Body(..)) => last = "damaged or not the object named".into(),
                    Ok(Got::NotModified) => last = "304 to a plain request".into(),
                    Err(Fail::Final(e)) => {
                        last = e;
                        break;
                    }
                    Err(Fail::Again(e)) => last = e,
                }
            }
            // (a list or the index the address does not give: the cache's, if any; an address
            // that says it has no places or pictures has none, whatever another left in the cache)
            if spare && last == "HTTP 404" {
                let _ = std::fs::remove_file(&file);
            } else if fixed {
                if let Some(b) = std::fs::read(&file).ok().filter(|b| good(b)) {
                    bevy::log::warn!("world: {rel}: {last}; using the cached copy: the world may be out of date");
                    // (tried once: one miss does not say the address is gone)
                    self.state.lock().unwrap_or_else(|e| e.into_inner()).out_of_date |= !spare;
                    return Ok(b);
                }
            }
            Err(format!("{rel}: {last}"))
        }

        pub fn source(&self) -> &Source {
            &self.source
        }

        /// The version folder this reads: the source's, or the cache's.
        pub fn home(&self) -> PathBuf {
            match &self.source {
                Source::Folder(root) | Source::Zip(root) => root.clone(),
                Source::Http(_) => self.cache.clone(),
            }
        }

        /// Whether an object is at hand without the network.
        pub fn has(&self, rel: &str) -> bool {
            match &self.source {
                Source::Zip(file) => zip(file).is_some_and(|z| z.is_ok_and(|z| z.has(rel))),
                _ => self.home().join(rel).is_file(),
            }
        }

        /// The last `n` bytes of an object: of its file when it is at hand, else asked of
        /// the server alone (a range request; the object is neither checked nor cached: for
        /// what an object says at its end, the children a far or mid object lists).
        pub fn tail(&self, rel: &str, n: usize) -> Result<Vec<u8>, String> {
            use std::io::{Read, Seek, SeekFrom};
            Name::parse(rel)?;
            let file = self.home().join(rel);
            match std::fs::File::open(&file) {
                Ok(mut f) => {
                    let len = f.metadata().map_err(|e| format!("{rel}: {e}"))?.len();
                    let n = (n as u64).min(len);
                    let mut b = vec![0u8; n as usize];
                    f.seek(SeekFrom::End(-(n as i64)))
                        .and_then(|_| f.read_exact(&mut b))
                        .map_err(|e| format!("{rel}: {e}"))?;
                    Ok(b)
                }
                Err(e) => match &self.source {
                    Source::Folder(_) | Source::Zip(_) => Err(format!("{rel}: {e}")),
                    Source::Http(base) => {
                        let url = format!("{base}/{rel}");
                        let mut last = String::new();
                        for k in 0..=self.waits.len() {
                            if k > 0 {
                                std::thread::sleep(self.waits[k - 1]);
                            }
                            let got = {
                                let _slot = self.slot();
                                self.ask_tail(&url, n)
                            };
                            match got {
                                Ok(b) => return Ok(b),
                                Err(Fail::Final(e)) => return Err(format!("{rel}: {e}")),
                                Err(Fail::Again(e)) => last = e,
                            }
                        }
                        Err(format!("{rel}: {last} ({} tries)", self.waits.len() + 1))
                    }
                },
            }
        }

        fn ask_tail(&self, url: &str, n: usize) -> Result<Vec<u8>, Fail> {
            let mut resp = self.call(url, Some(("Range", &format!("bytes=-{n}"))))?;
            match resp.status().as_u16() {
                // (206: the range; 200: a server that sends the whole object anyway)
                200 | 206 => {
                    let b = resp
                        .body_mut()
                        .with_config()
                        .limit(MAX_OBJECT)
                        .read_to_vec()
                        .map_err(|e| Fail::Again(e.to_string()))?;
                    Ok(b[b.len().saturating_sub(n)..].to_vec())
                }
                s @ (408 | 429 | 500..) => Err(Fail::Again(format!("HTTP {s}"))),
                s => Err(Fail::Final(format!("HTTP {s}"))),
            }
        }

        /// The directories that exist, with their objects' bytes, sorted by cell.
        ///
        /// From a folder: those in it. From a download, which cannot be listed: found by
        /// name from `seeds` (latitude, longitude of places known to be in the world): each
        /// seed's level-5 cell, then the neighbours of every directory found, until none is
        /// new; a neighbour that is not there answers 404, and any other failure of a
        /// neighbour is logged and taken as none. Without the network (a seed's directory
        /// came from the cache): the directories in the cache, as found before.
        pub fn directories(&self, seeds: &[[f64; 2]]) -> Result<Vec<(Cell, Vec<u8>)>, String> {
            use std::collections::{BTreeMap, BTreeSet};
            let dir = self.home().join("5");
            let in_folder = |found: &mut BTreeMap<Cell, Vec<u8>>| {
                for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    let cell = name
                        .strip_suffix(".m7t")
                        .and_then(Cell::from_token)
                        .filter(|c| c.level == 5);
                    if let (Some(c), Ok(b)) = (cell, std::fs::read(e.path())) {
                        found.entry(c).or_insert(b);
                    }
                }
            };
            let mut found: BTreeMap<Cell, Vec<u8>> = BTreeMap::new();
            // (scene bricks have no directories: as a folder of them, none)
            if self.cache.ends_with(m7_scene::bricks::FOLDER) || matches!(self.source, Source::Zip(_)) {
                return Err(format!("{}: no directory", dir.display()));
            }
            if matches!(self.source, Source::Folder(_)) {
                in_folder(&mut found);
                return match found.is_empty() {
                    true => Err(format!("{}: no directory", dir.display())),
                    false => Ok(found.into_iter().collect()),
                };
            }
            // The folder's index names them all (a new area's too); without one (a folder
            // published before it), the walk from the seeds below.
            match self.get(m7_scene::world::INDEX_NAME).and_then(|b| m7_scene::world::WorldIndex::from_bytes(&b)) {
                Ok(index) => {
                    let got: Vec<(Cell, Result<Vec<u8>, String>)> = std::thread::scope(|sc| {
                        let asks: Vec<_> = index
                            .dirs
                            .iter()
                            .map(|&c| sc.spawn(move || (c, self.get(&directory_name(c)))))
                            .collect();
                        asks.into_iter().map(|h| h.join().unwrap()).collect()
                    });
                    let mut first_error = None;
                    for (c, r) in got {
                        match r {
                            Ok(b) => {
                                found.insert(c, b);
                            }
                            Err(e) => {
                                bevy::log::warn!("world: {e}: a directory the index names, left out");
                                first_error = first_error.or(Some(e));
                            }
                        }
                    }
                    return match found.is_empty() {
                        true => Err(first_error.unwrap_or_else(|| "the world's index names no directory".into())),
                        false => Ok(found.into_iter().collect()),
                    };
                }
                Err(e) if e.contains("HTTP 404") => {}
                Err(e) => bevy::log::warn!("world: its index: {e}; its directories are looked for by place"),
            }
            let mut asked: BTreeSet<Cell> = BTreeSet::new();
            let mut wave: Vec<Cell> = Vec::new();
            let mut first_error = None;
            for s in seeds {
                let c = Cell::of_latlon(s[0], s[1], 5);
                if !asked.insert(c) {
                    continue;
                }
                match self.get(&directory_name(c)) {
                    Ok(b) => {
                        found.insert(c, b);
                        wave.push(c);
                    }
                    Err(e) => first_error = first_error.or(Some(e)),
                }
            }
            if found.is_empty() {
                return Err(first_error.unwrap_or_else(|| "no place of the world is known".into()));
            }
            if self.out_of_date() {
                in_folder(&mut found);
                return Ok(found.into_iter().collect());
            }
            while !wave.is_empty() {
                let next: Vec<Cell> = wave
                    .iter()
                    .flat_map(|c| c.neighbours().into_iter().flatten())
                    .filter(|c| asked.insert(*c))
                    .collect();
                let got: Vec<(Cell, Result<Vec<u8>, String>)> = std::thread::scope(|sc| {
                    let asks: Vec<_> = next
                        .iter()
                        .map(|&c| sc.spawn(move || (c, self.get(&directory_name(c)))))
                        .collect();
                    asks.into_iter().map(|h| h.join().unwrap()).collect()
                });
                wave.clear();
                for (c, r) in got {
                    match r {
                        Ok(b) => {
                            found.insert(c, b);
                            wave.push(c);
                        }
                        Err(e) if e.contains("HTTP 404") => {}
                        Err(e) => bevy::log::warn!("world: {e}; taken as no directory there"),
                    }
                }
            }
            Ok(found.into_iter().collect())
        }

        /// Whether the index, a list or a directory came from the cache because the network did not answer.
        pub fn out_of_date(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .out_of_date
        }

        fn directory(
            &self,
            base: &str,
            rel: &str,
            name: &Name,
            file: &Path,
        ) -> Result<Vec<u8>, String> {
            let cached = std::fs::read(file).ok();
            let asked = self
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .dirs
                .contains(rel);
            if let (true, Some(b)) = (asked, &cached) {
                self.used(rel, file);
                return Ok(b.clone());
            }
            let tag_file = tag_path(file);
            let tag = cached
                .as_ref()
                .and_then(|_| std::fs::read_to_string(&tag_file).ok());
            let got = self.download(base, rel, name, tag.as_deref());
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .dirs
                .insert(rel.to_string());
            match (got, cached) {
                (Ok(Got::Body(b, tag)), _) => {
                    self.store(rel, file, &b)?;
                    match tag {
                        Some(t) => std::fs::write(&tag_file, t)
                            .map_err(|e| format!("{}: {e}", tag_file.display()))?,
                        None => {
                            let _ = std::fs::remove_file(&tag_file);
                        }
                    }
                    Ok(b)
                }
                (Ok(Got::NotModified), Some(b)) => {
                    self.used(rel, file);
                    Ok(b)
                }
                (Ok(Got::NotModified), None) => Err(format!("{rel}: 304 without a cached copy")),
                (Err(e), Some(b)) => {
                    bevy::log::warn!(
                        "world: {e}; using the cached {rel}: the world may be out of date"
                    );
                    self.state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .out_of_date = true;
                    self.used(rel, file);
                    Ok(b)
                }
                (Err(e), None) => Err(e),
            }
        }

        /// Download and check, with the tries; one of `DOWNLOADS` slots held per try.
        fn download(
            &self,
            base: &str,
            rel: &str,
            name: &Name,
            tag: Option<&str>,
        ) -> Result<Got, String> {
            let url = format!("{base}/{rel}");
            let mut last = String::new();
            for k in 0..=self.waits.len() {
                if k > 0 {
                    std::thread::sleep(self.waits[k - 1]);
                }
                let got = {
                    let _slot = self.slot();
                    self.ask(&url, tag)
                };
                match got {
                    Ok(Got::Body(b, t)) => match verify(name, &b) {
                        Ok(()) => return Ok(Got::Body(b, t)),
                        Err(e) => last = e,
                    },
                    Ok(Got::NotModified) => return Ok(Got::NotModified),
                    Err(Fail::Final(e)) => return Err(format!("{rel}: {e}")),
                    Err(Fail::Again(e)) => last = e,
                }
            }
            Err(format!("{rel}: {last} ({} tries)", self.waits.len() + 1))
        }

        /// The one place the game asks a host for anything.
        fn call(&self, url: &str, header: Option<(&str, &str)>) -> Result<ureq::http::Response<ureq::Body>, Fail> {
            #[cfg(test)]
            asked::allow(url).map_err(Fail::Final)?;
            let req = self.agent.get(url);
            let req = match header {
                Some((name, value)) => req.header(name, value),
                None => req,
            };
            req.call().map_err(|e| Fail::Again(e.to_string()))
        }

        fn ask(&self, url: &str, tag: Option<&str>) -> Result<Got, Fail> {
            let mut resp = self.call(url, tag.map(|t| ("If-None-Match", t)))?;
            match resp.status().as_u16() {
                200 => {
                    let tag = resp
                        .headers()
                        .get("etag")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    let b = resp
                        .body_mut()
                        .with_config()
                        .limit(MAX_OBJECT)
                        .read_to_vec()
                        .map_err(|e| Fail::Again(e.to_string()))?;
                    Ok(Got::Body(b, tag))
                }
                304 => Ok(Got::NotModified),
                s @ (408 | 429 | 500..) => Err(Fail::Again(format!("HTTP {s}"))),
                s => Err(Fail::Final(format!("HTTP {s}"))),
            }
        }

        fn slot(&self) -> Slot<'_> {
            let (n, cv) = &self.busy;
            let mut n = n.lock().unwrap_or_else(|e| e.into_inner());
            while *n >= DOWNLOADS {
                n = cv.wait(n).unwrap_or_else(|e| e.into_inner());
            }
            *n += 1;
            Slot(&self.busy)
        }

        /// Into the cache: written as `.part` beside its place, then renamed (two writers of
        /// one object each have their own `.part`; the second rename puts the same bytes).
        fn store(&self, rel: &str, file: &Path, b: &[u8]) -> Result<(), String> {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let err = |e: std::io::Error| format!("{}: {e}", file.display());
            // Used before it is in place: a trim in another thread must not take it.
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .used
                .insert(rel.to_string());
            std::fs::create_dir_all(file.parent().unwrap()).map_err(err)?;
            let part = PathBuf::from(format!(
                "{}.{}-{}.part",
                file.display(),
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let put = std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, file));
            if let Err(e) = put {
                let _ = std::fs::remove_file(&part);
                return Err(err(e));
            }
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let total = match s.total {
                Some(t) => t + b.len() as u64,
                None => self.count(),
            };
            s.total = Some(total);
            // Trimmed to 95 % of the limit, so that not every object stored scans the cache.
            let slack = self.limit / 20;
            if total > s.trim_at.unwrap_or(self.limit) {
                let after = self.trim(&s.used, self.limit - slack);
                s.total = Some(after);
                s.trim_at = Some(if after > self.limit {
                    after + slack
                } else {
                    self.limit
                });
            }
            Ok(())
        }

        /// Used in this run: spared, and marked as used now.
        fn used(&self, rel: &str, file: &Path) {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .used
                .insert(rel.to_string());
            if let Ok(f) = std::fs::File::options().append(true).open(file) {
                let _ = f.set_modified(SystemTime::now());
            }
        }

        /// The cache's objects: (name under the version folder, path, size, last used), at
        /// any depth (`v10` keeps them two deep, `v11` three: `osm/11/...`). `.part` files
        /// an hour old are left over from a run that stopped and are deleted. In a `v11`
        /// cache only the objects named by checksum count: the index, the lists and the
        /// licences stay.
        fn files(&self) -> Vec<(String, PathBuf, u64, SystemTime)> {
            let bricks = self.cache.ends_with(m7_scene::bricks::FOLDER);
            let mut out = Vec::new();
            let mut dirs = vec![(self.cache.clone(), String::new())];
            while let Some((dir, under)) = dirs.pop() {
                for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let (p, Ok(m)) = (e.path(), e.metadata()) else {
                        continue;
                    };
                    let rel = format!("{under}{}", e.file_name().to_string_lossy());
                    if m.is_dir() {
                        dirs.push((p, format!("{rel}/")));
                        continue;
                    }
                    let t = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    if rel.ends_with(".part") {
                        if t.elapsed().is_ok_and(|a| a > Duration::from_secs(3600)) {
                            let _ = std::fs::remove_file(&p);
                        }
                        continue;
                    }
                    if rel.ends_with(".etag") || under.is_empty() || (bricks && m7_scene::bricks::parse_path(&rel).is_none() && picture_of(&rel).is_none()) {
                        continue;
                    }
                    out.push((rel, p, m.len(), t));
                }
            }
            out
        }

        pub(super) fn count(&self) -> u64 {
            self.files().iter().map(|f| f.2).sum()
        }

        /// Delete the files used longest ago, not used in this run, until the cache holds at
        /// most `to` bytes; its size after.
        pub(super) fn trim(&self, used: &HashSet<String>, to: u64) -> u64 {
            let mut files = self.files();
            let mut total: u64 = files.iter().map(|f| f.2).sum();
            files.sort_by_key(|f| f.3);
            for (rel, p, len, _) in files {
                if total <= to {
                    break;
                }
                if used.contains(&rel) {
                    continue;
                }
                if std::fs::remove_file(&p).is_ok() {
                    let _ = std::fs::remove_file(tag_path(&p));
                    total -= len;
                }
            }
            total
        }
    }

    /// A directory's last ETag, beside it.
    fn tag_path(file: &Path) -> PathBuf {
        PathBuf::from(format!("{}.etag", file.display()))
    }

    struct Slot<'a>(&'a (Mutex<usize>, Condvar));

    impl Drop for Slot<'_> {
        fn drop(&mut self) {
            *self.0 .0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
            self.0 .1.notify_one();
        }
    }
}

/// The web build: `get` never blocks. It hands over an object that has arrived; otherwise it
/// asks the browser for it (`fetch`, the browser's HTTP cache honouring the bucket's
/// Cache-Control) and answers an error `is_pending` says is only a wait: ask again on a
/// later frame. *Compiled, not run: the world store does not run in the browser yet.*
#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    const PENDING: &str = "on its way";

    enum Slot {
        Pending,
        Ready(Vec<u8>),
        Failed(String),
    }

    thread_local! {
        static OBJECTS: RefCell<HashMap<String, Slot>> = RefCell::new(HashMap::new());
    }

    /// Whether `get`'s error only means the object has not arrived yet.
    pub fn is_pending(e: &str) -> bool {
        e.ends_with(PENDING)
    }

    pub fn get(rel: &str) -> Result<Vec<u8>, String> {
        let name = Name::parse(rel)?;
        let Some(Source::Http(base)) = choose_source(None, None, LIST) else {
            return Err("no world source: packaging/world.txt names no bucket".into());
        };
        OBJECTS.with(|o| {
            let mut o = o.borrow_mut();
            match o.remove(rel) {
                Some(Slot::Ready(b)) => return Ok(b),
                Some(Slot::Failed(e)) => return Err(e),
                Some(Slot::Pending) => {}
                None => {
                    let (rel, url) = (rel.to_string(), format!("{base}/{rel}"));
                    wasm_bindgen_futures::spawn_local(async move {
                        let got = fetch(&url).await.and_then(|b| verify(&name, &b).map(|_| b));
                        let slot = match got {
                            Ok(b) => Slot::Ready(b),
                            Err(e) => Slot::Failed(format!("{rel}: {e}")),
                        };
                        OBJECTS.with(|o| o.borrow_mut().insert(rel, slot));
                    });
                }
            }
            o.insert(rel.to_string(), Slot::Pending);
            Err(format!("{rel}: {PENDING}"))
        })
    }

    async fn fetch(url: &str) -> Result<Vec<u8>, String> {
        let err = |v: wasm_bindgen::JsValue| v.as_string().unwrap_or_else(|| format!("{v:?}"));
        let window = web_sys::window().ok_or("no window")?;
        let resp: web_sys::Response = JsFuture::from(window.fetch_with_str(url))
            .await
            .map_err(err)?
            .dyn_into()
            .map_err(err)?;
        if !resp.ok() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let buf = JsFuture::from(resp.array_buffer().map_err(err)?)
            .await
            .map_err(err)?;
        Ok(js_sys::Uint8Array::new(&buf).to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_scene::format::fnv1a;
    use m7_scene::world::AreaParts;
    use std::collections::{HashMap, VecDeque};
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// What the test server answers for a path, in turn (the last one repeats).
    #[derive(Clone)]
    enum Reply {
        /// 200 with these bytes and this ETag (304 when the request's If-None-Match is it).
        Body(Vec<u8>, Option<String>),
        /// 200 announcing the whole length, then half the bytes and the connection closed.
        Cut(Vec<u8>),
        Status(u16),
    }

    #[derive(Default)]
    struct Log {
        hits: HashMap<String, usize>,
        if_none_match: Vec<(String, Option<String>)>,
        /// Requests taken whose answer still lacks its last byte: each of them has its
        /// client waiting. And the most of them at once.
        open: usize,
        most_open: usize,
    }

    /// A plain HTTP/1.1 server on 127.0.0.1 for the tests.
    struct Server {
        base: String,
        routes: Arc<Mutex<HashMap<String, VecDeque<Reply>>>>,
        log: Arc<Mutex<Log>>,
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Server {
        fn start() -> Server {
            Server::serving(None)
        }
        /// Also serving the files of `root` (a base: a folder holding `v10/`) where no route is set.
        fn serving(root: Option<PathBuf>) -> Server {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let routes: Arc<Mutex<HashMap<String, VecDeque<Reply>>>> = Arc::default();
            let log: Arc<Mutex<Log>> = Arc::default();
            let stop = Arc::new(AtomicBool::new(false));
            let (r, l, s) = (routes.clone(), log.clone(), stop.clone());
            let thread = std::thread::spawn(move || {
                for conn in listener.incoming() {
                    if s.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(conn) = conn else { continue };
                    let (r, l, root) = (r.clone(), l.clone(), root.clone());
                    std::thread::spawn(move || serve(conn, &r, &l, root.as_deref()));
                }
            });
            Server {
                base,
                routes,
                log,
                stop,
                thread: Some(thread),
            }
        }
        fn put(&self, rel: &str, replies: &[Reply]) {
            self.routes
                .lock()
                .unwrap()
                .insert(format!("/{}/{rel}", vf()), replies.iter().cloned().collect());
        }
        fn hits(&self, rel: &str) -> usize {
            self.log
                .lock()
                .unwrap()
                .hits
                .get(&format!("/{}/{rel}", vf()))
                .copied()
                .unwrap_or(0)
        }
        /// Off: nothing listens on its port any more.
        fn stop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = std::net::TcpStream::connect(self.base.trim_start_matches("http://"));
            self.thread.take().unwrap().join().unwrap();
        }
    }

    fn serve(
        mut conn: std::net::TcpStream,
        routes: &Mutex<HashMap<String, VecDeque<Reply>>>,
        log: &Mutex<Log>,
        root: Option<&std::path::Path>,
    ) {
        {
            let mut l = log.lock().unwrap();
            l.open += 1;
            l.most_open = l.most_open.max(l.open);
        }
        let mut req = Vec::new();
        let mut b = [0u8; 1024];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            match conn.read(&mut b) {
                Ok(0) | Err(_) => break,
                Ok(n) => req.extend_from_slice(&b[..n]),
            }
        }
        let req = String::from_utf8_lossy(&req).to_string();
        let path = req.split(' ').nth(1).unwrap_or("").to_string();
        let inm = req.lines().find_map(|l| {
            l.to_ascii_lowercase()
                .starts_with("if-none-match:")
                .then(|| l[14..].trim().to_string())
        });
        // `Range: bytes=-N`: the last N bytes, as a bucket answers (206).
        let range: Option<usize> = req.lines().find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("range: bytes=-")
                .and_then(|n| n.trim().parse().ok())
        });
        let reply = {
            let mut r = routes.lock().unwrap();
            match r.get_mut(&path) {
                Some(q) if q.len() > 1 => q.pop_front(),
                Some(q) => q.front().cloned(),
                None => root
                    .and_then(|r| std::fs::read(r.join(path.trim_start_matches('/'))).ok())
                    .map(|b| Reply::Body(b, None)),
            }
        };
        {
            let mut l = log.lock().unwrap();
            *l.hits.entry(path.clone()).or_default() += 1;
            l.if_none_match.push((path, inm.clone()));
        }
        let head = |status: &str, len: usize, etag: &Option<String>| {
            let e = etag
                .as_ref()
                .map(|e| format!("ETag: {e}\r\n"))
                .unwrap_or_default();
            format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\n{e}Connection: close\r\n\r\n")
        };
        let mut answer = |status: &str, len: usize, etag: &Option<String>, body: &[u8]| {
            let mut all = head(status, len, etag).into_bytes();
            all.extend_from_slice(body);
            let (most, last) = all.split_at(all.len() - 1);
            let _ = conn.write_all(most);
            // (long enough for several downloads to overlap, within the answer's body)
            if root.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            // (counted out before the last byte goes: with it the client can be done, and
            // the next one here, before this thread runs again)
            log.lock().unwrap().open -= 1;
            let _ = conn.write_all(last);
            let _ = conn.flush();
        };
        match reply {
            Some(Reply::Body(_, etag)) if etag.is_some() && inm == etag => {
                answer("304 Not Modified", 0, &etag, &[])
            }
            Some(Reply::Body(body, etag)) => match range {
                Some(n) => {
                    let end = &body[body.len().saturating_sub(n)..];
                    answer("206 Partial Content", end.len(), &etag, end)
                }
                None => answer("200 OK", body.len(), &etag, &body),
            },
            Some(Reply::Cut(body)) => answer("200 OK", body.len(), &None, &body[..body.len() / 2]),
            Some(Reply::Status(s)) => answer(&format!("{s} X"), 0, &None, &[]),
            None => answer("404 Not Found", 0, &None, &[]),
        }
    }

    /// The version folder's name.
    fn vf() -> String {
        // (the transport's tests serve the older objects, named by their own folder)
        m7_scene::world::version_folder()
    }

    /// A fresh folder for one test (under the system's temporary folder).
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-world-fetch-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// A zip of scene bricks as the source: chosen for a file, its objects those of the
    /// folder it was made from, nothing kept in the cache; another file, and a zip cut
    /// short, refused by name.
    #[test]
    fn scene_bricks_come_from_a_zip() {
        use m7_scene::bricks::{self, Kind, List, Row};
        let base = scratch("bricks-zip");
        let v11 = base.join(bricks::FOLDER);
        let c = Cell::from_token("1317274").unwrap();
        let five = c.parent(bricks::LIST_LEVEL);
        let list = List::of(vec![Row { id: c.id(), kind: Kind::Brick, sum: 5 }]);
        std::fs::create_dir_all(v11.join(bricks::OPEN)).unwrap();
        let objects = [(bricks::path(Kind::Brick, c, 5), b"any bytes".to_vec()), (List::path(five), list.to_bytes()), (bricks::INDEX.to_string(), bricks::index_bytes(&[five]))];
        for (r, b) in &objects {
            std::fs::create_dir_all(v11.join(r).parent().unwrap()).unwrap();
            std::fs::write(v11.join(r), b).unwrap();
        }
        let file = base.join("pack.zip");
        m7_scene::brick_zip::pack(&v11, &file).unwrap();
        let source = choose_source(file.to_str(), None, "").unwrap();
        assert_eq!(source, Source::Zip(file.clone()));
        let cache = base.join("cache");
        let f = Fetcher::new(source, cache.clone(), 1 << 30);
        assert_eq!(f.home(), file);
        for (r, b) in &objects {
            assert!(f.has(r));
            assert_eq!(&f.get(r).unwrap(), b, "{r}");
        }
        assert!(!f.has("osm/11/none.m7z") && f.get("osm/11/none.m7z").is_err());
        assert!(f.directories(&[]).is_err() && !cache.exists());
        let bytes = std::fs::read(&file).unwrap();
        for (name, b, why) in [("short.zip", &bytes[..bytes.len() - 9], "cut short"), ("other.m7scene", &b"M7SCENE\0"[..], "not a zip")] {
            std::fs::write(base.join(name), b).unwrap();
            let e = zip(&base.join(name)).unwrap().err().unwrap();
            assert!(e.contains(name) && e.contains(why), "{e}");
        }
        assert!(zip(&v11).is_none() && zip(&base.join("gone.zip")).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Scene bricks (`v11/`) from an address: an object downloaded, checked and kept; the
    /// index and a list asked once a run, the cache's copy used when the address is gone;
    /// a picture from above as an object, its list as the places are; a damaged object and a name of no brick refused.
    #[test]
    fn scene_bricks_come_from_an_address() {
        use m7_scene::bricks::{self, Kind, List, Object, Row};
        let base = scratch("bricks-base");
        let v11 = base.join(bricks::FOLDER);
        let c = Cell::from_token("1317274").unwrap();
        let mut o = Object::new(Kind::Brick, c);
        o.put(b"TEST", vec![1, 2, 3]);
        let ob = o.to_bytes();
        let rel = o.path(&ob);
        let five = c.parent(bricks::LIST_LEVEL);
        let list = List::of(vec![Row { id: c.id(), kind: Kind::Brick, sum: Object::checksum(&ob) }]);
        use m7_scene::places::{List as Places, Place};
        let places = Places::default().rebaked(five, &[c], &[Place { brick: c, ..Place::new("Cefalù", "town", [38.03, 14.02], None) }], &[]);
        // (a picture from above, as its file, and the list that names it)
        let top = TopPicture { cell: c, size: 8, rgba: [90, 120, 60, 255].repeat(64) };
        let pb = top.to_bytes(m7_scene::topview::Form::Jpeg(75));
        let picture = format!("osm/{}", TopPicture::path(c, TopPicture::checksum(&pb)));
        let tops = TopList { cell: five, pictures: vec![(c, TopPicture::checksum(&pb))], made: Some((Default::default(), 0)) };
        let tops_at = |c: Cell| format!("osm/{}", TopList::path(c));
        for (r, b) in [(picture.clone(), pb.clone()), (tops_at(five), tops.to_bytes()), (rel.clone(), ob.clone()), (List::path(five), list.to_bytes()), (bricks::INDEX.to_string(), bricks::index_bytes(&[five])), (Places::path(five), places.to_bytes())] {
            let f = v11.join(&r);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b).unwrap();
        }
        let mut server = Server::serving(Some(base.clone()));
        let cache = scratch("bricks-cache");
        let mut f = Fetcher::new(Source::Http(format!("{}/{}", server.base, bricks::FOLDER)), cache.clone(), 1 << 30);
        f.waits = vec![std::time::Duration::ZERO; f.waits.len()];
        assert_eq!(f.home(), cache.join(bricks::FOLDER));
        assert_eq!(f.get(&rel).unwrap(), ob);
        assert!(cache.join(bricks::FOLDER).join(&rel).is_file(), "kept in the cache");
        assert_eq!(bricks::index_of(&f.get(bricks::INDEX).unwrap()).unwrap(), vec![five]);
        assert_eq!(List::from_bytes(&f.get(&List::path(five)).unwrap()).unwrap(), list);
        assert_eq!(Places::from_bytes(&f.get(&Places::path(five)).unwrap()).unwrap(), places);
        assert!(f.get("osm/11/1317274.places").is_err(), "places of no level-5 cell");
        // (a cell the address has no places for: a copy another address left is not its)
        let other = Places::path(Cell::from_token("4784").unwrap());
        let left = cache.join(bricks::FOLDER).join(&other);
        std::fs::create_dir_all(left.parent().unwrap()).unwrap();
        std::fs::write(&left, places.to_bytes()).unwrap();
        assert!(f.get(&other).unwrap_err().ends_with("HTTP 404") && !left.is_file());
        assert_eq!(f.get(&picture).unwrap(), pb);
        assert_eq!(TopList::from_bytes(&f.get(&tops_at(five)).unwrap()).unwrap(), tops);
        let e = f.get(&tops_at(Cell::from_token("4784").unwrap())).unwrap_err();
        assert!(e.ends_with("HTTP 404"), "a cell without pictures: {e}");
        for no in ["osm/11/../../etc.m7z", "osm/11/../../etc.top.m7p", "osm/11/1317274.top.m7l", &picture.replace("osm/", "open/")] {
            assert!(f.get(no).is_err(), "{no}");
        }
        // (a damaged object is refused)
        let mut bad = ob.clone();
        let n = bad.len();
        bad[n - 1] ^= 1;
        let mut o2 = Object::new(Kind::Brick, c);
        o2.put(b"TEST", vec![4]);
        let b2 = o2.to_bytes();
        let rel2 = o2.path(&b2);
        std::fs::write(v11.join(&rel2), &bad).unwrap();
        assert!(f.get(&rel2).is_err(), "a damaged object taken");
        // (a copy damaged in the cache is fetched again)
        let kept = cache.join(bricks::FOLDER).join(&rel);
        std::fs::write(&kept, &bad).unwrap();
        assert_eq!(f.get(&rel).unwrap(), ob);
        assert_eq!(std::fs::read(&kept).unwrap(), ob, "the damaged copy is still there");
        let kept_picture = cache.join(bricks::FOLDER).join(&picture);
        std::fs::write(&kept_picture, &pb[1..]).unwrap();
        assert_eq!(f.get(&picture).unwrap(), pb, "a picture damaged in the cache");
        // (the address gone: the object and the index from the cache)
        server.stop();
        assert_eq!(f.get(&rel).unwrap(), ob);
        assert!(f.get(bricks::INDEX).is_ok());
        assert_eq!((f.get(&picture).unwrap(), f.get(&tops_at(five)).unwrap()), (pb.clone(), tops.to_bytes()));
        // (the cache's size counts the objects three deep; trimming deletes them, not the
        // index or the lists)
        assert_eq!(f.count(), (ob.len() + pb.len()) as u64);
        assert_eq!(f.trim(&std::collections::HashSet::new(), 0), 0);
        assert!(!kept.is_file() && !kept_picture.is_file(), "trimming left the objects");
        assert!(cache.join(bricks::FOLDER).join(tops_at(five)).is_file());
        assert!(cache.join(bricks::FOLDER).join(bricks::INDEX).is_file() && cache.join(bricks::FOLDER).join(List::path(five)).is_file());
        let _ = (std::fs::remove_dir_all(&base), std::fs::remove_dir_all(&cache));
    }

    fn fetcher(server: &Server, cache: &std::path::Path, limit: u64) -> Fetcher {
        let mut f = Fetcher::new(
            Source::Http(format!("{}/{}", server.base, vf())),
            cache.to_path_buf(),
            limit,
        );
        // (the tries without the pauses)
        f.waits = vec![std::time::Duration::ZERO; f.waits.len()];
        f
    }
    const BIG: u64 = 1 << 30;
    /// Every file under `dir`, relative, sorted.
    fn files(dir: &std::path::Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    stack.push(e.path());
                } else {
                    out.push(
                        e.path()
                            .strip_prefix(dir)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        out.sort();
        out
    }

    /// A body followed by its FNV-1a 64 (a scene file's or a picture object's trailer).
    fn sealed(body: &[u8]) -> Vec<u8> {
        let mut b = body.to_vec();
        b.extend_from_slice(&fnv1a(body).to_le_bytes());
        b
    }
    fn trailer(b: &[u8]) -> u64 {
        u64::from_le_bytes(b[b.len() - 8..].try_into().unwrap())
    }
    /// A picture object's bytes (only its trailer is read here) and its name.
    fn mesh(tag: &str, kind: &str, level: u8) -> (String, Vec<u8>) {
        let b = sealed(format!("M7MESH\0\0 {tag}").as_bytes());
        (
            format!("{level}/1234abc.{:016x}.{kind}.m7m", trailer(&b)),
            b,
        )
    }
    /// A felt tile object (a deflated scene file) and its name.
    fn tile(tag: &str) -> (String, Vec<u8>) {
        let scene = sealed(format!("M7SCENE\0 tile {tag}").as_bytes());
        (
            format!("13/1234ab.{:016x}.m7t", trailer(&scene)),
            m7_scene::world::object_bytes(&scene),
        )
    }
    fn directory(tag: &str) -> (String, Vec<u8>) {
        let scene = sealed(format!("M7SCENE\0 directory {tag}").as_bytes());
        (
            "5/1234.m7t".to_string(),
            AreaParts::one("busa", m7_scene::world::object_bytes(&scene)).to_bytes(),
        )
    }

    #[test]
    fn names_of_the_five_kinds_are_read() {
        let n = Name::parse("15/478f0b54.00112233445566ff.low.m7m").unwrap();
        assert_eq!(
            (n.level, n.token.as_str(), n.sum, n.kind),
            (15, "478f0b54", Some(0x00112233445566ff), ObjKind::ChunkLow)
        );
        assert_eq!(
            Name::parse("15/478f0b54.00112233445566ff.full.m7m")
                .unwrap()
                .kind,
            ObjKind::ChunkFull
        );
        assert_eq!(
            Name::parse("13/478f0b.00112233445566ff.m7t").unwrap().kind,
            ObjKind::Tile
        );
        assert_eq!(
            Name::parse("11/478f.00112233445566ff.mid.m7m")
                .unwrap()
                .kind,
            ObjKind::Mid
        );
        assert_eq!(
            Name::parse("9/479.00112233445566ff.far.m7m").unwrap().kind,
            ObjKind::Far
        );
        let d = Name::parse("5/47c.m7t").unwrap();
        assert_eq!((d.kind, d.sum), (ObjKind::Directory, None));
    }

    #[test]
    fn names_that_are_not_objects_are_refused() {
        for bad in [
            "",
            "15/478f0b54.00112233445566ff.mid.m7m", // a mid's kind at a chunk's level
            "13/478f0b.00112233445566ff.low.m7m",
            "11/478f.0011223344556.mid.m7m", // a short checksum
            "11/478f.00112233445566fg.mid.m7m",
            "5/47c.00112233445566ff.m7t", // a directory has no checksum in its name
            "13/478f0b.m7t",              // a tile has
            "7/478f.00112233445566ff.mid.m7m",
            "../13/478f0b.00112233445566ff.m7t",
            "/13/478f0b.00112233445566ff.m7t",
            "13/../478f0b.00112233445566ff.m7t",
            "13/478F0B.00112233445566ff.m7t", // tokens are lower case
            "13/.00112233445566ff.m7t",
            "f1/13/478f0b.00112233445566ff.m7t",
        ] {
            assert!(Name::parse(bad).is_err(), "{bad:?} was taken");
        }
    }

    #[test]
    fn whole_objects_pass_and_damaged_ones_do_not() {
        let (rel, b) = mesh("a", "low", 15);
        let n = Name::parse(&rel).unwrap();
        verify(&n, &b).unwrap();
        // Another object's bytes under this name.
        let (_, other) = mesh("b", "low", 15);
        assert!(verify(&n, &other).is_err());
        // Damaged inside, trailer intact.
        let mut d = b.clone();
        d[9] ^= 1;
        assert!(verify(&n, &d).is_err());
        // Truncated.
        assert!(verify(&n, &b[..b.len() - 3]).is_err());
        assert!(verify(&n, &[]).is_err());

        let (rel, b) = tile("a");
        let n = Name::parse(&rel).unwrap();
        verify(&n, &b).unwrap();
        let (_, other) = tile("b");
        assert!(verify(&n, &other).is_err());
        assert!(verify(&n, &b[..b.len() - 1]).is_err());

        let (rel, b) = directory("a");
        let n = Name::parse(&rel).unwrap();
        verify(&n, &b).unwrap();
        let mut d = b.clone();
        let k = d.len() - 2;
        d[k] ^= 0x40;
        assert!(verify(&n, &d).is_err());
        // A directory's part damaged inside, though the whole is sealed again: refused.
        let mut part = AreaParts::from_bytes(&b).unwrap();
        let k = part.parts[0].1.len() - 3;
        part.parts[0].1[k] ^= 1;
        assert!(verify(&n, &part.to_bytes()).is_err());
        // A directory of the old form (one world object, no areas): refused.
        let old = m7_scene::world::object_bytes(&sealed(b"M7SCENE\0 old directory"));
        assert!(verify(&n, &old).is_err());
    }

    /// A picture from above and a directory's list of them, as `m7_scene::topview` writes
    /// them, with their names.
    fn top(tile: Cell) -> ((String, Vec<u8>), (String, Vec<u8>)) {
        use m7_scene::topview::Form;
        let picture = TopPicture {
            cell: tile,
            size: 2,
            rgba: vec![9; 16],
        }
        .to_bytes(Form::Lossless);
        let sum = TopPicture::checksum(&picture);
        let list = TopList {
            cell: tile.parent(5),
            pictures: vec![(tile, sum)],
            made: None,
        };
        (
            (TopPicture::path(tile, sum), picture),
            (
                TopList::path(tile.parent(5)),
                AreaParts::one("busa", list.to_bytes()).to_bytes(),
            ),
        )
    }

    #[test]
    fn pictures_from_above_and_their_lists_are_objects_too() {
        let tile = Cell::of_latlon(45.885, 10.842, 13);
        let ((p, pb), (l, lb)) = top(tile);
        // Their names: a picture beside the objects of its level, under its checksum; a
        // list beside its directory, under a fixed name.
        let name = Name::parse(&p).unwrap();
        assert_eq!((name.level, name.kind), (13, ObjKind::Top));
        assert_eq!(name.sum, Some(trailer(&pb)));
        let list = Name::parse(&l).unwrap();
        assert_eq!(
            (list.level, list.kind, list.sum),
            (5, ObjKind::TopList, None)
        );
        for bad in [
            "15/47821724.0000000000000001.top.m7p",
            "13/47821724.top.m7p",
            "13/477c.top.m7l",
        ] {
            assert!(Name::parse(bad).is_err(), "{bad}");
        }
        // Whole ones pass; a picture under another checksum, a damaged one and one kind
        // under the other's name do not.
        assert_eq!(verify(&name, &pb), Ok(()));
        assert_eq!(verify(&list, &lb), Ok(()));
        let other =
            Name::parse(&p.replace(&format!("{:016x}", trailer(&pb)), "0000000000000001")).unwrap();
        assert!(verify(&other, &pb).is_err());
        let mut cut = pb.clone();
        cut.pop();
        assert!(verify(&name, &cut).is_err());
        assert!(verify(&name, &lb).is_err() && verify(&list, &pb).is_err());
        // A list is fetched as a directory is: once a run, and kept.
        let server = Server::start();
        server.put(&l, &[Reply::Body(lb.clone(), Some("\"v1\"".into()))]);
        server.put(&p, &[Reply::Body(pb.clone(), None)]);
        let cache = scratch("top");
        let f = fetcher(&server, &cache, BIG);
        assert_eq!(f.get(&l).unwrap(), lb);
        assert_eq!(f.get(&l).unwrap(), lb);
        assert_eq!(f.get(&p).unwrap(), pb);
        assert_eq!(f.get(&p).unwrap(), pb);
        assert_eq!((server.hits(&l), server.hits(&p)), (1, 1));
        assert!(f.has(&p) && f.has(&l) && !f.has("13/47821724.0000000000000001.top.m7p"));
    }

    #[test]
    fn the_end_of_an_object_is_had_without_the_rest() {
        let (m, mb) = mesh("with children at its end", "mid", 11);
        let server = Server::start();
        server.put(&m, &[Reply::Body(mb.clone(), None)]);
        let cache = scratch("tail");
        let f = fetcher(&server, &cache, BIG);
        // Asked of the server alone: the last bytes, nothing cached.
        assert_eq!(f.tail(&m, 12).unwrap(), mb[mb.len() - 12..]);
        assert!(files(&cache).is_empty() && !f.has(&m));
        assert_eq!(server.hits(&m), 1);
        // More than there is: all of it. Once the object is in the cache, its file's end,
        // with no request. One that is not there: an error at once.
        assert_eq!(f.tail(&m, 1 << 20).unwrap(), mb);
        f.get(&m).unwrap();
        let before = server.hits(&m);
        assert_eq!(f.tail(&m, 12).unwrap(), mb[mb.len() - 12..]);
        assert_eq!(server.hits(&m), before);
        let (gone, _) = mesh("not there", "mid", 11);
        assert!(f.tail(&gone, 12).unwrap_err().contains("HTTP 404"));
        assert_eq!(server.hits(&gone), 1);
        assert!(f.tail("11/../x", 12).is_err(), "only objects' names");
        // A folder: its files' ends.
        let root = scratch("tail-folder");
        std::fs::create_dir_all(root.join(vf()).join("11")).unwrap();
        std::fs::write(root.join(vf()).join(&m), &mb).unwrap();
        let folder = Fetcher::new(Source::Folder(root.join(vf())), scratch("tail-none"), BIG);
        assert_eq!(folder.tail(&m, 12).unwrap(), mb[mb.len() - 12..]);
        assert!(folder.tail(&gone, 12).is_err());
        assert!(folder.has(&m) && !folder.has(&gone));
        assert_eq!(folder.home(), root.join(vf()));
        // (the cache keeps one folder per format)
        assert_eq!(f.home(), cache.join(vf()));
    }

    /// A directory's object for a cell, and its name.
    fn directory_of(c: Cell) -> (String, Vec<u8>) {
        let scene = sealed(format!("M7SCENE\0 directory of {c}").as_bytes());
        (
            directory_name(c),
            AreaParts::one("busa", m7_scene::world::object_bytes(&scene)).to_bytes(),
        )
    }

    #[test]
    fn directories_are_found_by_name_from_a_known_place() {
        // Three directories in a row east of the Busa's, and one far away that nothing
        // leads to. A bucket does not list: they are found from the place's own cell, each
        // neighbour asked by name.
        let seed = [45.885, 10.842];
        let a = Cell::of_latlon(seed[0], seed[1], 5);
        let b = Cell { i: a.i + 1, ..a };
        let c = Cell { i: a.i + 2, ..a };
        let far = Cell {
            i: a.i + 9,
            j: a.j + 9,
            ..a
        };
        let server = Server::start();
        for d in [a, b, c, far] {
            let (name, bytes) = directory_of(d);
            server.put(&name, &[Reply::Body(bytes, Some("\"v1\"".into()))]);
        }
        let cache = scratch("dirs");
        let f = fetcher(&server, &cache, BIG);
        let found = f.directories(&[seed, seed]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [a, b, c]);
        assert_eq!(found[1].1, directory_of(b).1);
        // Each asked once: the three, and their neighbours that are not there (404).
        assert_eq!(
            (
                server.hits(&directory_name(a)),
                server.hits(&directory_name(far))
            ),
            (1, 0)
        );
        // (the Busa's directory is on its cube face's edge, i = 0: no neighbours beyond it,
        // `Cell::neighbours`; so the three in a row have nine others, not twelve)
        assert_eq!(a.i, 0);
        let asked: usize = server.log.lock().unwrap().hits.values().sum();
        assert_eq!(
            asked,
            1 + 3 + 9,
            "the index (not there), the three, and their nine neighbours that are not there"
        );
        // A second run with the network gone: the same three, from the cache, with no
        // neighbour waited for.
        let mut server = server;
        server.stop();
        let again = fetcher(&server, &cache, BIG);
        let t0 = std::time::Instant::now();
        let found = again.directories(&[seed]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [a, b, c]);
        assert!(again.out_of_date());
        assert!(t0.elapsed().as_secs_f64() < 5.0);
        // With nothing cached and no network: an error. No place known: an error.
        let empty = fetcher(&server, &scratch("dirs-empty"), BIG);
        assert!(empty.directories(&[seed]).is_err());
        assert!(again.directories(&[]).is_err());
        // A folder: the directories in it.
        let root = scratch("dirs-folder");
        std::fs::create_dir_all(root.join(vf()).join("5")).unwrap();
        for d in [a, far] {
            let (name, bytes) = directory_of(d);
            std::fs::write(root.join(vf()).join(name), bytes).unwrap();
        }
        std::fs::write(
            root.join(vf()).join("5").join(format!("{}.top.m7l", a.token())),
            b"a list, not a directory",
        )
        .unwrap();
        let folder = Fetcher::new(Source::Folder(root.join(vf())), scratch("dirs-none"), BIG);
        let found = folder.directories(&[]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [a, far]);
    }

    /// A seed whose directory the bucket does not hold (an area not published yet: the
    /// game's own `seeds`, the coast road's beside the Busa's) is asked for once, answers
    /// 404 at once, and leaves the others' directories found and the world not out of
    /// date; with every seed missing, an error, not a wait.
    #[test]
    fn a_seed_missing_from_the_bucket_is_harmless() {
        let seeds = seeds();
        assert!(seeds.len() >= 2, "the Busa and the coast road");
        let (busa, coast) = (seeds[0], seeds[1]);
        let a = Cell::of_latlon(busa[0], busa[1], 5);
        let missing = Cell::of_latlon(coast[0], coast[1], 5);
        assert_ne!(a, missing);
        let server = Server::start();
        let (name, bytes) = directory_of(a);
        server.put(&name, &[Reply::Body(bytes, Some("\"v1\"".into()))]);
        let f = fetcher(&server, &scratch("dirs-missing-seed"), BIG);
        let t0 = std::time::Instant::now();
        let found = f.directories(&seeds).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [a]);
        assert_eq!(server.hits(&directory_name(missing)), 1, "asked once, no tries");
        assert!(!f.out_of_date());
        assert!(t0.elapsed().as_secs_f64() < 5.0);
        // Nothing published at all: an error at once.
        let empty = Server::start();
        let g = fetcher(&empty, &scratch("dirs-no-seed"), BIG);
        let t0 = std::time::Instant::now();
        assert!(g.directories(&seeds).is_err());
        assert!(t0.elapsed().as_secs_f64() < 5.0);
        assert!(!g.out_of_date());
    }

    /// With the folder's index, every directory it names is read, one far from every seed
    /// too (a new area's), and no neighbour is asked for; the seeds are not needed. A
    /// damaged index is not used: the walk from the seeds instead.
    #[test]
    fn the_index_names_the_directories() {
        let far_away = Cell::of_latlon(-33.9, 18.4, 5);
        let busa = Cell::of_latlon(45.885, 10.842, 5);
        let server = Server::start();
        for c in [far_away, busa] {
            let (name, bytes) = directory_of(c);
            server.put(&name, &[Reply::Body(bytes, Some("\"v1\"".into()))]);
        }
        let index = m7_scene::world::WorldIndex { dirs: vec![far_away, busa] }.to_bytes();
        server.put(m7_scene::world::INDEX_NAME, &[Reply::Body(index.clone(), Some("\"i1\"".into()))]);
        let f = fetcher(&server, &scratch("dirs-index"), BIG);
        let mut want = vec![far_away, busa];
        want.sort();
        let found = f.directories(&[]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), want);
        for c in busa.neighbours().into_iter().flatten() {
            assert_eq!(server.hits(&directory_name(c)), 0, "a neighbour asked for");
        }
        // A damaged index: the seeds' walk finds the Busa's.
        let other = Server::start();
        let (name, bytes) = directory_of(busa);
        other.put(&name, &[Reply::Body(bytes, Some("\"v1\"".into()))]);
        other.put(m7_scene::world::INDEX_NAME, &[Reply::Body(index[..index.len() - 1].to_vec(), None)]);
        let g = fetcher(&other, &scratch("dirs-bad-index"), BIG);
        let found = g.directories(&[[45.885, 10.842]]).unwrap();
        assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), [busa]);
    }

    /// An address or a folder naming another version's folder, or a folder holding only
    /// other versions', is refused up front with the version this build reads; this
    /// build's, a bucket's base and a folder of bricks are not.
    #[test]
    fn another_version_is_refused_up_front() {
        let v = FOLDER.to_string();
        for g in [
            "https://b.example/v9",
            "https://b.example/v9/",
            "/some/folder/v9",
            "/some/folder/v9/",
            #[cfg(windows)]
            "C:\\some\\folder\\v9",
        ] {
            let e = wrong_version(g).unwrap_or_else(|| panic!("{g} taken"));
            assert!(
                e.contains("v9/") && e.contains(&format!("this build reads {v}/")),
                "{e}"
            );
        }
        for g in [
            format!("https://b.example/{v}"),
            "https://b.example".into(),
            "https://b.example/world/".into(),
        ] {
            assert_eq!(wrong_version(&g), None, "{g}");
        }
        let old = scratch("version-old");
        std::fs::create_dir_all(old.join("v9").join("5")).unwrap();
        let e = wrong_version(old.to_str().unwrap()).expect("a folder of v9 only");
        assert!(e.contains("v9/") && e.contains(&format!("no {v}/")), "{e}");
        std::fs::create_dir_all(old.join(&v)).unwrap();
        std::fs::write(old.join(&v).join(INDEX), m7_scene::bricks::index_bytes(&[Cell::of_latlon(45.885, 10.842, 5)])).unwrap();
        assert_eq!(
            wrong_version(old.to_str().unwrap()),
            None,
            "both versions: ours is read"
        );
        let bricks = scratch("version-bricks");
        std::fs::create_dir_all(bricks.join("5")).unwrap();
        let e = wrong_version(bricks.to_str().unwrap()).expect("an older version's folder of another name");
        assert!(e.contains("older version"), "{e}");
        // (an older version's index has the same name)
        std::fs::write(bricks.join(INDEX), m7_scene::world::WorldIndex { dirs: Vec::new() }.to_bytes()).unwrap();
        assert!(wrong_version(bricks.to_str().unwrap()).is_some());
        std::fs::write(bricks.join(INDEX), m7_scene::bricks::index_bytes(&[Cell::of_latlon(45.885, 10.842, 5)])).unwrap();
        assert_eq!(wrong_version(bricks.to_str().unwrap()), None);
        let _ = std::fs::remove_dir_all(old);
        let _ = std::fs::remove_dir_all(bricks);
    }

    /// The bricks' own way over the network: a cut index is tried again; index and list are
    /// asked once a run; with the server off the cache answers, says it may be out of date,
    /// and the lists after the index do not wait; the index alone is not a world at hand.
    #[test]
    fn the_bricks_index_and_lists_offline() {
        use m7_scene::bricks::{index_bytes, List};
        let five = Cell::of_latlon(45.885, 10.842, 5);
        let (index, list, rel) = (index_bytes(&[five]), List::default().to_bytes(), List::path(five));
        let mut server = Server::start();
        let route = |rel: &str, r: &[Reply]| server.routes.lock().unwrap().insert(format!("/{FOLDER}/{rel}"), r.iter().cloned().collect());
        route(INDEX, &[Reply::Cut(index.clone()), Reply::Body(index.clone(), None)]);
        route(&rel, &[Reply::Body(list.clone(), None)]);
        let cache = scratch("bricks-offline");
        let open = |server: &Server, wait: u64| {
            let mut f = Fetcher::new(Source::Http(format!("{}/{FOLDER}", server.base)), cache.clone(), BIG);
            f.waits = vec![std::time::Duration::from_millis(wait); 2];
            f
        };
        let f = open(&server, 0);
        assert_eq!(f.get(INDEX).unwrap(), index);
        assert_eq!(f.get(&rel).unwrap(), list);
        assert!(!f.out_of_date());
        let asked = || server.log.lock().unwrap().hits.values().sum::<usize>();
        let n = asked();
        assert!(f.get(INDEX).is_ok() && f.get(&rel).is_ok() && asked() == n, "asked once a run");
        server.stop();
        let f = open(&server, 200);
        assert_eq!(f.get(INDEX).unwrap(), index);
        assert!(f.out_of_date());
        let t0 = std::time::Instant::now();
        assert_eq!(f.get(&rel).unwrap(), list);
        assert!(t0.elapsed().as_millis() < 200, "the list waited out its tries");
        let _ = std::fs::remove_dir_all(cache);
    }

    /// What a player's game reads with nothing given: the bucket compiled in, in the scene
    /// bricks' folder, cached beside an older version's folder, which stays as it is; an older
    /// version is refused, by address and by folder.
    #[test]
    fn the_default_source_is_the_bucket_s_scene_bricks() {
        let source = choose_source(None, None, LIST).expect("the bucket of packaging/world.txt");
        let Source::Http(address) = &source else { panic!("{source:?}") };
        assert!(address.starts_with("https://") && address.ends_with("/v11"), "{address}");
        let cache = scratch("default-cache");
        let old = cache.join("v10").join("5");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("4784.m7t"), b"kept").unwrap();
        let f = Fetcher::new(source.clone(), cache.clone(), 1);
        assert_eq!(f.home(), cache.join("v11"));
        assert_eq!(std::fs::read(old.join("4784.m7t")).unwrap(), b"kept");
        let base = address.trim_end_matches("/v11");
        for g in [format!("{base}/v10"), old.parent().unwrap().to_string_lossy().to_string(), cache.to_string_lossy().to_string()] {
            assert!(wrong_version(&g).is_some_and(|e| e.contains("v10/") && e.contains("this build reads v11/")), "{g}");
        }
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn the_source_is_m7_world_then_the_list() {
        let v = FOLDER.to_string();
        let list = "# comment\nbase = https://bucket.example/world/\n";
        // A baked world beside the game (its version folder) comes before the bucket, after
        // `--baked-url` and `M7_WORLD`.
        let local = Some(PathBuf::from("assets/world").join(&v));
        assert_eq!(
            choose_source(None, local.clone(), list),
            Some(Source::Folder(PathBuf::from("assets/world").join(&v)))
        );
        // A bucket's base: read in its version folder; a version folder: as given.
        assert_eq!(
            choose_source(Some("http://127.0.0.1:8000"), local, list),
            Some(Source::Http(format!("http://127.0.0.1:8000/{v}")))
        );
        assert_eq!(
            choose_source(None, None, list),
            Some(Source::Http(format!("https://bucket.example/world/{v}")))
        );
        assert_eq!(
            choose_source(Some("https://b.example/v9/"), None, list),
            Some(Source::Http("https://b.example/v9".into()))
        );
        assert_eq!(
            choose_source(Some(&format!("https://b.example/{v}")), None, list),
            Some(Source::Http(format!("https://b.example/{v}")))
        );
        // A folder: as given when it holds the bricks' index or is named as a version
        // folder, else its version folder.
        assert_eq!(
            choose_source(Some("/some/folder"), None, list),
            Some(Source::Folder(PathBuf::from("/some/folder").join(&v)))
        );
        assert_eq!(
            choose_source(Some("/some/folder/v9"), None, list),
            Some(Source::Folder(PathBuf::from("/some/folder/v9")))
        );
        let holds = scratch("source-holds-index");
        std::fs::create_dir_all(&holds).unwrap();
        std::fs::write(holds.join(INDEX), m7_scene::bricks::index_bytes(&[Cell::of_latlon(45.885, 10.842, 5)])).unwrap();
        assert_eq!(
            choose_source(Some(holds.to_str().unwrap()), None, list),
            Some(Source::Folder(holds.clone()))
        );
        assert_eq!(
            choose_source(Some(""), None, list),
            Some(Source::Http(format!("https://bucket.example/world/{v}")))
        );
        assert_eq!(
            choose_source(None, None, "# no base yet\n# base = https://x\n"),
            None
        );
        let _ = std::fs::remove_dir_all(holds);
    }

    /// A baked world in `assets/world`, tiles or scene bricks.
    #[test]
    fn a_baked_world_beside_the_game_is_found_in_either_format() {
        let dir = std::env::temp_dir().join(format!("m7-beside-{}", std::process::id()));
        let (none, bricks, both) = (dir.join("none"), dir.join("bricks"), dir.join("both"));
        for d in [none.join("v11"), bricks.join("v11"), bricks.join(vf()), both.join("v11"), both.join(vf()).join("5")] {
            std::fs::create_dir_all(d).unwrap();
        }
        for d in [&bricks, &both] {
            std::fs::write(d.join("v11").join(m7_scene::bricks::INDEX), b"").unwrap();
        }
        assert_eq!(baked_in(vec![none.clone()]), None, "a folder with no index");
        assert_eq!(baked_in(vec![none, bricks.clone()]), Some(bricks.join("v11")));
        assert_eq!(baked_in(vec![both.clone()]), Some(both.join(vf())), "as for a folder given to the run");
        std::fs::remove_dir_all(dir).ok();
    }

    /// The globe's two sides: the run's own source is the one of its side; the other is the
    /// baked world beside the game, if there is one, or the bucket.
    #[test]
    fn the_two_sides() {
        let list = "base = https://bucket.example/world/\n";
        let bucket = Source::Http(format!("https://bucket.example/world/{}", vf()));
        let (mine, zip) = (Source::Folder("/mine/v11".into()), Source::Zip("/mine/bricks.zip".into()));
        let address = Source::Http("https://b.example/v11".into());
        let beside = Some(PathBuf::from("assets/world/v10"));
        for own in [mine, zip] {
            assert_eq!(side_of(Some(&own)), Side::Local);
            assert_eq!(source_of_side(Side::Local, Some(own.clone()), beside.clone(), list), Some(own.clone()));
            assert_eq!(source_of_side(Side::Online, Some(own), beside.clone(), list), Some(bucket.clone()));
        }
        assert_eq!(side_of(Some(&address)), Side::Online);
        assert_eq!(source_of_side(Side::Online, Some(address.clone()), beside.clone(), list), Some(address.clone()));
        assert_eq!(source_of_side(Side::Local, Some(address.clone()), beside.clone(), list), beside.map(Source::Folder));
        assert_eq!(source_of_side(Side::Local, Some(address), None, list), None, "no bricks on this machine");
    }

    /// With no address given, the run's own source is this machine's bricks or none, never
    /// the online ones.
    #[test]
    fn a_run_s_own_source_is_this_machine() {
        assert_eq!(own_source(None, None), None);
        assert_eq!(side_of(None), Side::Local);
        assert_eq!(own_source(None, Some("/x/v11".into())), Some(Source::Folder("/x/v11".into())));
        assert_eq!(own_source(Some("http://b.example"), None), Some(Source::Http("http://b.example/v11".into())));
    }

    /// A download read beside the run's own source is known by its cache's folder: a world
    /// open there is fetched from its own address, and no other folder is.
    #[test]
    fn a_download_beside_the_run_s_own_is_known_by_its_folder() {
        let server = Server::start();
        let cache = scratch("beside");
        let f = fetcher(&server, &cache, u64::MAX);
        let home = f.home();
        assert!(fetched_at(&home).is_none() && !is_fetched(&home));
        let (name, bytes) = tile("beside");
        server.put(&name, &[Reply::Body(bytes.clone(), None)]);
        super::beside(f);
        assert_eq!(download_at(&home), Some(false));
        assert_eq!(crate::world_store::read_object(&home, &name).unwrap(), bytes);
        assert_eq!(server.hits(&name), 1);
        assert!(!is_fetched(&cache.join("another")));
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn a_clean_start_downloads_checks_and_caches() {
        let s = Server::start();
        let cache = scratch("clean");
        let (t, tb) = tile("a");
        let (m, mb) = mesh("a", "full", 15);
        s.put(&t, &[Reply::Body(tb.clone(), None)]);
        s.put(&m, &[Reply::Body(mb.clone(), None)]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&m).unwrap(), mb);
        assert_eq!(std::fs::read(cache.join(vf()).join(&t)).unwrap(), tb);
        assert_eq!(
            files(&cache),
            vec![format!("{}/{t}", vf()), format!("{}/{m}", vf())],
            "nothing but the objects (no .part left)"
        );
        // Asked again, in this run and the next: from the cache, the network not asked.
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(fetcher(&s, &cache, BIG).get(&m).unwrap(), mb);
        assert_eq!((s.hits(&t), s.hits(&m)), (1, 1));
    }

    #[test]
    fn with_the_server_off_the_cache_serves() {
        let mut s = Server::start();
        let cache = scratch("off");
        let (t, tb) = tile("a");
        let (d, db) = directory("a");
        let (m, mb) = mesh("a", "mid", 11);
        s.put(&t, &[Reply::Body(tb.clone(), None)]);
        s.put(&d, &[Reply::Body(db.clone(), Some("\"d1\"".into()))]);
        s.put(&m, &[Reply::Body(mb, None)]);
        let f = fetcher(&s, &cache, BIG);
        f.get(&t).unwrap();
        f.get(&d).unwrap();
        assert!(!f.out_of_date());
        s.stop();
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&d).unwrap(), db, "the directory from the cache");
        assert!(f.out_of_date(), "and said to be maybe out of date");
        assert!(f.get(&m).is_err(), "not cached and no network");
        // No cache at all and no network: an error, nothing written.
        let empty = scratch("off-empty");
        assert!(fetcher(&s, &empty, BIG).get(&d).is_err());
        assert!(files(&empty).is_empty());
    }

    #[test]
    fn a_cut_transfer_is_tried_again_and_never_cached() {
        let s = Server::start();
        let cache = scratch("cut");
        let (t, tb) = tile("a");
        let (m, mb) = mesh("b", "low", 15);
        s.put(&t, &[Reply::Cut(tb.clone()), Reply::Body(tb.clone(), None)]);
        s.put(&m, &[Reply::Cut(mb)]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(s.hits(&t), 2);
        let e = f.get(&m).unwrap_err();
        assert_eq!(s.hits(&m), 3, "three tries: {e}");
        assert_eq!(files(&cache), vec![format!("{}/{t}", vf())]);
        // Failed, then asked again: tried again.
        assert!(f.get(&m).is_err());
        assert_eq!(s.hits(&m), 6);
    }

    #[test]
    fn a_wrong_checksum_is_refused_and_not_cached() {
        let s = Server::start();
        let cache = scratch("sum");
        let (m, _) = mesh("a", "low", 15);
        let (_, other) = mesh("b", "low", 15);
        s.put(&m, &[Reply::Body(other, None)]);
        let e = fetcher(&s, &cache, BIG).get(&m).unwrap_err();
        assert!(e.contains("checksum"), "{e}");
        assert!(files(&cache).is_empty());
    }

    #[test]
    fn a_missing_object_fails_at_once() {
        let s = Server::start();
        let cache = scratch("404");
        let (t, _) = tile("a");
        let (m, _) = mesh("a", "far", 9);
        s.put(&m, &[Reply::Status(403)]);
        let f = fetcher(&s, &cache, BIG);
        let e = f.get(&t).unwrap_err();
        assert!(e.contains("404"), "{e}");
        assert_eq!(
            s.hits(&t),
            1,
            "a listed child that is not there is not tried again"
        );
        assert!(f.get(&m).unwrap_err().contains("403"));
        assert_eq!(s.hits(&m), 1);
        // A name that is not an object's is not asked for.
        assert!(f.get("13/../../secret").is_err());
        assert!(files(&cache).is_empty());
    }

    #[test]
    fn a_directory_is_asked_once_a_run_and_revalidated() {
        let s = Server::start();
        let cache = scratch("dir");
        let (d, db) = directory("a");
        s.put(&d, &[Reply::Body(db.clone(), Some("\"v1\"".into()))]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&d).unwrap(), db);
        assert_eq!(f.get(&d).unwrap(), db);
        assert_eq!(s.hits(&d), 1, "once a run");
        // The next run asks with the ETag it has and is told nothing changed.
        assert_eq!(fetcher(&s, &cache, BIG).get(&d).unwrap(), db);
        assert_eq!(s.hits(&d), 2);
        let inm = s.log.lock().unwrap().if_none_match.clone();
        assert_eq!(inm.last().unwrap().1.as_deref(), Some("\"v1\""));
        // Published again: the next run gets the new one and keeps it.
        let (_, db2) = directory("b");
        s.put(&d, &[Reply::Body(db2.clone(), Some("\"v2\"".into()))]);
        assert_eq!(fetcher(&s, &cache, BIG).get(&d).unwrap(), db2);
        assert_eq!(std::fs::read(cache.join(vf()).join(&d)).unwrap(), db2);
        // A damaged directory is refused and the cached one kept.
        let mut bad = db2.clone();
        let k = bad.len() - 2;
        bad[k] ^= 0x40;
        s.put(&d, &[Reply::Body(bad, Some("\"v3\"".into()))]);
        let f = fetcher(&s, &cache, BIG);
        assert_eq!(f.get(&d).unwrap(), db2);
        assert!(f.out_of_date());
    }

    #[test]
    fn the_cache_keeps_under_its_limit_and_spares_what_is_in_use() {
        let s = Server::start();
        let cache = scratch("limit");
        let objs: Vec<(String, Vec<u8>)> = (0..6)
            .map(|k| mesh(&format!("{k}{}", "x".repeat(1000)), "low", 15))
            .collect();
        for (rel, b) in &objs {
            s.put(rel, &[Reply::Body(b.clone(), None)]);
        }
        let size = objs[0].1.len() as u64;
        // A first run fetches 0..4; then they are made old, 0 the oldest.
        let f = fetcher(&s, &cache, BIG);
        for (rel, _) in &objs[..4] {
            f.get(rel).unwrap();
        }
        let day = std::time::Duration::from_secs(86_400);
        for (k, (rel, _)) in objs[..4].iter().enumerate() {
            let file = std::fs::File::options()
                .append(true)
                .open(cache.join(vf()).join(rel))
                .unwrap();
            file.set_modified(std::time::SystemTime::now() - day * (10 - k as u32))
                .unwrap();
        }
        // The next run, with room for three: it uses 0 from the cache, then fetches 4 and 5.
        let f = fetcher(&s, &cache, 3 * size + size / 2);
        f.get(&objs[0].0).unwrap();
        f.get(&objs[4].0).unwrap();
        f.get(&objs[5].0).unwrap();
        let have = files(&cache);
        let kept = |k: usize| have.contains(&format!("{}/{}", vf(), objs[k].0));
        assert!(kept(0), "used in this run: spared although the oldest");
        assert!(!kept(1) && !kept(2), "the oldest unused ones went");
        assert!(kept(4) && kept(5));
        assert_eq!(have.len(), 3, "{have:?}");
    }

    #[test]
    fn what_other_threads_just_fetched_is_never_trimmed() {
        // A cache too small for anything: every object stored makes room, while other
        // threads are storing theirs. None of them may go: all are used in this run.
        let root = scratch("race-src");
        let objs: Vec<(String, Vec<u8>)> = (0..400)
            .map(|k| mesh(&format!("{k}{}", "y".repeat(2000)), "low", 15))
            .collect();
        for (rel, b) in &objs {
            let p = root.join(vf()).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        let s = Server::serving(Some(root));
        let cache = scratch("race");
        let f = fetcher(&s, &cache, 1);
        std::thread::scope(|sc| {
            for part in objs.chunks(25) {
                let f = &f;
                sc.spawn(move || part.iter().for_each(|(rel, _)| drop(f.get(rel).unwrap())));
            }
        });
        assert_eq!(files(&cache).len(), objs.len());
    }

    /// Of twelve objects asked for at once, at most four are being downloaded at any time,
    /// each from its request to the last byte of its body.
    #[test]
    fn downloads_at_once_are_at_most_four() {
        let s = Server::start();
        let cache = scratch("many");
        let objs: Vec<(String, Vec<u8>)> =
            (0..12).map(|k| mesh(&k.to_string(), "full", 15)).collect();
        for (rel, b) in &objs {
            s.put(rel, &[Reply::Body(b.clone(), None)]);
        }
        let f = fetcher(&s, &cache, BIG);
        std::thread::scope(|sc| {
            for (rel, b) in &objs {
                let f = &f;
                sc.spawn(move || assert_eq!(&f.get(rel).unwrap(), b));
            }
        });
        let most = s.log.lock().unwrap().most_open;
        assert!((2..=4).contains(&most), "{most} at once");
        assert_eq!(files(&cache).len(), 12);
    }

    #[test]
    fn a_folder_source_reads_its_version_folder_as_it_is() {
        let root = scratch("folder");
        let (t, tb) = tile("a");
        let (m, mb) = mesh("a", "low", 15);
        for (rel, b) in [(&t, &tb), (&m, &mb)] {
            let p = root.join(vf()).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        let cache = scratch("folder-cache");
        let f = Fetcher::new(Source::Folder(root.join(vf())), cache.clone(), BIG);
        assert_eq!(f.get(&t).unwrap(), tb);
        assert_eq!(f.get(&m).unwrap(), mb);
        assert!(
            files(&cache).is_empty(),
            "a folder is not copied into the cache"
        );
        let (missing, _) = tile("b");
        assert!(f.get(&missing).is_err());
        assert!(f.get("13/../secret").is_err(), "only objects' names");
        // A folder is the bake's, checked when it was written (`7m --bake-world`): it is read
        // as it is, not inflated and checked again on every read.
        let mut bad = mb.clone();
        bad[10] ^= 1;
        std::fs::write(root.join(vf()).join(&m), &bad).unwrap();
        assert_eq!(f.get(&m).unwrap(), bad);
    }

    /// Every object of a baked world (`7m --bake-world ... --bake-out DIR`), fetched over HTTP
    /// from a local server into an empty cache, then again with the server off. Reports the
    /// times. Slow (the Busa: 3,121 objects, 1.6 GB):
    /// `M7_WORLD_BAKED=DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_baked_world_comes_through_whole() {
        let Some(dir) = std::env::var_os("M7_WORLD_BAKED").map(PathBuf::from) else {
            eprintln!("M7_WORLD_BAKED not set: skipped");
            return;
        };
        let objects: Vec<String> = files(&dir.join(vf()));
        assert!(!objects.is_empty());
        let mut s = Server::serving(Some(dir.clone()));
        let cache = scratch("baked");
        let f = fetcher(&s, &cache, BIG);
        let t0 = std::time::Instant::now();
        let bytes: u64 = std::thread::scope(|sc| {
            let chunks: Vec<&[String]> = objects.chunks(objects.len().div_ceil(8)).collect();
            let hs: Vec<_> = chunks
                .into_iter()
                .map(|part| {
                    sc.spawn(|| {
                        part.iter()
                            .map(|rel| f.get(rel).unwrap_or_else(|e| panic!("{e}")).len() as u64)
                            .sum::<u64>()
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).sum()
        });
        let t_get = t0.elapsed().as_secs_f64();
        assert_eq!(
            files(&cache.join(vf())),
            objects,
            "every object cached, nothing else"
        );
        for rel in &objects {
            assert!(
                std::fs::read(cache.join(vf()).join(rel)).unwrap()
                    == std::fs::read(dir.join(vf()).join(rel)).unwrap(),
                "{rel}"
            );
        }
        // The checking alone, by kind.
        let mut by: HashMap<&str, (usize, f64)> = HashMap::new();
        for rel in &objects {
            let b = std::fs::read(dir.join(vf()).join(rel)).unwrap();
            let n = Name::parse(rel).unwrap();
            let t = std::time::Instant::now();
            verify(&n, &b).unwrap();
            let e = by.entry(rel.split('/').next().unwrap()).or_default();
            e.0 += 1;
            e.1 = e.1.max(t.elapsed().as_secs_f64());
        }
        s.stop();
        let t1 = std::time::Instant::now();
        let f = fetcher(&s, &cache, BIG);
        for rel in &objects {
            f.get(rel).unwrap();
        }
        let t_cached = t1.elapsed().as_secs_f64();
        assert!(
            f.out_of_date(),
            "the directories from the cache, the server off"
        );
        eprintln!("{} objects, {:.1} MB: fetched and checked in {t_get:.1} s over a local server (8 callers, {DOWNLOADS} at once); read again from the cache with the server off in {t_cached:.1} s", objects.len(), bytes as f64 / 1e6);
        let mut levels: Vec<_> = by.into_iter().collect();
        levels.sort_by_key(|(l, _)| l.parse::<u32>().unwrap());
        for (level, (n, worst)) in levels {
            eprintln!(
                "  level {level}: {n} objects, checking took at most {:.1} ms",
                worst * 1e3
            );
        }
    }
}
