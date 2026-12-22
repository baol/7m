//! `7m --challenge-fix <id>`: writes a challenge's file (`challenge_file`) from what is
//! found by name in its scene pack. The coast run's start, climb, splits, ways in, towns
//! and finish are named in `road_course` (places, structures, side roads, map points,
//! OpenStreetMap ways); this finds them in the scene (`road_course::resolve`) and writes
//! every point as latitude and longitude, so the game reads points and never searches a
//! scene, and the same file serves the bricks.
//!
//! The file records, in `same_as`, the version the course had when it was found in code
//! (`road_course::version_of`), with the file's own version beside it: times saved under
//! the earlier version stay current while the file is as written.

use crate::road_course::{self, Resolved};
use m7_scene::{Scene, SceneTerrain};
use serde_json::{json, Value};

/// The tool: `id` is the challenge's key ("coast"), `out` where its file goes (default:
/// the user's folder, `challenges/<id>.json`, which the game reads before its own copy).
pub fn run(id: &str, out: Option<&str>) -> Result<String, String> {
    if id != road_course::PLACE.key {
        return Err(format!("only \"{}\" is found by name in a scene", road_course::PLACE.key));
    }
    let road = crate::scene::road(crate::scene::SceneId::TusaCefalu)?;
    let r = road_course::resolve(&road.scene, &road.terrain)?;
    let file = coast_file(&road.scene, &road.terrain, &r);
    let path = match out {
        Some(p) => std::path::PathBuf::from(p),
        None => crate::challenge_file::user_file(id),
    };
    if let Some(dir) = path.parent() {
        crate::store::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = crate::challenge_file::pretty(&file);
    crate::store::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    for (n, why) in &r.dropped {
        println!("left out: {n}: {why}");
    }
    Ok(format!(
        "{}: {} ({} points of route), version {} same as {}",
        path.display(),
        r.describe().lines().next().unwrap_or_default(),
        file["legs"][1]["line"].as_array().map_or(0, Vec::len),
        crate::challenge_file::version_of(&file),
        r.version
    ))
}

/// Latitude and longitude [deg], 8 decimals (about a millimetre).
fn ll(g: &m7_scene::geo::Georef, p: [f64; 2]) -> Value {
    let q = g.latlon(p);
    let r = |x: f64| (x * 1e8).round() / 1e8;
    json!([r(q[0]), r(q[1])])
}

/// A car's yaw at `p` as a compass bearing [deg], through the georeference.
fn bearing(g: &m7_scene::geo::Georef, p: [f64; 2], yaw: f64) -> f64 {
    let a = g.latlon(p);
    let b = g.latlon([p[0] + yaw.cos(), p[1] - yaw.sin()]);
    let d = (b[1] - a[1]) * a[0].to_radians().cos();
    let deg = d.atan2(b[0] - a[0]).to_degrees().rem_euclid(360.0);
    (deg * 1e6).round() / 1e6
}

/// A line kept within `tol` of the points it stands for (Douglas and Peucker), its ends
/// always kept.
pub fn simplify(pts: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let (a, b) = (pts[i], pts[j]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = (dx * dx + dz * dz).max(1e-12);
        let (k, d) = (i + 1..j)
            .map(|k| {
                let p = pts[k];
                let f = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
                (k, (a[0] + f * dx - p[0]).hypot(a[1] + f * dz - p[1]))
            })
            .fold((i, 0.0), |m, x| if x.1 > m.1 { x } else { m });
        if d > tol {
            keep[k] = true;
            stack.push((i, k));
            stack.push((k, j));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// How far a written route may stray from the scene's centre line [m] (a choice: it is
/// what the run is measured along and judged off the route by, in metres; the lines and
/// posts are written as they are, not thinned).
const SIMPLIFY: f64 = 0.05;

/// The coast run's file from the course found in the scene.
pub fn coast_file(scene: &Scene, t: &SceneTerrain, r: &Resolved) -> Value {
    use road_course::{CEFALU_FINISH, RESTAURANT_START, TOWNS};
    let g = m7_scene::world::georef(scene);
    let line = |pts: &[[f64; 2]]| -> Value {
        Value::Array(simplify(pts, SIMPLIFY).into_iter().map(|p| ll(&g, p)).collect())
    };
    let pair = |l: [[f64; 2]; 2]| json!([ll(&g, l[0]), ll(&g, l[1])]);
    let posts = |road: usize, s: f64| pair(road_course::gate_ends(scene, t, road, s));
    let (mid, yaw) = road_course::box_middle(t, r);
    let heading = bearing(&g, mid, yaw);
    let route_road = 0;
    let (lo, hi) = (r.lead.join, r.ins[0].leave);
    let n = ((hi - lo).abs().ceil() as usize).max(1);
    let route: Vec<[f64; 2]> = (0..=n)
        .map(|i| t.road_point(route_road, lo + (hi - lo) * i as f64 / n as f64, 0.0).0)
        .collect();
    let at_along = |m: f64| -> Value {
        if !m.is_finite() {
            return Value::String(if m < 0.0 { "start" } else { "finish" }.into());
        }
        // (A town's end on the route, from along the course.)
        let s = r.lead.join + (m - r.lead.len) * r.dir;
        ll(&g, t.road_point(route_road, s, 0.0).0)
    };
    let mut file = json!({
        "id": road_course::PLACE.key,
        "type": "race",
        "frame": "earth",
        "name": road_course::PLACE.label,
        "description": "From the restaurant on the Lampare beach at Castel di Tusa up to the SS113, west along the coast to Cefalù and through the town to its finish line.",
        "rules": { "start": "line", "one_way": true, "off_route_m": road_course::OFF_ROUTE },
        "words": {
            "record": road_course::PLACE.record_word,
            "missed": road_course::PLACE.missed,
            "armed": road_course::PLACE.armed,
        },
        "start": {
            "name": r.start.name,
            "from": RESTAURANT_START.from,
            "box": { "at": ll(&g, mid), "heading_deg": heading, "size_m": [road_course::BOX_SIDE, road_course::BOX_SIDE] },
            "line": pair(road_course::start_line(t, r)),
            "posts": posts(r.lead.roads[0], r.start.s),
            "board": road_course::board_spot(scene, t, r).map(|q| json!({ "at": ll(&g, q), "heading_deg": heading })),
        },
        "legs": [
            { "name": "the climb", "osm_ways": RESTAURANT_START.ways, "line": line(&r.lead.path) },
            { "name": "the coast road", "osm_ways": scene.roads[route_road].osm, "line": line(&route) },
        ],
        "ways_in": r.ins.iter().zip(CEFALU_FINISH.ways).map(|(w, d)| json!({
            "name": w.name, "osm_ways": d.ways, "line": line(&w.path),
        })).collect::<Vec<_>>(),
        "checkpoints": r.splits.iter().map(|p| json!({
            "name": p.name,
            "kind": "gate",
            "line": pair(road_course::line(t, route_road, p.s, r.dir, road_course::LINE_PAST)),
            "visible": true,
            "from": p.from,
        })).collect::<Vec<_>>(),
        "finish": {
            "name": r.finish.name,
            "from": CEFALU_FINISH.from,
            "line": pair(road_course::finish_line(t, r)),
            "posts": posts(r.finish_road, r.finish.s),
            "either_way": true,
        },
        "towns": r.towns.iter().zip(TOWNS).map(|((n, m, reach), _)| json!({
            "name": n, "from": at_along(m[0]), "to": at_along(m[1]), "reach_m": reach,
        })).collect::<Vec<_>>(),
        "cones": r.mouths.iter().flat_map(|m| m.cones.iter().map(|c| ll(&g, *c))).collect::<Vec<_>>(),
    });
    let own = crate::challenge_file::version_of(&file);
    file["same_as"] = json!([{ "version": r.version, "for": own }]);
    file
}
