//! The buildings of the map against those of the scene bricks baked from it, brick by brick
//! (`m7-bake --count-buildings`): each mapped building is found in the bricks by its outline,
//! or counted with the reason it is not there; one without a reason is named.

use super::{feature_file, features, input, spec::Spec};
use crate::bricks::{self, Kind, List, Object};
use crate::format::Building;
use crate::geo::{LocalFrame, Tangent};
use crate::s2cell::Cell;
use crate::s2frame::S2Frame;
use crate::Scene;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

type P2 = [f64; 2];

/// A drawn corner this near a mapped outline is of that building [m]: coordinates are kept to
/// the millimetre and a side cut along a road ends on the mapped sides
/// (`features::off_the_roads`, its line within 3 cm).
const NEAR: f64 = 0.1;
/// A building this near the edge of the baked window may be left out with it [m]: the baker
/// asks for the ground 2 m round a footprint, on a grid turned against the window. The width
/// is assumed, wide enough for that grid's corners; a building it hides is counted `outside`.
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
    /// Not found, and its brick is not in the folder.
    no_brick: usize,
    drawn: usize,
    /// Drawn buildings of no mapped outline (from the lidar, landmarks' towers).
    others: usize,
}

/// Gives `each` the scene bricks of `folder` (the format's folder, or the one that holds it),
/// one by one: the cell and its scene.
fn each_brick(folder: &Path, mut each: impl FnMut(Cell, Scene) -> Result<(), String>) -> Result<(), String> {
    let root = match folder.join(bricks::FOLDER) {
        r if r.is_dir() => r,
        _ => folder.to_path_buf(),
    };
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{}: {e}", root.join(rel).display()));
    for cell in bricks::index_of(&read(bricks::INDEX)?)? {
        let list = List::from_bytes(&read(&List::path(cell))?)?;
        for r in list.rows.iter().filter(|r| r.kind == Kind::Brick) {
            let object = Object::from_bytes(&read(&r.path())?)?;
            let s = Scene::from_bytes(object.get(b"SCEN").ok_or(format!("{}: no scene", r.path()))?)?;
            each(r.cell(), s)?;
        }
    }
    Ok(())
}

/// How many buildings each scene brick of `folder` draws, by the brick's token: those whose
/// middle is in it. Mapped or from the lidar, so houses the map does not have count too.
pub fn drawn(folder: &Path) -> Result<BTreeMap<String, usize>, String> {
    let mut out = BTreeMap::new();
    each_brick(folder, |cell, s| {
        let f = s.world.frame.ok_or(format!("{}: no frame", cell.token()))?;
        let f = S2Frame::of(&Tangent::cells(f.lat0, f.lon0));
        let here = |b: &&Building| {
            let c = features::centroid(&b.pts);
            f.cell(c[0], c[1], 11) == cell
        };
        out.insert(cell.token(), s.buildings.iter().filter(here).count());
        Ok(())
    })?;
    Ok(out)
}

/// What a folder of scene bricks draws of the buildings `dir` maps for `spec`; an error lists
/// those missing without a reason. `but` names ways known to have nothing left beside a road.
pub fn buildings(folder: &Path, spec: &Spec, dir: &Path, but: &[u64]) -> Result<String, String> {
    let m = input::read_manifest(dir)?;
    input::check_osm_content(dir, &m)?;
    let home = Cell::of_latlon(m.origin_latlon[0], m.origin_latlon[1], bricks::LIST_LEVEL);
    let t = Tangent::cells(m.origin_latlon[0], m.origin_latlon[1]);
    let frame = LocalFrame::of_tangent(t, m.zone);
    let mut drawn: BTreeMap<String, Vec<Building>> = BTreeMap::new();
    let brick_of = |p: P2| {
        let ll = frame.local_to_latlon(p);
        Cell::of_latlon(ll[0], ll[1], 11).token()
    };
    each_brick(folder, |cell, s| {
        // (the bricks of this scene's frame; a folder holds others)
        if s.world.frame.is_some_and(|f| f.lat0 == t.lat0 && f.lon0 == t.lon0) {
            let token = cell.token();
            let own = s.buildings.into_iter().filter(|b| brick_of(features::centroid(&b.pts)) == token).collect();
            drawn.insert(token, own);
        }
        Ok(())
    })?;
    if drawn.is_empty() {
        return Err(format!(
            "{}: no brick of {} (level-5 cell {})",
            folder.display(),
            spec.name,
            home.token()
        ));
    }
    let (ways, _) = input::read_osm_all(dir, &frame)?;
    let ways = mapped_buildings(&ways, dir)?;
    let replaced = feature_file::for_bake(spec.name, None)?
        .0
        .replaced_buildings;
    let all: Vec<(&String, &Building)> = drawn
        .iter()
        .flat_map(|(t, bs)| bs.iter().map(move |b| (t, b)))
        .collect();
    let outlines: Vec<&[P2]> = ways.iter().map(|w| w.pts.as_slice()).collect();
    let pieces: Vec<&[P2]> = all.iter().map(|b| b.1.pts.as_slice()).collect();
    let (found, mapped) = matched(&outlines, &pieces);
    let mut rows: BTreeMap<String, Row> =
        drawn.keys().map(|t| (t.clone(), Row::default())).collect();
    let mut missing = Vec::new();
    for (w, found) in ways.iter().zip(found) {
        let token = brick_of(features::centroid(&w.pts));
        let in_window = w.pts.iter().map(|p| frame.to_utm(*p)).all(|u| {
            u[0] > m.bbox[0] + EDGE
                && u[0] < m.bbox[2] - EDGE
                && u[1] > m.bbox[1] + EDGE
                && u[1] < m.bbox[3] - EDGE
        });
        let row = rows.entry(token.clone()).or_default();
        row.mapped += 1;
        if found {
        } else if !in_window {
            row.outside += 1;
        } else if features::building_shape(w).is_none()
            || replaced.iter().any(|r| r.way == w.id)
            || but.contains(&w.id)
        {
            row.left_out += 1;
        } else if !drawn.contains_key(&token) {
            row.no_brick += 1;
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
    for ((t, _), mapped) in all.iter().zip(mapped) {
        let row = rows.get_mut(*t).unwrap();
        row.drawn += 1;
        row.others += !mapped as usize;
    }
    let mut said =
        String::from("brick     mapped  outside  left out  missing  no brick   drawn  not of the map\n");
    let mut sum = Row::default();
    // (a brick with nothing mapped here is another scene's in the same frame)
    for (t, r) in rows.iter().filter(|r| r.1.mapped > 0) {
        said += &format!(
            "{:8} {:7} {:8} {:9} {:8} {:9} {:7} {:8}{}\n",
            t,
            r.mapped,
            r.outside,
            r.left_out,
            r.missing,
            r.no_brick,
            r.drawn,
            r.others,
            if drawn.contains_key(t) {
                ""
            } else {
                "  (brick not in the folder)"
            }
        );
        for (a, b) in [
            (&mut sum.mapped, r.mapped),
            (&mut sum.outside, r.outside),
            (&mut sum.left_out, r.left_out),
            (&mut sum.missing, r.missing),
            (&mut sum.no_brick, r.no_brick),
            (&mut sum.drawn, r.drawn),
            (&mut sum.others, r.others),
        ] {
            *a += b;
        }
    }
    said += &format!(
        "{:8} {:7} {:8} {:9} {:8} {:9} {:7} {:8}",
        "all", sum.mapped, sum.outside, sum.left_out, sum.missing, sum.no_brick, sum.drawn, sum.others
    );
    let mut faults = Vec::new();
    if !missing.is_empty() {
        faults.push(format!("{} mapped buildings are in no brick:\n  {}", missing.len(), missing.join("\n  ")));
    }
    if sum.no_brick > 0 {
        faults.push(format!("{} mapped buildings belong to bricks that are not in {}", sum.no_brick, folder.display()));
    }
    if faults.is_empty() {
        Ok(said)
    } else {
        Err(format!("{said}\n{}", faults.join("\n")))
    }
}

/// The buildings among the map's `ways`; none at all is an error: a folder without its
/// `osm_extra.json`, which holds them, has nothing to count.
fn mapped_buildings<'a>(ways: &'a [input::Way], dir: &Path) -> Result<Vec<&'a input::Way>, String> {
    let found: Vec<&input::Way> = ways
        .iter()
        .filter(|w| w.tag("building").is_some_and(|b| b != "no"))
        .collect();
    if found.is_empty() {
        return Err(format!("{}: no building in its map (osm_extra.json holds them), nothing to count", dir.display()));
    }
    Ok(found)
}

/// Which of the mapped `outlines` (closed) have a building among `pieces`, and which pieces are
/// of an outline. The baker only takes away from an outline, so a piece is of the outline that
/// holds it whole, with a wall on it; of the smallest, where a mapped building stands in
/// another's outline. A neighbour's house shares corners, not its inside.
fn matched(outlines: &[&[P2]], pieces: &[&[P2]]) -> (Vec<bool>, Vec<bool>) {
    let square = |p: P2| p.map(|v| (v / SQUARE).floor() as i64);
    let mut at: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        at.entry(square(p[0])).or_default().push(i);
    }
    let mut of: Vec<Vec<(usize, f64)>> = vec![Vec::new(); pieces.len()];
    for (k, w) in outlines.iter().enumerate() {
        let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
        for p in w.iter() {
            let q = square([p[0] - NEAR, p[1] - NEAR]);
            let r = square([p[0] + NEAR, p[1] + NEAR]);
            for a in 0..2 {
                lo[a] = lo[a].min(q[a]);
                hi[a] = hi[a].max(r[a]);
            }
        }
        for x in lo[0]..=hi[0] {
            for z in lo[1]..=hi[1] {
                for &i in at.get(&[x, z]).into_iter().flatten() {
                    if holds(w, pieces[i]) {
                        of[i].push((k, features::area_ccw(w).abs()));
                    }
                }
            }
        }
    }
    let mut found = vec![false; outlines.len()];
    for ks in &of {
        let least = ks.iter().map(|k| k.1).fold(f64::INFINITY, f64::min);
        // (one building mapped twice: both)
        for (k, _) in ks.iter().filter(|k| k.1 < 1.01 * least) {
            found[*k] = true;
        }
    }
    (found, of.iter().map(|k| !k.is_empty()).collect())
}

/// Whether `piece` is what a cut left of the closed outline `w`: no corner of it outside, two
/// or more on the outline, and its inside in `w`'s.
fn holds(w: &[P2], piece: &[P2]) -> bool {
    let on = |p: &P2| {
        w.windows(2)
            .any(|q| features::seg_dist(q[0], q[1], *p) < NEAR)
    };
    let mut touching = 0;
    for p in piece {
        if on(p) {
            touching += 1;
        } else if !features::inside(w, *p) {
            return false;
        }
    }
    touching >= 2 && inner_point(piece).is_some_and(|p| features::inside(w, p))
}

/// A point well inside an outline: the middle of its largest ear.
fn inner_point(r: &[P2]) -> Option<P2> {
    let n = r.len();
    (0..n)
        .map(|i| [r[i], r[(i + 1) % n], r[(i + 2) % n]])
        .map(|t| (features::area_ccw(&t).abs(), features::centroid(&t)))
        .filter(|(_, c)| features::inside(r, *c))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|t| t.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed(mut r: Vec<P2>) -> Vec<P2> {
        r.push(r[0]);
        r
    }

    fn rect(x: P2, z: P2) -> Vec<P2> {
        vec![[x[0], z[0]], [x[1], z[0]], [x[1], z[1]], [x[0], z[1]]]
    }

    fn of(outlines: &[Vec<P2>], pieces: &[Vec<P2>]) -> (Vec<bool>, Vec<bool>) {
        let slices = |v: &[Vec<P2>]| v.iter().map(|r| r.to_vec()).collect::<Vec<_>>();
        let (o, p) = (slices(outlines), slices(pieces));
        matched(
            &o.iter().map(|r| r.as_slice()).collect::<Vec<_>>(),
            &p.iter().map(|r| r.as_slice()).collect::<Vec<_>>(),
        )
    }

    /// A map without its buildings is an error, not a count of none missing.
    #[test]
    fn a_map_without_buildings_is_not_counted() {
        let dir = std::env::temp_dir().join(format!("m7-count-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let way = |id: u64, tag: &str| {
            format!(r#"{{"elements":[{{"type":"way","id":{id},"tags":{{"{tag}":"yes"}},"geometry":[{{"lat":45.9,"lon":10.8}},{{"lat":45.901,"lon":10.8}}]}}]}}"#)
        };
        let frame = LocalFrame::of_tangent(Tangent::cells(45.9, 10.8), 32);
        std::fs::write(dir.join("osm.json"), way(1, "highway")).unwrap();
        let (ways, _) = input::read_osm_all(&dir, &frame).unwrap();
        assert!(mapped_buildings(&ways, &dir).err().unwrap().contains("no building in its map"));
        std::fs::write(dir.join("osm_extra.json"), way(2, "building")).unwrap();
        let (ways, _) = input::read_osm_all(&dir, &frame).unwrap();
        assert_eq!(mapped_buildings(&ways, &dir).unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_building_is_found_as_mapped_cut_or_in_two() {
        let house = closed(rect([0.0, 12.0], [0.0, 9.0]));
        for pieces in [
            vec![rect([0.0, 12.0], [0.0, 9.0])],
            vec![rect([0.0, 12.0], [0.0, 5.2])],
            vec![rect([0.0, 12.0], [0.0, 3.0]), rect([0.0, 12.0], [6.0, 9.0])],
        ] {
            let (found, mapped) = of(std::slice::from_ref(&house), &pieces);
            assert!(found[0] && mapped.iter().all(|m| *m), "{pieces:?}");
        }
        // (a house from the lidar on its ground: turned, or larger)
        for other in [
            rect([2.0, 9.0], [2.0, 7.0]),
            rect([-1.0, 13.0], [-1.0, 10.0]),
        ] {
            assert_eq!(
                of(std::slice::from_ref(&house), &[other]),
                (vec![false], vec![false])
            );
        }
    }

    /// The neighbour that fills the notch of an L has three corners on its outline, and a yard
    /// house all four: the L is still missing when it alone is not drawn.
    #[test]
    fn a_neighbour_does_not_stand_for_a_missing_building() {
        let l = closed(vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ]);
        let notch = rect([8.0, 20.0], [8.0, 20.0]);
        assert_eq!(
            of(&[l.clone(), closed(notch.clone())], &[notch]),
            (vec![false, true], vec![true])
        );
        let u = closed(vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 20.0],
            [14.0, 20.0],
            [14.0, 6.0],
            [6.0, 6.0],
            [6.0, 20.0],
            [0.0, 20.0],
        ]);
        let yard = rect([6.0, 14.0], [6.0, 20.0]);
        assert_eq!(
            of(&[u, closed(yard.clone())], &[yard]),
            (vec![false, true], vec![true])
        );
        // (a small building mapped in the corner of a large one)
        let small = rect([0.0, 4.0], [0.0, 4.0]);
        assert_eq!(
            of(
                &[
                    closed(rect([0.0, 20.0], [0.0, 20.0])),
                    closed(small.clone())
                ],
                &[small]
            ),
            (vec![false, true], vec![true])
        );
    }
}
