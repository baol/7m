//! The buildings of the map against those of the scene bricks baked from it, brick by brick
//! (`m7-bake --count-buildings`): each mapped building is found in the bricks by the corners of
//! its outline, or it is named with the reason it has none.

use super::{feature_file, features, input, spec::Spec};
use crate::bricks::{self, Kind, List, Object};
use crate::format::Building;
use crate::geo::{LocalFrame, Tangent};
use crate::s2cell::Cell;
use crate::Scene;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

type P2 = [f64; 2];

/// A drawn corner this near a mapped outline is of that building [m]: coordinates are kept to
/// the millimetre and a side cut along a road ends on the mapped sides
/// (`features::off_the_roads`, its line within 3 cm).
const NEAR: f64 = 0.1;
/// A building this near the edge of the baked window may be left out with it [m]: the baker
/// asks for the ground 2 m round a footprint, on a grid turned against the window.
const EDGE: f64 = 20.0;
/// Side of the squares buildings are looked up by [m].
const SQUARE: f64 = 50.0;

/// One brick's buildings.
#[derive(Default)]
struct Row {
    mapped: usize,
    outside: usize,
    left_out: usize,
    missing: usize,
    drawn: usize,
    /// Drawn buildings of no mapped outline (from the lidar, landmarks' towers).
    others: usize,
}

/// What a folder of scene bricks draws of the buildings `dir` maps for `spec`; an error lists
/// those missing without a reason. `but` names ways known to have nothing left beside a road.
pub fn buildings(folder: &Path, spec: &Spec, dir: &Path, but: &[u64]) -> Result<String, String> {
    let root = if folder.join(bricks::FOLDER).is_dir() {
        folder.join(bricks::FOLDER)
    } else {
        folder.to_path_buf()
    };
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}"));
    let m = input::read_manifest(dir)?;
    let home = Cell::of_latlon(m.origin_latlon[0], m.origin_latlon[1], bricks::LIST_LEVEL);
    let t = Tangent::cells(m.origin_latlon[0], m.origin_latlon[1]);
    let frame = LocalFrame::of_tangent(t, m.zone);
    let mut drawn: BTreeMap<String, Vec<Building>> = BTreeMap::new();
    let brick_of = |p: P2| {
        let ll = frame.local_to_latlon(p);
        Cell::of_latlon(ll[0], ll[1], 11).token()
    };
    for cell in bricks::index_of(&read(bricks::INDEX)?)? {
        for r in List::from_bytes(&read(&List::path(cell))?)?
            .rows
            .iter()
            .filter(|r| r.kind == Kind::Brick)
        {
            let s = Scene::from_bytes(
                Object::from_bytes(&read(&r.path())?)?
                    .get(b"SCEN")
                    .ok_or(format!("{}: no scene", r.path()))?,
            )?;
            // (the bricks of this scene's frame; a folder holds others)
            if !s
                .world
                .frame
                .is_some_and(|f| f.lat0 == t.lat0 && f.lon0 == t.lon0)
            {
                continue;
            }
            let token = r.cell().token();
            let own = s
                .buildings
                .into_iter()
                .filter(|b| brick_of(features::centroid(&b.pts)) == token)
                .collect();
            drawn.insert(token, own);
        }
    }
    if drawn.is_empty() {
        return Err(format!(
            "{}: no brick of {} (level-5 cell {})",
            root.display(),
            spec.name,
            home.token()
        ));
    }
    let square = |p: P2| {
        (
            (p[0] / SQUARE).floor() as i64,
            (p[1] / SQUARE).floor() as i64,
        )
    };
    let all: Vec<(&String, &Building)> = drawn
        .iter()
        .flat_map(|(t, bs)| bs.iter().map(move |b| (t, b)))
        .collect();
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, (_, b)) in all.iter().enumerate() {
        for q in b.pts.iter().map(|p| square(*p)).collect::<HashSet<_>>() {
            at.entry(q).or_default().push(i);
        }
    }
    let (ways, _) = input::read_osm_all(dir, &frame)?;
    let replaced = feature_file::for_bake(spec.name, None)?
        .0
        .replaced_buildings;
    let mut rows: BTreeMap<String, Row> =
        drawn.keys().map(|t| (t.clone(), Row::default())).collect();
    let mut of_a_way = vec![false; all.len()];
    let mut missing = Vec::new();
    for w in ways
        .iter()
        .filter(|w| w.tag("building").is_some_and(|b| b != "no"))
    {
        let token = brick_of(features::centroid(&w.pts));
        let inside_window = w.pts.iter().map(|p| frame.to_utm(*p)).all(|u| {
            u[0] > m.bbox[0] + EDGE
                && u[0] < m.bbox[2] - EDGE
                && u[1] > m.bbox[1] + EDGE
                && u[1] < m.bbox[3] - EDGE
        });
        let near: HashSet<usize> = outline(&w.pts)
            .iter()
            .flat_map(|p| at.get(&square(*p)).into_iter().flatten().copied())
            .collect();
        let mut found = false;
        for i in near {
            // (three corners: a neighbour shares two at most, on the wall between them)
            if all[i]
                .1
                .pts
                .iter()
                .filter(|p| on_outline(&w.pts, **p))
                .count()
                >= 3
            {
                of_a_way[i] = true;
                found = true;
            }
        }
        let row = rows.entry(token.clone()).or_default();
        row.mapped += 1;
        if found {
            continue;
        }
        if !inside_window {
            row.outside += 1;
        } else if features::building_shape(w).is_none()
            || replaced.iter().any(|r| r.way == w.id)
            || but.contains(&w.id)
        {
            row.left_out += 1;
        } else {
            row.missing += 1;
            let ll = frame.local_to_latlon(features::centroid(&w.pts));
            missing.push(format!(
                "way {} in brick {token}, {:.0} m2, at {:.5}, {:.5}",
                w.id,
                features::area_ccw(&w.pts).abs(),
                ll[0],
                ll[1]
            ));
        }
    }
    for (i, (t, _)) in all.iter().enumerate() {
        let row = rows.get_mut(*t).unwrap();
        row.drawn += 1;
        row.others += !of_a_way[i] as usize;
    }
    let mut said =
        String::from("brick     mapped  outside  left out  missing   drawn  not of the map\n");
    let mut sum = Row::default();
    // (a brick with nothing mapped here is another scene's in the same frame)
    for (t, r) in rows.iter().filter(|r| r.1.mapped > 0) {
        said += &format!(
            "{:8} {:7} {:8} {:9} {:8} {:7} {:8}{}\n",
            t,
            r.mapped,
            r.outside,
            r.left_out,
            r.missing,
            r.drawn,
            r.others,
            if drawn.contains_key(t) {
                ""
            } else {
                "  (no such brick)"
            }
        );
        for (a, b) in [
            (&mut sum.mapped, r.mapped),
            (&mut sum.outside, r.outside),
            (&mut sum.left_out, r.left_out),
            (&mut sum.missing, r.missing),
            (&mut sum.drawn, r.drawn),
            (&mut sum.others, r.others),
        ] {
            *a += b;
        }
    }
    said += &format!(
        "{:8} {:7} {:8} {:9} {:8} {:7} {:8}",
        "all", sum.mapped, sum.outside, sum.left_out, sum.missing, sum.drawn, sum.others
    );
    if missing.is_empty() {
        Ok(said)
    } else {
        Err(format!(
            "{said}\n{} mapped buildings are in no brick:\n  {}",
            missing.len(),
            missing.join("\n  ")
        ))
    }
}

/// Points along an outline, no farther apart than half a square.
fn outline(pts: &[P2]) -> Vec<P2> {
    pts.windows(2)
        .flat_map(|q| {
            let n = ((q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1]) / (0.5 * SQUARE))
                .ceil()
                .max(1.0) as usize;
            (0..=n).map(move |k| {
                let f = k as f64 / n as f64;
                [
                    q[0][0] + f * (q[1][0] - q[0][0]),
                    q[0][1] + f * (q[1][1] - q[0][1]),
                ]
            })
        })
        .collect()
}

fn on_outline(pts: &[P2], p: P2) -> bool {
    pts.windows(2)
        .any(|q| features::seg_dist(q[0], q[1], p) < NEAR)
}
