//! `7m --merge-world DIR --merge-into OUT`: the areas of a baked folder (`7m --bake-world`)
//! put into a folder of their map format that holds other areas (docs/world-publishing.md).
//!
//! Every area of a format lives in one folder (`v10/`). Below the directories every object
//! is named by its checksum, so the areas' objects never collide: they are copied as they
//! are (one already there must have the same size). Only the objects with fixed names, the
//! level-5 directories and their lists of pictures from above, are shared by the areas that
//! reach their cell; each holds one part per area (`m7_scene::world::AreaParts`), and they
//! are merged: the parts of the areas being put in replace those areas' parts, the other
//! areas' parts stay as they are. A directory of OUT that one of those areas had a part in,
//! but that the new bake no longer reaches, loses that part (the area's directories are the
//! new bake's, whole), and the objects of OUT no directory reaches any more (that area's
//! earlier bake's) are deleted, so that OUT passes `7m --check-world`. The sources are only
//! read.
//!
//! The order is the bucket's: every object first, the merged directories and lists last,
//! each written whole beside its place and renamed into it, so that a reader never finds a
//! directory naming an object that is not there yet.
//!
//! DIR may be a folder of the earlier layout (`f1/`, as `7m --bake-world` wrote it before
//! the folder per format): its objects are the same, and its directory and list, which have
//! no parts, are read as the one area's that their cell record names.
//!
//! `--directories-only`: OUT holds only the directories and lists (the bucket's, fetched by
//! `scripts/publish-world.sh`); the objects are left out and only the level-5 files are
//! merged there, for the script to upload last.

use crate::globe_world::{directory_parts, top_lists};
use crate::world_bake::DIR_LEVEL;
use m7_scene::world::AreaParts;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What a merge did.
#[derive(Debug, Default, PartialEq)]
pub struct Merged {
    /// The areas put in.
    pub areas: Vec<String>,
    /// Objects copied, and those already there.
    pub copied: usize,
    pub there: usize,
    /// Level-5 files written (merged or new), and of them those that hold other areas too.
    pub fixed: usize,
    pub shared: usize,
    /// Level-5 files of OUT that lost a part of an area put in (no longer reached by it).
    pub dropped: usize,
    /// Directories the folder's index names, written after them.
    pub indexed: usize,
    /// Objects of OUT no directory reaches any more, deleted (an earlier bake's of an area
    /// put in again; not with `directories_only`).
    pub pruned: usize,
    /// Every area in OUT after the merge.
    pub all: Vec<String>,
}

/// The fixed names of a version folder's level 5: directories and lists.
fn fixed_names(root: &Path) -> Result<BTreeSet<String>, String> {
    let dir = root.join(DIR_LEVEL.to_string());
    let mut out = BTreeSet::new();
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".m7t") || name.ends_with(".top.m7l") {
            out.insert(name);
        }
    }
    Ok(out)
}

/// The area parts of a level-5 file, checked whole; `deep`: each part read too, a
/// directory's of its cell and area, a list's of its cell. (Merging only the directories,
/// the parts are taken as they are: the folder's own are checked by `7m --check-world`
/// before it is published, and the bucket's were when they were.) A bare file, as an area's
/// first bake wrote it alone (no parts: `AreaParts::any`), is read as its area's one part:
/// a directory's area is its cell record's, a list's its directory's.
fn read_fixed(root: &Path, name: &str, deep: bool) -> Result<AreaParts, String> {
    let rel = format!("{DIR_LEVEL}/{name}");
    let at = |e: String| format!("{}: {e}", root.join(&rel).display());
    let b = std::fs::read(root.join(&rel)).map_err(|e| at(e.to_string()))?;
    let (token, list) = match name.strip_suffix(".top.m7l") {
        Some(t) => (t, true),
        None => (name.trim_end_matches(".m7t"), false),
    };
    let cell = m7_scene::s2cell::Cell::from_token(token)
        .filter(|c| c.level == DIR_LEVEL)
        .ok_or(format!("{rel}: not a directory's or a list's name"))?;
    if deep {
        match list {
            true => top_lists(&b, cell).map(|_| ()),
            false => directory_parts(&b, cell).map(|_| ()),
        }
        .map_err(at)?;
    }
    let mut parts = AreaParts::any(&b).map_err(at)?;
    if let [(area, _)] = parts.parts.as_mut_slice() {
        if area.as_str() == m7_scene::world::BARE_LIST_AREA {
            let dir = std::fs::read(root.join(format!("{DIR_LEVEL}/{token}.m7t"))).map_err(|e| at(format!("its directory: {e}")))?;
            match AreaParts::any(&dir).map_err(|e| at(format!("its directory: {e}")))?.areas().as_slice() {
                [one] => *area = one.to_string(),
                _ => return Err(at("a list without areas beside a directory of several".into())),
            }
        }
    }
    Ok(parts)
}

/// The folder of the earlier layout, `f1/`: its objects are named and made as `v10/`'s, its
/// level-5 files bare (read as their area's parts, as any bare one).
const LEGACY: &str = "f1";

/// Written beside its place and renamed into it: a reader finds the old file or the new one.
fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    std::fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
    let part = PathBuf::from(format!("{}.{}.part", path.display(), std::process::id()));
    std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, path)).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        err(e)
    })
}

/// Put the areas of `from` into `into` (each a version folder or a folder holding one,
/// `world_bake::v10_root`; `into` may not exist yet). With `directories_only`, only
/// the level-5 files are merged (see the module's words).
pub fn merge(from: &Path, into: &Path, directories_only: bool) -> Result<Merged, String> {
    // (a folder of the earlier layout, `f1/`, is read as one area's: see `LEGACY`)
    let src = match from.join(LEGACY).join(DIR_LEVEL.to_string()).is_dir() && !crate::world_bake::v10_root(from).is_dir() {
        true => from.join(LEGACY),
        false => crate::world_bake::v10_root(from),
    };
    let dst = crate::world_bake::v10_root(into);
    if !src.join(DIR_LEVEL.to_string()).is_dir() {
        return Err(format!("{}: no directory ({DIR_LEVEL}/): not a baked world", src.display()));
    }
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y);
    if same(&src, &dst) {
        return Err(format!("{} is the folder merged into", src.display()));
    }
    let mut m = Merged::default();
    // The new level-5 files, read and checked first: nothing is written if one is not whole.
    let mut new: BTreeMap<String, AreaParts> = BTreeMap::new();
    for name in fixed_names(&src)? {
        new.insert(name.clone(), read_fixed(&src, &name, !directories_only)?);
    }
    let areas: BTreeSet<String> = new.values().flat_map(|p| p.areas().into_iter().map(str::to_string)).collect();
    if areas.is_empty() {
        return Err(format!("{}: its directories hold no area", src.display()));
    }
    m.areas = areas.iter().cloned().collect();
    let mut old: BTreeMap<String, AreaParts> = BTreeMap::new();
    for name in fixed_names(&dst)? {
        old.insert(name.clone(), read_fixed(&dst, &name, !directories_only)?);
    }
    // The objects, every level below the directories, children first.
    if !directories_only {
        for level in [15u8, 13, 11, 9] {
            let dir = src.join(level.to_string());
            let mut names: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            names.sort();
            for name in names {
                let rel = format!("{level}/{name}");
                crate::world_fetch::Name::parse(&rel).map_err(|e| format!("{}: {e}", src.display()))?;
                let (from, to) = (src.join(&rel), dst.join(&rel));
                let len = std::fs::metadata(&from).map_err(|e| format!("{}: {e}", from.display()))?.len();
                match std::fs::metadata(&to) {
                    Ok(t) if t.len() == len => m.there += 1,
                    Ok(_) => return Err(format!("{}: there with another size: not the same object (nothing of the directories written)", to.display())),
                    Err(_) => {
                        let b = std::fs::read(&from).map_err(|e| format!("{}: {e}", from.display()))?;
                        put(&to, &b)?;
                        m.copied += 1;
                    }
                }
            }
        }
    }
    // Then the level-5 files: the new ones merged in; the areas put in dropped from those
    // they no longer reach.
    let mut out: BTreeMap<String, AreaParts> = BTreeMap::new();
    for (name, parts) in &new {
        let merged = old.get(name).map_or_else(|| parts.clone(), |o| o.merged(parts));
        if merged.parts.len() > parts.parts.len() {
            m.shared += 1;
        }
        out.insert(name.clone(), merged);
    }
    for (name, parts) in &old {
        if new.contains_key(name) || !parts.areas().iter().any(|a| areas.contains(*a)) {
            continue;
        }
        let kept = AreaParts { parts: parts.parts.iter().filter(|p| !areas.contains(&p.0)).cloned().collect() };
        out.insert(name.clone(), kept);
        m.dropped += 1;
    }
    // (directories before their lists: a list names a directory's areas)
    let mut order: Vec<&String> = out.keys().filter(|n| !n.ends_with(".top.m7l")).collect();
    order.extend(out.keys().filter(|n| n.ends_with(".top.m7l")));
    for name in order {
        put(&dst.join(DIR_LEVEL.to_string()).join(name), &out[name].to_bytes())?;
        m.fixed += 1;
    }
    // The index last: every directory of the folder (the stage's, in the bucket's case:
    // the bucket's all, with this area's).
    m.indexed = crate::world_bake::write_index(&dst)?;
    if !directories_only {
        m.pruned = crate::world_bake::prune_folder(&dst)?;
    }
    let mut all: BTreeSet<String> = BTreeSet::new();
    for name in fixed_names(&dst)? {
        if name.ends_with(".m7t") {
            all.extend(read_fixed(&dst, &name, false)?.areas().into_iter().map(str::to_string));
        }
    }
    m.all = all.into_iter().collect();
    Ok(m)
}

/// `7m --merge-world DIR --merge-into OUT [--directories-only]`: [`merge`], then (unless
/// only the directories were merged) OUT checked whole (`world_bake::check_folder`); what
/// was done, in words.
pub fn run(from: &str, into: &str, directories_only: bool) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let m = merge(Path::new(from), Path::new(into), directories_only)?;
    let dst = crate::world_bake::v10_root(Path::new(into));
    let mut said = format!(
        "{} put into {}: {} objects copied, {} there already, {} of an earlier bake deleted; {} directories and lists written ({} shared with other areas, {} no longer reached by {}), the index naming {} directories; the folder holds {}",
        m.areas.join(", "),
        dst.display(),
        m.copied,
        m.there,
        m.pruned,
        m.fixed,
        m.shared,
        m.dropped,
        if m.areas.len() == 1 { "it" } else { "them" },
        m.indexed,
        m.all.join(", ")
    );
    if !directories_only {
        said += &format!("\nchecked: {}", crate::world_bake::check_folder(&dst)?);
    }
    said += &format!("\n({:.1} s)", t0.elapsed().as_secs_f64());
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::globe_world::tests::{directory_scene, kids, picture};
    use crate::world_bake::{FAR_LEVEL, MID_LEVEL};
    use m7_scene::meshfile::{Kind, MeshObject};
    use m7_scene::s2cell::Cell;
    use m7_scene::topview::{TopList, TopPicture};
    use m7_scene::world::TILE_LEVEL;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-world-merge-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn write(root: &Path, rel: &str, b: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }

    /// A small baked area in `dir/v10/`: under directory `d`, one far, one mid and one tile
    /// (a real scene file, its cell's), and a picture of the tile listed beside the
    /// directory; `tag` makes its objects its own.
    fn area(dir: &Path, name: &str, d: Cell, nth: usize, tag: u64) {
        let root = dir.join(m7_scene::world::version_folder());
        let tile = d.children(TILE_LEVEL - DIR_LEVEL).nth(nth).unwrap();
        let mut ts = directory_scene(tile, Vec::new(), Vec::new());
        {
            let t = ts.world.tile.as_mut().unwrap();
            t.area = name.into();
            t.bake = tag;
        }
        let file = ts.to_bytes();
        let tsum = m7_scene::world::file_checksum(&file);
        write(&root, &m7_scene::world::object_path(tile, &file), &m7_scene::world::object_bytes(&file));
        let (mid, far) = (tile.parent(MID_LEVEL), tile.parent(FAR_LEVEL));
        let mb = picture(mid, Kind::Mid, kids(mid, 2, &[(tile, tsum)]));
        let ms = MeshObject::checksum(&mb);
        write(&root, &format!("11/{}.{ms:016x}.mid.m7m", mid.token()), &mb);
        let fb = picture(far, Kind::Far, kids(far, 2, &[(mid, ms)]));
        let fs = MeshObject::checksum(&fb);
        write(&root, &format!("9/{}.{fs:016x}.far.m7m", far.token()), &fb);
        let mut ds = directory_scene(d, kids(d, 4, &[(far, fs)]), Vec::new());
        ds.world.tile.as_mut().unwrap().area = name.into();
        write(&root, &crate::world_fetch::directory_name(d), &AreaParts::one(name, m7_scene::world::object_bytes(&ds.to_bytes())).to_bytes());
        let pic = TopPicture { cell: tile, size: 2, rgba: vec![tag as u8; 16] }.to_bytes(m7_scene::topview::Form::Lossless);
        let psum = TopPicture::checksum(&pic);
        write(&root, &TopPicture::path(tile, psum), &pic);
        write(&root, &TopList::path(d), &AreaParts::one(name, TopList { cell: d, pictures: vec![(tile, psum)], made: None }.to_bytes()).to_bytes());
    }

    /// Two areas sharing a directory's cell, put into one folder in turn: both are in the
    /// merged directory and list, the folder passes the check and lists both; putting the
    /// first in again (a new bake of it) replaces its part only; an area that no longer
    /// reaches a cell leaves it; the sources are not touched.
    #[test]
    fn areas_put_in_one_after_the_other_share_a_directory() {
        let d = Cell::of_latlon(38.02, 14.137, DIR_LEVEL);
        let other = d.neighbours().into_iter().flatten().next().unwrap();
        let (a, b, out) = (scratch("a"), scratch("b"), scratch("out"));
        area(&a, "tusa-cefalu", d, 1000, 1);
        area(&b, "etna", d, 50_000, 2);
        area(&b, "etna", other, 7, 2);
        let before: Vec<(PathBuf, Vec<u8>)> = walk(&a).into_iter().chain(walk(&b)).map(|p| (p.clone(), std::fs::read(&p).unwrap())).collect();
        let m = merge(&a, &out, false).unwrap();
        assert_eq!((m.areas.clone(), m.copied, m.fixed, m.shared), (vec!["tusa-cefalu".to_string()], 4, 2, 0));
        let m = merge(&b, &out, false).unwrap();
        assert_eq!((m.copied, m.fixed, m.shared, m.all.clone()), (8, 4, 2, vec!["etna".to_string(), "tusa-cefalu".to_string()]));
        let root = out.join(m7_scene::world::version_folder());
        let dir = AreaParts::from_bytes(&std::fs::read(root.join(crate::world_fetch::directory_name(d))).unwrap()).unwrap();
        assert_eq!(dir.areas(), ["etna", "tusa-cefalu"]);
        let lists = AreaParts::from_bytes(&std::fs::read(root.join(TopList::path(d))).unwrap()).unwrap();
        assert_eq!(lists.areas(), ["etna", "tusa-cefalu"]);
        let checked = crate::world_bake::check_folder(&out).unwrap();
        assert!(checked.starts_with("2 areas (etna, tusa-cefalu): 2 directories, 3 far, 3 mid, 3 tiles"), "{checked}");
        let l = crate::globe_world::list(&crate::globe_world::Folder(root.clone()));
        assert_eq!((l.tiles.len(), l.pictures.len(), l.unread.len()), (3, 3, 0), "{:?}", l.unread);
        // Again, the same: nothing copied, the same bytes.
        let dir_bytes = std::fs::read(root.join(crate::world_fetch::directory_name(d))).unwrap();
        let m = merge(&b, &out, false).unwrap();
        assert_eq!((m.copied, m.there), (0, 8));
        assert_eq!(std::fs::read(root.join(crate::world_fetch::directory_name(d))).unwrap(), dir_bytes);
        // A new bake of etna, no longer reaching `other`: its part there goes, the coast's
        // part of `d` stays as it was; the old objects stay (nothing is deleted).
        let b2 = scratch("b2");
        area(&b2, "etna", d, 50_001, 3);
        let m = merge(&b2, &out, false).unwrap();
        assert_eq!((m.dropped, m.shared, m.pruned), (2, 2, 8));
        crate::world_bake::check_folder(&out).unwrap();
        let dir = AreaParts::from_bytes(&std::fs::read(root.join(crate::world_fetch::directory_name(d))).unwrap()).unwrap();
        let first = AreaParts::from_bytes(&std::fs::read(a.join(m7_scene::world::version_folder()).join(crate::world_fetch::directory_name(d))).unwrap()).unwrap();
        assert_eq!(dir.part("tusa-cefalu"), first.part("tusa-cefalu"));
        let gone = AreaParts::from_bytes(&std::fs::read(root.join(crate::world_fetch::directory_name(other))).unwrap()).unwrap();
        assert!(gone.parts.is_empty());
        let l = crate::globe_world::list(&crate::globe_world::Folder(root.clone()));
        assert_eq!((l.tiles.len(), l.areas.len()), (2, 2));
        // Only the directories, into a folder holding the bucket's (as the publish script
        // stages them): merged the same way, no object copied.
        let stage = scratch("stage");
        let vf = m7_scene::world::version_folder();
        std::fs::create_dir_all(stage.join(&vf).join("5")).unwrap();
        std::fs::copy(a.join(&vf).join(crate::world_fetch::directory_name(d)), stage.join(&vf).join(crate::world_fetch::directory_name(d))).unwrap();
        let m = merge(&b, &stage, true).unwrap();
        assert_eq!((m.copied, m.there, m.fixed, m.shared), (0, 0, 4, 1));
        let staged = AreaParts::from_bytes(&std::fs::read(stage.join(&vf).join(crate::world_fetch::directory_name(d))).unwrap()).unwrap();
        assert_eq!(staged.areas(), ["etna", "tusa-cefalu"]);
        // (nothing but the level-5 files and the index)
        let index = stage.join(&vf).join(m7_scene::world::INDEX_NAME);
        assert_eq!(walk(&stage).iter().filter(|p| !p.to_string_lossy().contains("/5/") && **p != index).count(), 0);
        // A damaged directory in the way stops the merge before anything is written.
        std::fs::write(stage.join(&vf).join(crate::world_fetch::directory_name(d)), b"damaged").unwrap();
        assert!(merge(&b, &stage, true).is_err());
        // The sources untouched.
        for (p, bytes) in before {
            assert_eq!(std::fs::read(&p).unwrap(), bytes, "{}", p.display());
        }
        for d in [a, b, b2, out, stage] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// A folder of the earlier layout (`f1/`, its directory and list without parts) is put
    /// in as its one area's: the objects the same, the level-5 files wrapped as that
    /// area's parts; the folder passes the check.
    #[test]
    fn a_folder_of_the_earlier_layout_is_put_in_as_one_area() {
        let d = Cell::of_latlon(38.02, 14.137, DIR_LEVEL);
        let (old, out) = (scratch("legacy"), scratch("legacy-out"));
        area(&old, "tusa-cefalu", d, 1000, 1);
        let vf = m7_scene::world::version_folder();
        std::fs::rename(old.join(&vf), old.join(LEGACY)).unwrap();
        for name in [crate::world_fetch::directory_name(d), TopList::path(d)] {
            let p = old.join(LEGACY).join(&name);
            let parts = AreaParts::from_bytes(&std::fs::read(&p).unwrap()).unwrap();
            std::fs::write(&p, &parts.parts[0].1).unwrap();
        }
        let m = merge(&old, &out, false).unwrap();
        assert_eq!((m.areas.clone(), m.copied, m.fixed), (vec!["tusa-cefalu".to_string()], 4, 2));
        crate::world_bake::check_folder(&out).unwrap();
        let tile = walk(&old.join(LEGACY).join("13"));
        let copied = out.join(&vf).join("13").join(tile[0].file_name().unwrap());
        assert_eq!(std::fs::read(&tile[0]).unwrap(), std::fs::read(copied).unwrap());
        for d in [old, out] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The bucket as the first areas went up: bare level-5 files (no parts) in `v10/`. A new
    /// area sharing the directory, merged into them as the publisher does (directories
    /// only): the shared directory and list hold both areas' parts, the bare area's bytes as
    /// they were; the index names the directories; the game reads both areas there.
    #[test]
    fn a_new_area_merges_with_bare_directories() {
        let d = Cell::of_latlon(38.02, 14.137, DIR_LEVEL);
        let (bucket, etna) = (scratch("bare-bucket"), scratch("bare-etna"));
        area(&bucket, "tusa-cefalu", d, 1000, 1);
        area(&etna, "etna", d, 3000, 3);
        let vf = m7_scene::world::version_folder();
        let root = bucket.join(&vf);
        let mut bare = Vec::new();
        for name in [crate::world_fetch::directory_name(d), TopList::path(d)] {
            let p = root.join(&name);
            let parts = AreaParts::from_bytes(&std::fs::read(&p).unwrap()).unwrap();
            std::fs::write(&p, &parts.parts[0].1).unwrap();
            bare.push(parts.parts[0].1.clone());
        }
        // (the game reads the bare folder as it is)
        let l = crate::globe_world::list(&crate::globe_world::Folder(root.clone()));
        assert_eq!((l.areas.len(), l.tiles.len(), l.pictures.len(), l.unread.len()), (1, 1, 1, 0), "{:?}", l.unread);
        let m = merge(&etna, &bucket, true).unwrap();
        assert_eq!((m.fixed, m.shared, m.indexed), (2, 2, 1));
        assert_eq!(m.all, ["etna", "tusa-cefalu"]);
        let dir = AreaParts::from_bytes(&std::fs::read(root.join(crate::world_fetch::directory_name(d))).unwrap()).unwrap();
        let list = AreaParts::from_bytes(&std::fs::read(root.join(TopList::path(d))).unwrap()).unwrap();
        assert_eq!((dir.areas(), list.areas()), (vec!["etna", "tusa-cefalu"], vec!["etna", "tusa-cefalu"]));
        assert_eq!((dir.part("tusa-cefalu"), list.part("tusa-cefalu")), (Some(&bare[0][..]), Some(&bare[1][..])));
        let index = m7_scene::world::WorldIndex::from_bytes(&std::fs::read(root.join(m7_scene::world::INDEX_NAME)).unwrap()).unwrap();
        assert_eq!(index.dirs, [d]);
        for d in [bucket, etna] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    stack.push(e.path());
                } else {
                    out.push(e.path());
                }
            }
        }
        out.sort();
        out
    }
}
