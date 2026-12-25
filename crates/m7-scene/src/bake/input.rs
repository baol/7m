//! Raw inputs of a bake: the manifest (`window.json`), OpenStreetMap ways (Overpass JSON with
//! geometry), the terrain and surface models (the national lidar: geographic GeoTIFF tiles,
//! resampled onto the scene's 2 m grid) and the reference orthophoto tiles (JPEG).

use crate::geo::{utm_to_latlon, LocalFrame};
use crate::mosaic::Mosaic;
use crate::tiff;
use std::path::Path;

pub struct Manifest {
    pub zone: u32,
    pub origin_utm: [f64; 2],
    pub origin_latlon: [f64; 2],
    /// [xmin, ymin, xmax, ymax] UTM.
    pub bbox: [f64; 4],
    pub tiles: Vec<(String, [f64; 4])>,
    pub ortho_px: f64,
    /// Terrain grid cell [m].
    pub cell: f64,
    /// Folders (relative to the data folder) of the bare-earth terrain model tiles and of
    /// the first-return surface model tiles.
    pub dtm_dir: String,
    pub dsm_dir: String,
    /// Folder of the Copernicus DEM tiles for the panorama (relative to the data folder).
    pub pano_dir: String,
    /// How the terrain and surface model tiles are stored.
    pub terrain_format: TerrainFormat,
    /// What the OSM files of the data folder must hold: (file, [`osm_content`] checksum),
    /// from `osm_content` in `window.json`. Empty: not checked.
    pub osm_content: Vec<(String, u64)>,
}

/// The kinds of lidar tiles the baker reads (`terrain.format` in `window.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainFormat {
    /// Geographic GeoTIFF tiles (`*.tif`, `*.tiff`; see [`Mosaic`]): the national lidar.
    /// The default, `"geotiff-geographic"`.
    GeoTiffGeographic,
    /// ESRI ASCII grid tiles in the window's own UTM zone (`*.asc`; see
    /// [`crate::ascgrid`]): the Province of Trento's lidar. `"asc-utm"`.
    AscUtm,
    /// Projected GeoTIFF files in any UTM zone, the zone read from each file (see
    /// [`crate::utmdem`]): a gridded elevation model coarser than the scene's grid (INGV's
    /// 10 m one for Etna), interpolated bicubically onto its nodes; a terrain model only.
    /// `"geotiff-utm"`.
    GeoTiffUtm,
}

impl TerrainFormat {
    /// Whether the terrain is measured lidar (2 m or finer) rather than a coarser
    /// elevation model interpolated onto the scene's grid: said in the bake's notes.
    pub fn is_lidar(self) -> bool {
        !matches!(self, TerrainFormat::GeoTiffUtm)
    }
}

fn arr(v: &serde_json::Value, n: usize, what: &str) -> Result<Vec<f64>, String> {
    let a = v.as_array().ok_or(format!("window.json: {what} is not an array"))?;
    let out: Vec<f64> = a.iter().filter_map(|x| x.as_f64()).collect();
    if out.len() != n {
        return Err(format!("window.json: {what} needs {n} numbers"));
    }
    Ok(out)
}

pub fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let p = dir.join("window.json");
    let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    let crs = v["crs"].as_str().unwrap_or("");
    let zone = crs.strip_prefix("EPSG:258").and_then(|z| z.parse::<u32>().ok()).ok_or(format!("window.json: unsupported crs '{crs}' (need EPSG:258zz, ETRS89 / UTM)"))?;
    let o = arr(&v["origin_utm"], 2, "origin_utm")?;
    let ll = arr(&v["origin_latlon"], 2, "origin_latlon")?;
    let bb = arr(&v["bbox"], 4, "bbox")?;
    let mut tiles = Vec::new();
    if let Some(ts) = v["ortho"]["tiles"].as_array() {
        for t in ts {
            let f = t["file"].as_str().ok_or("window.json: tile without file")?;
            let b = arr(&t["bbox"], 4, "tile bbox")?;
            tiles.push((f.to_string(), [b[0], b[1], b[2], b[3]]));
        }
    }
    tiles.sort_by(|a, b| a.0.cmp(&b.0));
    let ortho_px = v["ortho"]["px"].as_f64().unwrap_or(0.4);
    let cell = v["terrain"]["cell"].as_f64().or(v["dem_px"].as_f64()).unwrap_or(2.0);
    let dtm_dir = v["terrain"]["dtm"].as_str().unwrap_or("mase/dtm").to_string();
    let dsm_dir = v["terrain"]["dsm"].as_str().unwrap_or("mase/dsm_first").to_string();
    let pano_dir = v["panorama"].as_str().unwrap_or("../panorama/copernicus").to_string();
    let terrain_format = match v["terrain"]["format"].as_str() {
        None | Some("geotiff-geographic") => TerrainFormat::GeoTiffGeographic,
        Some("asc-utm") => TerrainFormat::AscUtm,
        Some("geotiff-utm") => TerrainFormat::GeoTiffUtm,
        Some(f) => return Err(format!("window.json: unknown terrain format '{f}' (geotiff-geographic, asc-utm, geotiff-utm)")),
    };
    let mut osm_content = Vec::new();
    if let Some(o) = v["osm_content"].as_object() {
        for (file, sum) in o {
            let sum = sum.as_str().and_then(|x| u64::from_str_radix(x, 16).ok()).ok_or(format!("window.json: osm_content of {file} is not a hexadecimal checksum"))?;
            osm_content.push((file.clone(), sum));
        }
    }
    Ok(Manifest { zone, origin_utm: [o[0], o[1]], origin_latlon: [ll[0], ll[1]], bbox: [bb[0], bb[1], bb[2], bb[3]], tiles, ortho_px, cell, dtm_dir, dsm_dir, pano_dir, terrain_format, osm_content })
}

/// An OSM way projected to the local frame.
#[derive(Clone, Debug)]
pub struct Way {
    pub id: u64,
    pub tags: Vec<(String, String)>,
    pub pts: Vec<[f64; 2]>,
}

impl Way {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.iter().find(|t| t.0 == k).map(|t| t.1.as_str())
    }
}

/// An OSM node (with tags) projected to the local frame.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: u64,
    pub tags: Vec<(String, String)>,
    pub p: [f64; 2],
}

impl Node {
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.iter().find(|t| t.0 == k).map(|t| t.1.as_str())
    }
}

fn tags_of(e: &serde_json::Value) -> Vec<(String, String)> {
    let mut tags: Vec<(String, String)> =
        e["tags"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
    tags.sort();
    tags
}

/// A checksum of what an Overpass JSON document holds: its elements with their type, id,
/// tags, positions and members, whatever the order of the elements and of the tags in
/// them and whatever the document's header says. (The Overpass API gives the same data
/// for a query with a `date`, but not always with the tags in the same order, and its
/// header carries the time of the request: the file's own bytes cannot be checked.)
pub fn osm_content(v: &serde_json::Value) -> u64 {
    fn text(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }
    fn points(out: &mut Vec<u8>, g: &serde_json::Value) {
        for q in g.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            match (q["lat"].as_f64(), q["lon"].as_f64()) {
                (Some(lat), Some(lon)) => {
                    out.push(1);
                    out.extend_from_slice(&lat.to_bits().to_le_bytes());
                    out.extend_from_slice(&lon.to_bits().to_le_bytes());
                }
                _ => out.push(0),
            }
        }
        out.push(2);
    }
    let mut parts: Vec<(String, u64, Vec<u8>)> = Vec::new();
    for e in v["elements"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let (kind, id) = (e["type"].as_str().unwrap_or("").to_string(), e["id"].as_u64().unwrap_or(0));
        let mut b = Vec::new();
        text(&mut b, &kind);
        b.extend_from_slice(&id.to_le_bytes());
        for (k, val) in tags_of(e) {
            text(&mut b, &k);
            text(&mut b, &val);
        }
        b.push(3);
        points(&mut b, &serde_json::json!([{ "lat": e["lat"], "lon": e["lon"] }]));
        points(&mut b, &e["geometry"]);
        for m in e["members"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            text(&mut b, m["type"].as_str().unwrap_or(""));
            b.extend_from_slice(&m["ref"].as_u64().unwrap_or(0).to_le_bytes());
            text(&mut b, m["role"].as_str().unwrap_or(""));
            points(&mut b, &m["geometry"]);
        }
        parts.push((kind, id, b));
    }
    parts.sort();
    crate::format::fnv1a(&parts.into_iter().flat_map(|p| p.2).collect::<Vec<u8>>())
}

/// The files of a data folder the repository may keep and a bake reads.
const TRACKED: [&str; 5] = ["window.json", "ortho.json", "osm.json", "osm_extra.json", "osm_water.json"];

/// Check a data folder against the inputs of its scene that are kept in the repository
/// (`data/<scene>/` of the checkout this baker was built in): the window, the photo's tiles and
/// the map must be the same, so a bake is of what the repository describes. An error names each
/// file that differs or is missing; else what was compared, to print.
pub fn check_tracked(dir: &Path, scene: &str) -> Result<String, String> {
    let tracked = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").join(scene);
    let Ok(tracked) = tracked.canonicalize() else {
        return Ok(format!("inputs: NOT COMPARED, there is no {} (the checkout this baker was built in)", tracked.display()));
    };
    check_against(&tracked, dir)
}

/// `check_tracked` with the tracked folder given.
fn check_against(tracked: &Path, dir: &Path) -> Result<String, String> {
    if !dir.is_dir() {
        return Err(format!("{}: no such folder", dir.display()));
    }
    if dir.canonicalize().is_ok_and(|d| d == tracked) {
        return Ok(format!("inputs: the checkout's own folder, as it is now ({})", tracked.display()));
    }
    let same = same_inputs(tracked, dir).map_err(|e| {
        // (the folder that was meant is mostly the one beside it)
        let beside = dir.canonicalize().ok().and_then(|d| Some(std::fs::read_dir(d.parent()?).ok()?.flatten().map(|e| e.path()).collect::<Vec<_>>())).unwrap_or_default();
        let right: Vec<String> = beside.iter().filter(|p| same_inputs(tracked, p).is_ok_and(|s| !s.is_empty())).map(|p| p.display().to_string()).collect();
        let bake_from = if right.is_empty() { format!("a folder with the files of {}", tracked.display()) } else { right.join(" or ") };
        format!("{e}\n  expected: {bake_from}\n  (--own-inputs goes on with these)")
    })?;
    Ok(format!("inputs: the same as in {} ({})", tracked.display(), same.join(", ")))
}

/// `dir` holds the inputs of `tracked`: the same files, and the map's content by its checksums.
fn same_inputs(tracked: &Path, dir: &Path) -> Result<Vec<String>, String> {
    let same = same_files(tracked, dir)?;
    check_osm_content(dir, &read_manifest(dir)?)?;
    Ok(same)
}

/// Every one of `TRACKED` that `tracked` has is in `dir` with the same bytes, and `dir` has no
/// other: the bake would read it. A map file whose content `window.json` gives a checksum of is left to that (`check_osm_content`): two fetches
/// of one map differ in their bytes.
fn same_files(tracked: &Path, dir: &Path) -> Result<Vec<String>, String> {
    let summed: Vec<String> = read_manifest(tracked)?.osm_content.into_iter().map(|c| c.0).collect();
    let (mut same, mut differ) = (Vec::new(), Vec::new());
    for name in TRACKED.iter().filter(|n| !summed.iter().any(|s| s == *n)) {
        let Ok(want) = std::fs::read(tracked.join(name)) else {
            if dir.join(name).exists() {
                differ.push(format!("{name} is there, and not in the other"));
            }
            continue;
        };
        match std::fs::read(dir.join(name)) {
            Ok(b) if b == want => same.push(name.to_string()),
            Ok(_) => differ.push(format!("{name} differs")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => differ.push(format!("{name} is missing")),
            Err(e) => differ.push(format!("{name}: {e}")),
        }
    }
    if differ.is_empty() {
        return Ok(same);
    }
    Err(format!("{}: not the inputs kept in {} ({})", dir.display(), tracked.display(), differ.join(", ")))
}

/// Check the OSM files of a data folder against the checksums its `window.json` lists
/// (`Manifest::osm_content`): a file fetched from the Overpass API holds the map as it was
/// at the date in its query only if the query was not changed and the service kept its
/// history. An error names the file and both sums.
pub fn check_osm_content(dir: &Path, m: &Manifest) -> Result<(), String> {
    for (file, want) in &m.osm_content {
        let p = dir.join(file);
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e} (tools/fetch-data.sh fetches it)", p.display()))?;
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        let got = osm_content(&v);
        if got != *want {
            return Err(format!(
                "{}: its content ({} elements, checksum {got:016x}) is not what the scene is made from ({want:016x} in window.json): fetch it again with tools/fetch-data.sh, or, to bake from other data, take osm_content out of the folder's window.json and give --own-inputs",
                p.display(),
                v["elements"].as_array().map_or(0, |a| a.len())
            ));
        }
    }
    Ok(())
}

/// The OSM data of a scene: `osm.json` (roads, railway, coastline) and, if present,
/// `osm_extra.json` (buildings, bridges, tunnels, waterways, land use, walls, tagged
/// nodes). Both are Overpass JSON with `out tags geom`. Ways in both files are kept once.
pub fn read_osm_all(dir: &Path, frame: &LocalFrame) -> Result<(Vec<Way>, Vec<Node>), String> {
    let mut ways = Vec::new();
    let mut nodes = Vec::new();
    for (file, required) in [("osm.json", true), ("osm_extra.json", false)] {
        let p = dir.join(file);
        if !required && !p.exists() {
            continue;
        }
        let (w, n) = read_osm_file(&p, frame)?;
        ways.extend(w);
        nodes.extend(n);
    }
    ways.sort_by_key(|w| w.id);
    ways.dedup_by_key(|w| w.id);
    nodes.sort_by_key(|n| n.id);
    nodes.dedup_by_key(|n| n.id);
    Ok((ways, nodes))
}

pub fn read_osm(dir: &Path, frame: &LocalFrame) -> Result<Vec<Way>, String> {
    Ok(read_osm_all(dir, frame)?.0)
}

fn read_osm_file(p: &Path, frame: &LocalFrame) -> Result<(Vec<Way>, Vec<Node>), String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut ways = Vec::new();
    let mut nodes = Vec::new();
    for e in v["elements"].as_array().ok_or(format!("{}: no elements", p.display()))? {
        if e["type"] == "node" {
            if let (Some(id), Some(lat), Some(lon)) = (e["id"].as_u64(), e["lat"].as_f64(), e["lon"].as_f64()) {
                nodes.push(Node { id, tags: tags_of(e), p: frame.latlon_to_local(lat, lon) });
            }
            continue;
        }
        if e["type"] != "way" {
            continue;
        }
        let id = e["id"].as_u64().unwrap_or(0);
        let tags = tags_of(e);
        let pts: Vec<[f64; 2]> = e["geometry"]
            .as_array()
            .map(|g| {
                g.iter()
                    .filter_map(|q| Some(frame.latlon_to_local(q["lat"].as_f64()?, q["lon"].as_f64()?)))
                    .collect()
            })
            .unwrap_or_default();
        if pts.len() >= 2 {
            ways.push(Way { id, tags, pts });
        }
    }
    Ok((ways, nodes))
}

/// A water area of OSM (`natural=water`): a closed way, or a multipolygon relation with
/// its member ways joined into rings.
#[derive(Clone, Debug)]
pub struct WaterArea {
    pub id: u64,
    pub name: String,
    /// The `water` tag (lake, reservoir, river, ...; empty if none).
    pub kind: String,
    /// Closed rings without the repeated last point: the outlines, and the islands in them.
    pub outer: Vec<Vec<[f64; 2]>>,
    pub inner: Vec<Vec<[f64; 2]>>,
}

/// Join open pieces into closed rings by their end points (equal to the centimetre, as OSM
/// nodes shared by two ways are); pieces that do not close are dropped.
fn join_rings(mut pieces: Vec<Vec<[f64; 2]>>) -> Vec<Vec<[f64; 2]>> {
    let key = |p: [f64; 2]| ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64);
    let mut rings = Vec::new();
    while let Some(mut cur) = pieces.pop() {
        loop {
            if cur.len() >= 4 && key(cur[0]) == key(cur[cur.len() - 1]) {
                cur.pop();
                rings.push(cur);
                break;
            }
            let end = key(cur[cur.len() - 1]);
            let Some(j) = pieces.iter().position(|q| key(q[0]) == end || key(q[q.len() - 1]) == end) else { break };
            let mut q = pieces.remove(j);
            if key(q[0]) != end {
                q.reverse();
            }
            cur.extend(q.into_iter().skip(1));
        }
    }
    rings
}

/// The water areas of a scene, from `osm_water.json` if the data folder has one (Overpass
/// JSON with `out geom`: ways and relations tagged `natural=water`, over the whole
/// panorama): rings in the local frame. Sorted by OSM id (relations after ways).
pub fn read_water(dir: &Path, frame: &LocalFrame) -> Result<Vec<WaterArea>, String> {
    let p = dir.join("osm_water.json");
    if !p.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    let line = |g: &serde_json::Value| -> Vec<[f64; 2]> {
        g.as_array().map(|g| g.iter().filter_map(|q| Some(frame.latlon_to_local(q["lat"].as_f64()?, q["lon"].as_f64()?))).collect()).unwrap_or_default()
    };
    let mut out = Vec::new();
    for e in v["elements"].as_array().ok_or(format!("{}: no elements", p.display()))? {
        let tags = tags_of(e);
        let tag = |k: &str| tags.iter().find(|t| t.0 == k).map(|t| t.1.clone()).unwrap_or_default();
        if tag("natural") != "water" {
            continue;
        }
        let id = e["id"].as_u64().unwrap_or(0);
        let (outer, inner, rel) = if e["type"] == "way" {
            (join_rings(vec![line(&e["geometry"])].into_iter().filter(|l| l.len() >= 4).collect()), Vec::new(), false)
        } else if e["type"] == "relation" {
            let (mut o, mut i) = (Vec::new(), Vec::new());
            for m in e["members"].as_array().map(|m| m.as_slice()).unwrap_or(&[]) {
                let l = line(&m["geometry"]);
                if m["type"] == "way" && l.len() >= 2 {
                    if m["role"] == "inner" { i.push(l) } else { o.push(l) }
                }
            }
            (join_rings(o), join_rings(i), true)
        } else {
            continue;
        };
        if !outer.is_empty() {
            out.push((rel, WaterArea { id, name: tag("name"), kind: tag("water"), outer, inner }));
        }
    }
    out.sort_by_key(|(rel, w)| (*rel, w.id));
    Ok(out.into_iter().map(|(_, w)| w).collect())
}

/// The DEM as a local-frame grid of pixel-centre samples (NaN = no data).
#[derive(Clone)]
pub struct Dem {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub nx: usize,
    pub nz: usize,
    pub h: Vec<f64>,
}

impl Dem {
    pub fn at(&self, i: usize, k: usize) -> f64 {
        self.h[k * self.nx + i]
    }

    /// The sample before `x` along an axis of `n` samples from `x0`, and how far past it `x`
    /// lies [cells]. Where the samples lie on whole multiples of the cell the share is taken
    /// from the frame's own zero: measured from `x0`, its last digits change with the window.
    fn part(x: f64, x0: f64, cell: f64, n: usize) -> (usize, f64) {
        let first = x0 / cell;
        let (at, first) = if first.fract() == 0.0 { (x / cell, first) } else { ((x - x0) / cell, 0.0) };
        let i = (at.floor() - first).clamp(0.0, (n - 2) as f64);
        (i as usize, (at - (first + i)).clamp(0.0, 1.0 - 1e-9))
    }

    /// Bilinear sample ignoring missing data (NaN if all four are missing).
    pub fn sample(&self, x: f64, z: f64) -> f64 {
        let ((i, u), (k, v)) = (Self::part(x, self.x0, self.cell, self.nx), Self::part(z, self.z0, self.cell, self.nz));
        let mut acc = 0.0;
        let mut w = 0.0;
        for (di, dk, ww) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
            let h = self.at(i + di, k + dk);
            if h.is_finite() && ww > 0.0 {
                acc += h * ww;
                w += ww;
            }
        }
        if w > 1e-9 {
            acc / w
        } else {
            f64::NAN
        }
    }
}

#[cfg(test)]
#[test]
fn a_height_is_the_same_whatever_window_was_read() {
    let ground = |x0: f64, n: usize| Dem { x0, z0: x0, cell: 2.0, nx: n, nz: n, h: (0..n * n).map(|j| ((x0 + 2.0 * (j % n) as f64) * 0.013).sin() * 40.0 + ((x0 + 2.0 * (j / n) as f64) * 0.007).cos() * 90.0).collect() };
    let (whole, part) = (ground(-2560.0, 2561), ground(-512.0, 513));
    for j in 0..5000 {
        let p = [0.1931 * j as f64 - 480.0, 480.0 - 0.1877 * j as f64];
        assert_eq!(whole.sample(p[0], p[1]).to_bits(), part.sample(p[0], p[1]).to_bits(), "at {p:?}");
    }
}

/// `d` grown to start at whole multiples of `a` [m] in x and z (its nodes lie at whole
/// multiples of its cell, as a world frame's do: `read_lidar`), the nodes added holding no
/// data. In a world frame every area's grids then lay their nodes and their tiles on the
/// same places of the level-5 cell's frame (`world::GRID_ANCHOR`).
pub fn anchored(d: &Dem, a: f64) -> Result<Dem, String> {
    let whole = |v: f64| (v / d.cell).round() * d.cell == v;
    if !whole(d.x0) || !whole(d.z0) || (a / d.cell).fract() != 0.0 {
        return Err(format!("terrain: a grid at ({}, {}) every {} m is not on the frame's nodes", d.x0, d.z0, d.cell));
    }
    let (x0, z0) = ((d.x0 / a).floor() * a, (d.z0 / a).floor() * a);
    let (di, dk) = (((d.x0 - x0) / d.cell).round() as usize, ((d.z0 - z0) / d.cell).round() as usize);
    let (nx, nz) = (d.nx + di, d.nz + dk);
    let mut h = vec![f64::NAN; nx * nz];
    for k in 0..d.nz {
        h[(k + dk) * nx + di..(k + dk) * nx + di + d.nx].copy_from_slice(&d.h[k * d.nx..(k + 1) * d.nx]);
    }
    Ok(Dem { x0, z0, cell: d.cell, nx, nz, h })
}

/// The window's grid: pixel centres every `m.cell` metres inside the bbox, row 0 at the
/// north edge (local z grows southwards).
fn window_grid(frame: &LocalFrame, m: &Manifest) -> (f64, f64, usize, usize) {
    let c = m.cell;
    let nx = ((m.bbox[2] - m.bbox[0]) / c).floor() as usize;
    let nz = ((m.bbox[3] - m.bbox[1]) / c).floor() as usize;
    let p = frame.to_local([m.bbox[0] + 0.5 * c, m.bbox[3] - 0.5 * c]);
    (p[0], p[1], nx, nz)
}

/// Latitude / longitude bounds of the window (with a 100 m margin).
fn window_bounds(m: &Manifest) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for e in [m.bbox[0] - 100.0, m.bbox[2] + 100.0] {
        for n in [m.bbox[1] - 100.0, m.bbox[3] + 100.0] {
            let ll = utm_to_latlon(e, n, m.zone);
            b = [b[0].min(ll[1]), b[1].min(ll[0]), b[2].max(ll[1]), b[3].max(ll[0])];
        }
    }
    b
}

/// Resample a geographic mosaic onto a local grid (bicubic; NaN = no data).
pub fn resample(mosaic: &Mosaic, frame: &LocalFrame, x0: f64, z0: f64, cell: f64, nx: usize, nz: usize) -> Dem {
    let mut h = vec![f64::NAN; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let ll = frame.local_to_latlon([x0 + i as f64 * cell, z0 + k as f64 * cell]);
            h[k * nx + i] = mosaic.sample(ll[0], ll[1]);
        }
    }
    Dem { x0, z0, cell, nx, nz, h }
}

/// The lidar models of the window on one local grid.
#[derive(Clone)]
pub struct Lidar {
    /// Bare-earth terrain model.
    pub dtm: Dem,
    /// First-return surface model (ground, vegetation, buildings, bridge decks), if its
    /// tiles are there.
    pub dsm: Option<Dem>,
    pub tiles: Vec<String>,
    /// How the tiles were brought onto the grid.
    pub note: String,
}

fn utm_grid_to_dem(g: &crate::mosaic::UtmGrid, frame: &LocalFrame) -> Dem {
    let p = frame.to_local([g.e0, g.n0]);
    Dem { x0: p[0], z0: p[1], cell: g.cell, nx: g.nx, nz: g.nz, h: g.h.clone() }
}

/// The national lidar models of the window. The distributed tiles are geographic pixels
/// made by nearest-neighbour resampling of a UTM grid (`m.cell` m); when that is detected
/// (see `Mosaic::lattice`) the grid's own nodes are recovered and the scene's grid is
/// that grid (its nodes within the window bbox); otherwise the tiles are resampled
/// bicubically onto the window's grid.
pub fn read_lidar(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Lidar, String> {
    if m.terrain_format == TerrainFormat::AscUtm {
        return read_lidar_asc(dir, frame, m);
    }
    if m.terrain_format == TerrainFormat::GeoTiffUtm {
        return read_dem_utm(dir, frame, m);
    }
    if frame.tangent.is_some() {
        return read_lidar_geotiff_frame(dir, frame, m);
    }
    let bounds = Some(window_bounds(m));
    let dtm_m = Mosaic::load(&dir.join(&m.dtm_dir), bounds)?;
    let mut tiles = dtm_m.files.clone();
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm_m = if dsm_path.is_dir() { Some(Mosaic::load(&dsm_path, bounds)?) } else { None };
    if let Some(s) = &dsm_m {
        tiles.extend(s.files.iter().cloned());
    }
    let ub = [m.bbox[0], m.bbox[1], m.bbox[2], m.bbox[3]];
    match dtm_m.lattice(m.zone, m.cell) {
        Some((phase, rate)) => {
            let g = dtm_m.reconstruct(m.zone, phase, m.cell, ub);
            let dtm = utm_grid_to_dem(&g, frame);
            let mut note = format!(
                "terrain model: nearest-neighbour copy of a {} m UTM grid detected (nodes at E = {:.2}, N = {:.2} mod {} m; {:.0} % of same-node pixel pairs equal); {} nodes recovered, {} skipped rows filled along the columns",
                m.cell,
                phase[0],
                phase[1],
                m.cell,
                100.0 * rate,
                g.h.iter().filter(|v| v.is_finite()).count() - g.filled,
                g.filled
            );
            let dsm = dsm_m.as_ref().map(|s| match s.lattice(m.zone, m.cell) {
                Some((p2, _)) if (p2[0] - phase[0]).abs() < 0.05 && (p2[1] - phase[1]).abs() < 0.05 => {
                    let sg = s.reconstruct(m.zone, phase, m.cell, ub);
                    note += &format!("; surface model: same grid, {} skipped rows filled", sg.filled);
                    utm_grid_to_dem(&sg, frame)
                }
                other => {
                    note += &format!("; surface model: {:?}, resampled bicubically", other.map(|o| o.0));
                    resample(s, frame, dtm.x0, dtm.z0, dtm.cell, dtm.nx, dtm.nz)
                }
            });
            Ok(Lidar { dtm, dsm, tiles, note })
        }
        None => {
            let (x0, z0, nx, nz) = window_grid(frame, m);
            let dtm = resample(&dtm_m, frame, x0, z0, m.cell, nx, nz);
            let dsm = dsm_m.as_ref().map(|s| resample(s, frame, x0, z0, m.cell, nx, nz));
            Ok(Lidar { dtm, dsm, tiles, note: "tiles resampled bicubically onto the window grid".into() })
        }
    }
}

/// The lidar models of a window whose tiles are ASCII grids in its own UTM zone (see
/// [`crate::ascgrid`]): block-averaged onto the window's grid, whose nodes are the block
/// centres. The surface model takes the terrain model's grid.
fn read_lidar_asc(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Lidar, String> {
    if frame.tangent.is_some() {
        return read_lidar_asc_frame(dir, frame, m);
    }
    let (g, mut tiles) = crate::ascgrid::load(&dir.join(&m.dtm_dir), m.bbox, m.cell)?;
    let valid = g.h.iter().filter(|v| v.is_finite()).count();
    let mut note = format!(
        "terrain model: {} ASCII grid tiles block-averaged onto the {} m grid (nodes at E = {:.2}, N = {:.2} mod {} m); {} of {} nodes carry data",
        tiles.len(),
        m.cell,
        g.e0.rem_euclid(m.cell),
        g.n0.rem_euclid(m.cell),
        m.cell,
        valid,
        g.h.len()
    );
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm = if dsm_path.is_dir() {
        let (sg, files) = crate::ascgrid::load(&dsm_path, m.bbox, m.cell)?;
        note += &format!("; surface model: {} tiles, same grid", files.len());
        tiles.extend(files);
        Some(utm_grid_to_dem(&sg, frame))
    } else {
        None
    };
    Ok(Lidar { dtm: utm_grid_to_dem(&g, frame), dsm, tiles, note })
}

/// `read_lidar_asc` in a world frame: the tiles block-averaged onto 2 m nodes at whole
/// multiples of the cell in the frame (`ascgrid::load_frame`), the nodes the game's ground
/// lattice is anchored on (`SceneTerrain::natural`), so the felt ground takes them as they
/// are, with no resampling.
fn read_lidar_asc_frame(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Lidar, String> {
    let to_local = |u: [f64; 2]| frame.to_local(u);
    let dem = |g: crate::ascgrid::LocalGrid| Dem { x0: g.x0, z0: g.z0, cell: g.cell, nx: g.nx, nz: g.nz, h: g.h };
    let (g, mut tiles) = crate::ascgrid::load_frame(&dir.join(&m.dtm_dir), m.bbox, m.cell, &to_local)?;
    let valid = g.h.iter().filter(|v| v.is_finite()).count();
    let mut note = format!(
        "terrain model: {} ASCII grid tiles block-averaged onto the world frame's {} m nodes (whole multiples of {} m); {} of {} nodes carry data",
        tiles.len(),
        m.cell,
        m.cell,
        valid,
        g.h.len()
    );
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm = if dsm_path.is_dir() {
        let (sg, files) = crate::ascgrid::load_frame(&dsm_path, m.bbox, m.cell, &to_local)?;
        note += &format!("; surface model: {} tiles, same nodes", files.len());
        tiles.extend(files);
        Some(dem(sg))
    } else {
        None
    };
    Ok(Lidar { dtm: dem(g), dsm, tiles, note })
}

/// A window whose terrain is a coarser elevation model in projected GeoTIFF files of any
/// UTM zone ([`crate::utmdem`]): interpolated bicubically onto the window's grid, or in a
/// world frame onto 2 m nodes at whole multiples of the cell in the frame (the nodes the
/// game's ground lattice is anchored on, as `read_lidar_asc_frame`'s). No surface model.
fn read_dem_utm(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Lidar, String> {
    let b = window_bounds(m);
    let posts = crate::utmdem::load(&dir.join(&m.dtm_dir), [b[1], b[0], b[3], b[2]])?;
    let (x0, z0, nx, nz, nodes) = if frame.tangent.is_some() {
        let to_local = |u: [f64; 2]| frame.to_local(u);
        let [i0, k0, i1, k1] = crate::ascgrid::frame_nodes(m.bbox, m.cell, &to_local);
        if i1 <= i0 || k1 <= k0 {
            return Err("terrain: the window is smaller than a cell".into());
        }
        (i0 as f64 * m.cell, k0 as f64 * m.cell, (i1 - i0 + 1) as usize, (k1 - k0 + 1) as usize, format!("the world frame's {} m nodes (whole multiples of {} m)", m.cell, m.cell))
    } else {
        let (x0, z0, nx, nz) = window_grid(frame, m);
        (x0, z0, nx, nz, format!("the window's {} m grid", m.cell))
    };
    let h = crate::utmdem::resample(&posts, frame, x0, z0, m.cell, nx, nz);
    let valid = h.iter().filter(|v| v.is_finite()).count();
    let files: Vec<String> = posts.iter().map(|p| p.file.clone()).collect();
    let note = format!(
        "terrain model: a {} m elevation model, not lidar: {} GeoTIFF file{} in UTM zone {} ({}), its posts interpolated bicubically onto {}; {} of {} nodes carry data",
        posts[0].cell,
        posts.len(),
        if posts.len() == 1 { "" } else { "s" },
        posts.iter().map(|p| p.zone.to_string()).collect::<Vec<_>>().join(", "),
        files.join(", "),
        nodes,
        valid,
        h.len()
    );
    Ok(Lidar { dtm: Dem { x0, z0, cell: m.cell, nx, nz, h }, dsm: None, tiles: files, note })
}

/// `read_lidar` in a world frame: the UTM grid under the geographic pixels recovered as
/// the UTM bake recovers it (`Mosaic::lattice`, `Mosaic::reconstruct`: the same nodes),
/// then block-averaged onto 2 m nodes at whole multiples of the cell in the frame
/// (`ascgrid::grid_frame`), as `read_lidar_asc_frame` does with the ASCII grid tiles:
/// the nodes the game's ground lattice is anchored on. Nodes no source node falls in are
/// holes, filled as any lidar hole. The surface model takes the same nodes when its
/// pixels copy the same grid, else it is sampled bicubically at them.
fn read_lidar_geotiff_frame(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Lidar, String> {
    let bounds = Some(window_bounds(m));
    let dtm_m = Mosaic::load(&dir.join(&m.dtm_dir), bounds)?;
    let mut tiles = dtm_m.files.clone();
    let dsm_path = dir.join(&m.dsm_dir);
    let dsm_m = if dsm_path.is_dir() { Some(Mosaic::load(&dsm_path, bounds)?) } else { None };
    if let Some(s) = &dsm_m {
        tiles.extend(s.files.iter().cloned());
    }
    let ub = [m.bbox[0], m.bbox[1], m.bbox[2], m.bbox[3]];
    let Some((phase, rate)) = dtm_m.lattice(m.zone, m.cell) else {
        return Err(format!("{}: no {} m UTM grid found under the geographic pixels: a world frame reads them only as a copy of one", m.dtm_dir, m.cell));
    };
    let to_local = |u: [f64; 2]| frame.to_local(u);
    let dem = |g: crate::ascgrid::LocalGrid| Dem { x0: g.x0, z0: g.z0, cell: g.cell, nx: g.nx, nz: g.nz, h: g.h };
    let g = dtm_m.reconstruct(m.zone, phase, m.cell, ub);
    let lg = crate::ascgrid::grid_frame(&g, ub, m.cell, &to_local)?;
    let valid = lg.h.iter().filter(|v| v.is_finite()).count();
    let mut note = format!(
        "terrain model: nearest-neighbour copy of a {} m UTM grid detected (nodes at E = {:.2}, N = {:.2} mod {} m; {:.0} % of same-node pixel pairs equal); {} nodes recovered, {} skipped rows filled along the columns; block-averaged onto the world frame's {} m nodes (whole multiples of {} m): {} of {} nodes carry data",
        m.cell,
        phase[0],
        phase[1],
        m.cell,
        100.0 * rate,
        g.h.iter().filter(|v| v.is_finite()).count() - g.filled,
        g.filled,
        m.cell,
        m.cell,
        valid,
        lg.h.len()
    );
    drop(g);
    let dtm = dem(lg);
    let dsm = match &dsm_m {
        None => None,
        Some(s) => Some(match s.lattice(m.zone, m.cell) {
            Some((p2, _)) if (p2[0] - phase[0]).abs() < 0.05 && (p2[1] - phase[1]).abs() < 0.05 => {
                let sg = s.reconstruct(m.zone, phase, m.cell, ub);
                note += &format!("; surface model: same grid, {} skipped rows filled, same nodes", sg.filled);
                dem(crate::ascgrid::grid_frame(&sg, ub, m.cell, &to_local)?)
            }
            other => {
                note += &format!("; surface model: {:?}, sampled bicubically at the nodes", other.map(|o| o.0));
                resample(s, frame, dtm.x0, dtm.z0, dtm.cell, dtm.nx, dtm.nz)
            }
        }),
    };
    Ok(Lidar { dtm, dsm, tiles, note })
}

/// COMPARISON INPUT ONLY (not used to bake): the regional 2 m terrain model `dem_2m.tif`
/// (ETRS89 / UTM, PixelIsArea), if present, on its own grid.
pub fn read_sitr(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<Dem, String> {
    let p = dir.join("dem_2m.tif");
    let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let r = tiff::read_f32(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    let px = r.pixel.map_or(2.0, |p| p[0]);
    let origin = r.origin.unwrap_or([m.bbox[0], m.bbox[3]]);
    let nodata = r.nodata.unwrap_or(-9999.0);
    // Pixel (i, j) centre: E = ox + (i + 0.5) px, N = oy - (j + 0.5) px. Row 0 is north, so
    // local z (south) increases with j.
    let c = frame.to_local([origin[0] + 0.5 * px, origin[1] - 0.5 * px]);
    let h = r
        .data
        .iter()
        .map(|&v| {
            let v = v as f64;
            if !v.is_finite() || v > 1e30 || v < -100.0 || v == nodata {
                f64::NAN
            } else {
                v
            }
        })
        .collect();
    Ok(Dem { x0: c[0], z0: c[1], cell: px, nx: r.width, nz: r.height, h })
}

/// The orthophoto measurements a bake uses (from the tiles, or from the measurement cache
/// without them): see `ocache`.
pub use super::ocache::Ortho;

/// The orthophoto tiles as one sampler in the local frame (RGB 0..255).
pub struct OrthoTiles {
    tiles: Vec<([f64; 4], u32, u32, Vec<u8>)>,
    px: f64,
    /// Tiles overlapping each ORTHO_CELL square.
    index: std::collections::HashMap<(i64, i64), Vec<usize>>,
    /// In a world frame (`geo::Tangent`), turned against the tiles' UTM grid: the frame and
    /// each tile's UTM bbox [e0, n0, e1, n1]; a point is taken to UTM and sampled there.
    /// (The tiles' entries above then hold their outline's bounding box in the frame, for
    /// the index.)
    world: Option<(LocalFrame, Vec<[f64; 4]>)>,
}

const ORTHO_CELL: f64 = 200.0;

impl OrthoTiles {
    pub fn load(dir: &Path, frame: &LocalFrame, m: &Manifest) -> Result<OrthoTiles, String> {
        let mut tiles = Vec::new();
        for (f, bb) in &m.tiles {
            let p = dir.join(f);
            let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).map_err(|e| format!("{}: {e}", p.display()))?.to_rgb8();
            let (w, h) = img.dimensions();
            // Local bbox [x0, x1, z0, z1]: top-left is (xmin, ymax). (In a world frame: the
            // bounding box of the tile's turned outline.)
            let local = if frame.tangent.is_some() {
                let c = [[bb[0], bb[1]], [bb[2], bb[1]], [bb[0], bb[3]], [bb[2], bb[3]]].map(|u| frame.to_local(u));
                [c.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min), c.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max), c.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min), c.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max)]
            } else {
                let a = frame.to_local([bb[0], bb[3]]);
                let b = frame.to_local([bb[2], bb[1]]);
                [a[0], b[0], a[1], b[1]]
            };
            tiles.push((local, w, h, img.into_raw()));
        }
        let world = frame.tangent.is_some().then(|| (*frame, m.tiles.iter().map(|(_, bb)| *bb).collect()));
        let mut index: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
        for (ti, (bb, ..)) in tiles.iter().enumerate() {
            for i in (bb[0] / ORTHO_CELL).floor() as i64..=(bb[1] / ORTHO_CELL).floor() as i64 {
                for k in (bb[2] / ORTHO_CELL).floor() as i64..=(bb[3] / ORTHO_CELL).floor() as i64 {
                    index.entry((i, k)).or_default().push(ti);
                }
            }
        }
        Ok(OrthoTiles { tiles, px: m.ortho_px, index, world })
    }

    /// Bilinear RGB at local (x, z), None outside the tiles.
    pub fn rgb(&self, x: f64, z: f64) -> Option<[f64; 3]> {
        let cands = self.index.get(&((x / ORTHO_CELL).floor() as i64, (z / ORTHO_CELL).floor() as i64))?;
        let utm = self.world.as_ref().map(|(f, _)| f.to_utm([x, z]));
        for &ti in cands {
            let (bb, w, h, data) = &self.tiles[ti];
            // (the pixel's place in the tile: in the frame, or in UTM in a world frame)
            let (fx, fz) = match (utm, &self.world) {
                (Some(u), Some((_, ub))) => {
                    let b = ub[ti];
                    if u[0] < b[0] || u[0] >= b[2] || u[1] <= b[1] || u[1] > b[3] {
                        continue;
                    }
                    ((u[0] - b[0]) / self.px - 0.5, (b[3] - u[1]) / self.px - 0.5)
                }
                _ => {
                    if x < bb[0] || x >= bb[1] || z < bb[2] || z >= bb[3] {
                        continue;
                    }
                    ((x - bb[0]) / self.px - 0.5, (z - bb[2]) / self.px - 0.5)
                }
            };
            let fx = fx.clamp(0.0, *w as f64 - 1.001);
            let fz = fz.clamp(0.0, *h as f64 - 1.001);
            let (i, k) = (fx as usize, fz as usize);
            let (u, v) = (fx - i as f64, fz - k as f64);
            let px = |i: usize, k: usize, c: usize| data[(k * *w as usize + i) * 3 + c] as f64;
            let mut out = [0.0; 3];
            for (c, o) in out.iter_mut().enumerate() {
                let top = px(i, k, c) * (1.0 - u) + px(i + 1, k, c) * u;
                let bot = px(i, k + 1, c) * (1.0 - u) + px(i + 1, k + 1, c) * u;
                *o = top * (1.0 - v) + bot * v;
            }
            return Some(out);
        }
        None
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
}

#[cfg(test)]
mod osm_content_tests {
    use super::*;

    /// The checksum is of the content: not of the order of the elements, of the tags in
    /// them, or of the header; a moved point, a changed tag or a lost member changes it.
    #[test]
    fn content_checksum_ignores_order_and_header() {
        let a: serde_json::Value = serde_json::from_str(
            r#"{"generator":"x","osm3s":{"timestamp_osm_base":"2026-12-16T22:18:09Z"},"elements":[
            {"type":"way","id":7,"tags":{"highway":"primary","name":"Via Cappuccini","surface":"asphalt"},"geometry":[{"lat":45.0,"lon":10.0},{"lat":45.001,"lon":10.0}]},
            {"type":"node","id":3,"lat":45.5,"lon":10.5,"tags":{"place":"town"}},
            {"type":"relation","id":9,"tags":{"natural":"water"},"members":[{"type":"way","ref":11,"role":"outer","geometry":[{"lat":45.0,"lon":10.0},{"lat":45.1,"lon":10.0}]}]}]}"#,
        )
        .unwrap();
        let b: serde_json::Value = serde_json::from_str(
            r#"{"generator":"y","osm3s":{"timestamp_osm_base":"2026-12-18T07:23:42Z"},"elements":[
            {"type":"relation","id":9,"members":[{"type":"way","ref":11,"role":"outer","geometry":[{"lat":45.0,"lon":10.0},{"lat":45.1,"lon":10.0}]}],"tags":{"natural":"water"}},
            {"type":"node","id":3,"tags":{"place":"town"},"lon":10.5,"lat":45.5},
            {"type":"way","id":7,"tags":{"surface":"asphalt","name":"Via Cappuccini","highway":"primary"},"geometry":[{"lat":45.0,"lon":10.0},{"lat":45.001,"lon":10.0}]}]}"#,
        )
        .unwrap();
        let sum = osm_content(&a);
        assert_eq!(osm_content(&b), sum);
        for (from, to) in [("45.001", "45.002"), ("asphalt", "sett"), ("\"role\":\"outer\"", "\"role\":\"inner\""), ("\"id\":7", "\"id\":8"), ("10.5", "10.6")] {
            let text = serde_json::to_string(&a).unwrap();
            assert!(text.contains(from), "{from}");
            let c: serde_json::Value = serde_json::from_str(&text.replacen(from, to, 1)).unwrap();
            assert_ne!(osm_content(&c), sum, "{from} -> {to}");
        }
    }
}

#[cfg(test)]
mod tracked_tests {
    use super::*;

    #[test]
    fn a_folder_with_another_window_is_refused() {
        let at = std::env::temp_dir().join(format!("m7-tracked-{}", std::process::id()));
        let (kept, other) = (at.join("kept"), at.join("other"));
        let mut window: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/busa/window.json")).unwrap()).unwrap();
        // (a checksum of one map file alone)
        window["osm_content"] = serde_json::json!({ "osm.json": "0" });
        let window = window.to_string();
        for d in [&kept, &other] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("window.json"), &window).unwrap();
            std::fs::write(d.join("ortho.json"), "{}").unwrap();
        }
        // (files the bake does not read, and the map the window has a checksum of, are not compared)
        std::fs::write(kept.join(".DS_Store"), "x").unwrap();
        std::fs::write(kept.join("osm.json"), "one fetch").unwrap();
        std::fs::write(other.join("osm.json"), "another fetch").unwrap();
        assert_eq!(same_files(&kept, &other).unwrap(), ["window.json", "ortho.json"]);
        // (a map file only the given folder has would be read by the bake)
        std::fs::write(other.join("osm_water.json"), "{}").unwrap();
        assert!(same_files(&kept, &other).unwrap_err().contains("osm_water.json is there"));
        std::fs::remove_file(other.join("osm_water.json")).unwrap();
        std::fs::write(other.join("window.json"), window.replacen('1', "2", 1)).unwrap();
        std::fs::remove_file(other.join("ortho.json")).unwrap();
        let e = same_files(&kept, &other).unwrap_err();
        assert!(e.contains("window.json differs") && e.contains("ortho.json is missing"), "{e}");
        std::fs::remove_dir_all(&at).unwrap();
    }

    /// The refusal names the folder beside the wrong one that has the same inputs, the map's
    /// content with them; not one with the same window and another map.
    #[test]
    fn the_refusal_names_the_folder_that_was_meant() {
        let at = std::env::temp_dir().join(format!("m7-meant-{}", std::process::id()));
        let map = |id: u64| format!(r#"{{"elements":[{{"type":"node","id":{id},"lat":45.5,"lon":10.5}}]}}"#);
        let mut window: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/busa/window.json")).unwrap()).unwrap();
        window["osm_content"] = serde_json::json!({ "osm.json": format!("{:016x}", osm_content(&serde_json::from_str(&map(1)).unwrap())) });
        let folder = |name: &str, window: &str, id: u64| {
            let d = at.join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("window.json"), window).unwrap();
            std::fs::write(d.join("osm.json"), map(id)).unwrap();
            d
        };
        let text = window.to_string();
        let kept = folder("tracked/scene", &text, 1);
        let (wrong, edited, right) = (folder("maps/wrong", &format!("{text} "), 1), folder("maps/edited", &text, 2), folder("maps/right", &text, 1));
        assert!(check_against(&kept, &right).unwrap().contains("the same as in"));
        for d in [&wrong, &edited] {
            let e = check_against(&kept, d).unwrap_err();
            let expected = e.lines().find(|l| l.contains("expected:")).unwrap_or_else(|| panic!("{e}"));
            assert!(expected.ends_with("right") && !expected.contains("edited"), "{e}");
        }
        assert!(check_against(&kept, &at.join("nowhere")).unwrap_err().contains("no such folder"));
        std::fs::remove_dir_all(&at).unwrap();
    }
}

#[cfg(test)]
mod frame_lidar_tests {
    use super::*;
    use crate::geo::latlon_to_utm;

    /// Geographic lidar pixels (0.00002 deg, as the national lidar's) made by nearest-
    /// neighbour copy of a 2 m UTM grid of a sloping plane, read in a world frame: the
    /// grid's nodes are recovered and block-averaged onto 2 m nodes at whole multiples of
    /// 2 m in the frame, each node the plain mean of the source nodes in its square.
    #[test]
    fn geographic_tiles_are_block_averaged_onto_the_frame() {
        let dir = std::env::temp_dir().join(format!("m7-geotiff-frame-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("dtm")).unwrap();
        let zone = 33;
        // The source grid: nodes at E = 0.6, N = 1.3 mod 2 m; a plane over them.
        let (pe, pn, cell) = (0.6, 1.3, 2.0);
        let plane = |e: f64, n: f64| 50.0 + 0.05 * (e - 424000.0) - 0.03 * (n - 4208000.0);
        let snap = |v: f64, ph: f64| ph + cell * ((v - ph) / cell).round();
        // A tile of 400 x 400 pixels from (38.03 N, 14.13 E), north-west corner.
        let (w, h, px, corner) = (400usize, 400usize, 0.00002, [14.13, 38.03]);
        let mut data = vec![0.0f32; w * h];
        for r in 0..h {
            for c in 0..w {
                let (lat, lon) = (corner[1] - (r as f64 + 0.5) * px, corner[0] + (c as f64 + 0.5) * px);
                let u = latlon_to_utm(lat, lon, zone);
                data[r * w + c] = plane(snap(u[0], pe), snap(u[1], pn)) as f32;
            }
        }
        std::fs::write(dir.join("dtm/a_DTM.tif"), crate::tiff::tests::geotiff(w, h, &data, [px, px], corner)).unwrap();
        // The window: a UTM box well inside the tile.
        let mid = latlon_to_utm(38.026, 14.134, zone);
        let bbox = [(mid[0] - 250.0).round(), (mid[1] - 300.0).round(), (mid[0] + 250.0).round(), (mid[1] + 300.0).round()];
        let m = Manifest {
            zone,
            origin_utm: mid,
            origin_latlon: [38.026, 14.134],
            bbox,
            tiles: Vec::new(),
            ortho_px: 0.4,
            cell,
            dtm_dir: "dtm".into(),
            dsm_dir: "dsm".into(),
            pano_dir: String::new(),
            terrain_format: TerrainFormat::GeoTiffGeographic,
            osm_content: Vec::new(),
        };
        let frame = LocalFrame::tangent(38.026, 14.134, zone);
        let l = read_lidar(&dir, &frame, &m).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(l.dsm.is_none());
        assert!(l.note.contains("world frame"), "{}", l.note);
        let d = &l.dtm;
        assert_eq!((d.x0 % 2.0, d.z0 % 2.0, d.cell), (0.0, 0.0, 2.0));
        // Inside the window (4 m in from its edges): every node with data is the mean of
        // the source nodes whose positions in the frame fall in its square, found here
        // directly (each node's own position, not interpolated along its row; to the f32 of
        // the pixels); a plane's mean is its value at their centroid, within 1.42 m of the
        // node.
        let (mut inside, mut holes, mut checked) = (0, 0, 0);
        for k in 0..d.nz {
            for i in 0..d.nx {
                let p = [d.x0 + 2.0 * i as f64, d.z0 + 2.0 * k as f64];
                let ll = frame.local_to_latlon(p);
                let u = latlon_to_utm(ll[0], ll[1], zone);
                if u[0] < bbox[0] + 4.0 || u[0] > bbox[2] - 4.0 || u[1] < bbox[1] + 4.0 || u[1] > bbox[3] - 4.0 {
                    continue;
                }
                inside += 1;
                let v = d.at(i, k);
                if !v.is_finite() {
                    holes += 1;
                    continue;
                }
                assert!((v - plane(u[0], u[1])).abs() < 0.0584 * 1.42, "at {p:?}: {v} vs {}", plane(u[0], u[1]));
                if (i + k) % 17 == 0 {
                    let (e0, n0) = (snap(u[0], pe), snap(u[1], pn));
                    let (mut sum, mut n) = (0.0, 0);
                    for a in -2..=2 {
                        for b in -2..=2 {
                            let (e, nn) = (e0 + a as f64 * cell, n0 + b as f64 * cell);
                            let q = frame.to_local([e, nn]);
                            if (q[0] / 2.0 + 0.5).floor() as i64 == (p[0] / 2.0).round() as i64 && (q[1] / 2.0 + 0.5).floor() as i64 == (p[1] / 2.0).round() as i64 {
                                sum += plane(e, nn);
                                n += 1;
                            }
                        }
                    }
                    assert!(n > 0 && (sum / n as f64 - v).abs() < 1e-5, "at {p:?}: {v} vs {} of {n}", sum / n as f64);
                    checked += 1;
                }
            }
        }
        // (the frame is turned about half a degree against the grid here: a square now and
        // then holds no node)
        assert!(inside > 70_000 && checked > 3000, "{inside} {checked}");
        assert!(holes * 50 < inside, "{holes} holes of {inside}");
        eprintln!("{inside} nodes inside, {holes} holes, {checked} checked against the rule");
    }
}
