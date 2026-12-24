//! Region bakes (`m7-bake --region`): a scene covering one box of a scene's frame, baked in
//! seconds instead of the whole scene's minute, for iterating on the map (see docs/real-roads.md,
//! "Editing the map").
//!
//! The same pipeline runs on cropped inputs: the terrain model, the orthophotos and the
//! OSM ways and nodes are cut to the box plus [`TERRAIN_MARGIN`]; the route is the full
//! scene's route (made from every way, as in the full bake) kept where it runs within the
//! box plus [`ROUTE_MARGIN`], with its usual end barriers and turning areas there; links
//! and streets leaving that box end in a barrier at its edge. Everything is in the full
//! scene's frame and on its terrain grid nodes, so inside the box the terrain, roads,
//! walls, buildings and props come out as in the full bake; the margins absorb what
//! differs at the cuts (the barriers, profiles fitted to shorter lines). Not the same:
//! the stations along the roads (they count from the region's cut, so the road surface's
//! roughness patches and the places' stations differ), the far field (made from the
//! cropped grid) and whatever the game seeds by an element's index in its list (building
//! facade colours, tree shapes; the lists are shorter).

use super::input::{Manifest, Node, Way};
use super::line::{self, P2};
use super::network::{self, LinkLine};
use crate::format::{prop, Scene};
use crate::geo::LocalFrame;

/// Inputs (terrain, orthophotos, OSM data) are kept this far beyond the box [m].
pub const TERRAIN_MARGIN: f64 = 400.0;
/// Roads are kept this far beyond the box (their barriers and turning areas stand in this
/// margin, and the profiles' end effects stay in it) [m].
pub const ROUTE_MARGIN: f64 = 200.0;

/// Chosen bricks: the ground is read this far beyond what they hold [m]. A brick keeps 2 m
/// ground up to 128 m past its edge in whole tiles of 256 m, kept or not by what stands within
/// 500 m of them (`ground::sparsify`), and the grids start on whole multiples of 256 m.
pub const BRICKS_MARGIN: f64 = 1000.0 + crate::world::GRID_ANCHOR;

/// The box [x0, z0, x1, z1] of the ground to read for scene bricks `cells`: `BRICKS_MARGIN`
/// round what is made or stored whole and so needs all of its ground, taken from the bricks
/// grown by `GRID_ANCHOR`:
/// - every road and track of the map that reaches them (a minor road is stored as one line),
///   a road of a link's class on to its next junction with another (its heights are held at
///   those and carried from one to the next; what the other road's own height there takes
///   from junctions further on is not followed);
/// - every stretch of railway in the open that does (one line from tunnel to tunnel);
/// - every bridge and tunnel that reaches these, one after the other where they join (a deck
///   or a bore runs straight from end to end, so both ends are read);
/// - every lake in `waters` that does (its level is the median of its ground), and every one
///   that touches it (one lake then: `water::make`).
pub fn bricks_window(f: &crate::s2frame::S2Frame, cells: &[crate::s2cell::Cell], ways: &[Way], waters: &[super::input::WaterArea]) -> [f64; 4] {
    type Box4 = [f64; 4];
    const NONE: Box4 = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let union = |a: Box4, b: Box4| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    let meets = |a: &Box4, b: &Box4| a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1];
    let of = |pts: &[P2]| pts.iter().fold(NONE, |b, p| union(b, [p[0], p[1], p[0], p[1]]));
    let on = |w: &Way, k: &str| w.tag(k).is_some_and(|v| v != "no");
    let g = crate::world::GRID_ANCHOR;
    let core = cells.iter().map(|&c| f.bbox(c)).fold(NONE, |b, c| union(b, [c[0] - g, c[2] - g, c[1] + g, c[3] + g]));
    // The railway in the open, its ways joined end to end.
    let mut open: Vec<(Vec<P2>, Box4)> = Vec::new();
    for w in ways.iter().filter(|w| w.tag("railway") == Some("rail") && !on(w, "tunnel") && w.pts.len() > 1) {
        let (mut ends, mut b) = (vec![w.pts[0], w.pts[w.pts.len() - 1]], of(&w.pts));
        open.retain(|(e, eb)| {
            let joined = e.iter().any(|p| ends.iter().any(|q| line::dist(*p, *q) < 0.5));
            if joined {
                b = union(b, *eb);
                ends.extend(e);
            }
            !joined
        });
        open.push((ends, b));
    }
    let lines = ways.iter().filter(|w| on(w, "highway") || on(w, "railway")).map(|w| of(&w.pts)).chain(open.into_iter().map(|o| o.1));
    let mut b = lines.filter(|l| meets(l, &core)).fold(core, union);
    // The roads that reach the bricks, followed through the ways joined to them (a point
    // where only two ends meet is no junction).
    let roads: Vec<&Way> = ways.iter().filter(|w| w.tag("highway").is_some_and(network::is_link_class) && w.pts.len() > 1).collect();
    let mut at: std::collections::HashMap<_, Vec<usize>> = Default::default();
    for (i, w) in roads.iter().enumerate() {
        for (k, p) in w.pts.iter().enumerate() {
            // (a point along a way counts twice: the road goes on both sides of it)
            let n = if k == 0 || k + 1 == w.pts.len() { 1 } else { 2 };
            at.entry(network::key(*p)).or_default().extend(std::iter::repeat_n(i, n));
        }
    }
    let mut todo: Vec<usize> = (0..roads.len()).filter(|&i| meets(&of(&roads[i].pts), &core)).collect();
    let mut seen: std::collections::HashSet<usize> = todo.iter().copied().collect();
    while let Some(i) = todo.pop() {
        b = union(b, of(&roads[i].pts));
        for p in [roads[i].pts[0], roads[i].pts[roads[i].pts.len() - 1]] {
            let here = &at[&network::key(p)];
            if here.len() == 2 {
                todo.extend(here.iter().copied().filter(|&j| seen.insert(j)));
            }
        }
    }
    let mut left: Vec<Box4> = ways.iter().filter(|w| (on(w, "highway") || on(w, "railway")) && (on(w, "bridge") || on(w, "tunnel"))).map(|w| of(&w.pts)).collect();
    loop {
        let (now, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|w| meets(w, &b));
        if now.is_empty() {
            break;
        }
        b = now.into_iter().fold(b, union);
        left = rest;
    }
    let shore = |w: &super::input::WaterArea| w.outer.iter().fold(NONE, |b, r| union(b, of(r)));
    b = super::water::whole_lakes(waters, |w| meets(&shore(w), &core)).into_iter().fold(b, |b, w| union(b, shore(w)));
    [b[0] - BRICKS_MARGIN, b[1] - BRICKS_MARGIN, b[2] + BRICKS_MARGIN, b[3] + BRICKS_MARGIN]
}

/// A region to bake: the scene name and title it is written under, and the box
/// [x0, z0, x1, z1] in the scene's local frame [m].
#[derive(Clone, Debug)]
pub struct Region {
    pub name: String,
    pub title: String,
    pub bbox: [f64; 4],
    /// A preset's box: written in the metres of what is placed by hand (`hand`), carried
    /// into the bake's frame (`into_frame`).
    pub hand: bool,
}

impl Region {
    /// The box grown by `m` on every side.
    pub fn grown(&self, m: f64) -> [f64; 4] {
        [self.bbox[0] - m, self.bbox[1] - m, self.bbox[2] + m, self.bbox[3] + m]
    }
}

/// Parse `--region` for a scene: a preset name of the spec, or `X0,Z0,X1,Z1` [m].
/// A preset is written under its own scene name, a box under `Spec::region_scene`.
pub fn parse(arg: &str, spec: &super::spec::Spec) -> Result<Region, String> {
    let (name, bbox, hand) = if let Some(r) = spec.regions.iter().find(|r| r.name == arg) {
        (r.scene, r.bbox, true)
    } else {
        let v: Vec<f64> = arg.split(',').map(|s| s.trim().parse::<f64>()).collect::<Result<_, _>>().map_err(|_| {
            format!("--region {arg}: not a preset ({}) nor X0,Z0,X1,Z1 in scene metres", spec.regions.iter().map(|r| r.name).collect::<Vec<_>>().join(", "))
        })?;
        if v.len() != 4 {
            return Err(format!("--region {arg}: need four numbers X0,Z0,X1,Z1"));
        }
        let Some(name) = spec.region_scene else {
            return Err(format!("scene {} has no region scene name for a box (spec::Spec::region_scene)", spec.name));
        };
        (name, [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])], false)
    };
    if bbox[2] - bbox[0] < 50.0 || bbox[3] - bbox[1] < 50.0 {
        return Err(format!("--region {arg}: the box must be at least 50 m each way"));
    }
    Ok(Region {
        name: name.to_string(),
        title: format!("{} \u{2014} REGION BAKE x {:.0}..{:.0}, z {:.0}..{:.0} (not the full scene)", spec.title, bbox[0], bbox[2], bbox[1], bbox[3]),
        bbox,
        hand,
    })
}

/// A region given in a scene's own metres (`scene`: its UTM frame) as a region of the world
/// frame `frame`: the bounding box of its outline there (the frame is turned against the
/// scene's); a `world` area's (format v10) is written under its name for it (`world-<name>`).
pub fn into_frame(r: &Region, scene: &LocalFrame, frame: &LocalFrame, world: bool) -> Region {
    let b = r.bbox;
    let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for k in 0..=20 {
        let f = k as f64 / 20.0;
        let (x, z) = (b[0] + (b[2] - b[0]) * f, b[1] + (b[3] - b[1]) * f);
        for p in [[x, b[1]], [x, b[3]], [b[0], z], [b[2], z]] {
            let q = frame.to_local(scene.to_utm(p));
            bb = [bb[0].min(q[0]), bb[1].min(q[1]), bb[2].max(q[0]), bb[3].max(q[1])];
        }
    }
    let bbox = [bb[0].floor(), bb[1].floor(), bb[2].ceil(), bb[3].ceil()];
    if !world {
        return Region { bbox, hand: false, ..r.clone() };
    }
    Region {
        name: format!("world-{}", r.name),
        title: format!("World: {} (region of the world frame x {:.0}..{:.0}, z {:.0}..{:.0})", r.title, bbox[0], bbox[2], bbox[1], bbox[3]),
        bbox,
        hand: false,
    }
}

fn inside(b: [f64; 4], p: P2) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}

/// The manifest's window cut to the box `b` (local) grown by `margin`, on whole terrain
/// cells from the window's own edges (so the grid's nodes stay where the full bake has
/// them); the orthophoto tiles reduced to those overlapping it.
///
/// Returns the cut window's first node as a node (column, row from the north) of the full
/// window's grid.
pub fn crop_manifest(m: &mut Manifest, frame: &LocalFrame, b: [f64; 4]) -> Result<(usize, usize), String> {
    let c = m.cell;
    let (lo, hi) = if frame.tangent.is_some() {
        // (a world frame is turned against the window: the box's outline's UTM bounds)
        let mut u = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for k in 0..=20 {
            let f = k as f64 / 20.0;
            let (x, z) = (b[0] + (b[2] - b[0]) * f, b[1] + (b[3] - b[1]) * f);
            for p in [[x, b[1]], [x, b[3]], [b[0], z], [b[2], z]] {
                let q = frame.to_utm(p);
                u = [u[0].min(q[0]), u[1].min(q[1]), u[2].max(q[0]), u[3].max(q[1])];
            }
        }
        ([u[0], u[1]], [u[2], u[3]])
    } else {
        (frame.to_utm([b[0], b[3]]), frame.to_utm([b[2], b[1]]))
    };
    let snap_lo = |old: f64, want: f64| if want <= old { old } else { old + c * ((want - old) / c).floor() };
    let snap_hi = |old: f64, want: f64| if want >= old { old } else { old - c * ((old - want) / c).floor() };
    let bb = [snap_lo(m.bbox[0], lo[0]), snap_lo(m.bbox[1], lo[1]), snap_hi(m.bbox[2], hi[0]), snap_hi(m.bbox[3], hi[1])];
    if bb[2] - bb[0] < 10.0 * c || bb[3] - bb[1] < 10.0 * c {
        return Err(format!("region x {:.0}..{:.0}, z {:.0}..{:.0} lies outside the data window", b[0], b[2], b[1], b[3]));
    }
    let at = if frame.tangent.is_some() {
        // (the frame's nodes lie at whole multiples of the cell: the cut window's first node
        // counted from the full window's, as `ascgrid::grid_frame` lays them out)
        let to_local = |u: [f64; 2]| frame.to_local(u);
        let (full, cut) = (crate::ascgrid::frame_nodes(m.bbox, c, &to_local), crate::ascgrid::frame_nodes(bb, c, &to_local));
        ((cut[0] - full[0]).max(0) as usize, (cut[1] - full[1]).max(0) as usize)
    } else {
        (((bb[0] - m.bbox[0]) / c).round() as usize, ((m.bbox[3] - bb[3]) / c).round() as usize)
    };
    m.bbox = bb;
    m.tiles.retain(|(_, t)| t[0] < bb[2] && t[2] > bb[0] && t[1] < bb[3] && t[3] > bb[1]);
    Ok(at)
}

/// The polyline's longest run inside `b`, its ends moved onto the box's edge where it
/// leaves it; the distance along `pts` where the run starts and where it ends, and whether
/// it was cut at each end. None if no segment is inside.
fn inside_run(pts: &[P2], b: [f64; 4]) -> Option<(Vec<P2>, f64, f64, [bool; 2])> {
    let n = pts.len();
    let ins: Vec<bool> = pts.iter().map(|p| inside(b, *p)).collect();
    let mut best: Option<(usize, usize)> = None;
    let mut i = 0;
    while i < n {
        if ins[i] {
            let j = (i..n).find(|&j| !ins[j]).unwrap_or(n) - 1;
            if best.is_none_or(|(a, z)| j - i > z - a) {
                best = Some((i, j));
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    let (a, z) = best?;
    let cum: Vec<f64> = std::iter::once(0.0).chain(pts.windows(2).scan(0.0, |s, w| {
        *s += line::dist(w[0], w[1]);
        Some(*s)
    })).collect();
    // (the point where segment p -> q, p inside, crosses the box's edge)
    let exit = |p: P2, q: P2| -> (P2, f64) {
        let mut f: f64 = 1.0;
        for ax in 0..2 {
            let d = q[ax] - p[ax];
            if d > 0.0 && q[ax] > b[ax + 2] {
                f = f.min((b[ax + 2] - p[ax]) / d);
            } else if d < 0.0 && q[ax] < b[ax] {
                f = f.min((b[ax] - p[ax]) / d);
            }
        }
        let f = f.clamp(0.0, 1.0);
        ([p[0] + f * (q[0] - p[0]), p[1] + f * (q[1] - p[1])], f)
    };
    let mut out = Vec::new();
    let mut d0 = cum[a];
    if a > 0 {
        let (e, f) = exit(pts[a], pts[a - 1]);
        d0 = cum[a] - f * (cum[a] - cum[a - 1]);
        out.push(e);
    }
    out.extend_from_slice(&pts[a..=z]);
    let mut d1 = cum[z];
    if z + 1 < n {
        let (e, f) = exit(pts[z], pts[z + 1]);
        d1 = cum[z] + f * (cum[z + 1] - cum[z]);
        out.push(e);
    }
    out.dedup_by(|p, q| line::dist(*p, *q) < 1e-6);
    (out.len() >= 2).then_some((out, d0, d1, [a > 0, z + 1 < n]))
}

/// The OSM data cut to the box `b`: nodes inside it, ways reaching into it (whole: what
/// is built of them beyond the terrain is dropped at the end, `drop_outside`); the route's
/// ways (`keep`), the coastline and the railway whole wherever they are (the tracks chain
/// into the same lines, sampled at the same points, as in the full bake).
pub fn crop_osm(ways: &mut Vec<Way>, nodes: &mut Vec<Node>, b: [f64; 4], keep: &[u64]) {
    nodes.retain(|n| inside(b, n.p));
    ways.retain(|w| {
        if keep.contains(&w.id) || w.tag("natural") == Some("coastline") || w.tag("railway").is_some() {
            return true;
        }
        let bb = w.pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |a, p| [a[0].min(p[0]), a[1].min(p[1]), a[2].max(p[0]), a[3].max(p[1])]);
        !(bb[0] > b[2] || bb[2] < b[0] || bb[1] > b[3] || bb[3] < b[1])
    });
}

/// The sample range [lo, hi] of a route line `smooth` kept in a region: its longest run
/// within `b` inside [lo, hi].
pub fn route_range(smooth: &[P2], lo: usize, hi: usize, b: [f64; 4]) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    let mut i = lo;
    while i <= hi {
        if inside(b, smooth[i]) {
            let j = (i..=hi).find(|&j| !inside(b, smooth[j])).unwrap_or(hi + 1) - 1;
            if best.is_none_or(|(a, z)| j - i > z - a) {
                best = Some((i, j));
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    best.filter(|(a, z)| z - a >= 50)
}

/// The points of `pts[lo..=hi]` near the box `b`: the run from the first point inside it
/// (moved back to the phase `step` from `lo`: a subsampling every `step` points picks the
/// same points as over the whole range) to the last.
pub fn near_run(pts: &[P2], lo: usize, hi: usize, step: usize, b: [f64; 4]) -> Vec<P2> {
    let Some(f) = (lo..=hi).find(|&i| inside(b, pts[i])) else { return Vec::new() };
    let l = (lo..=hi).rev().find(|&i| inside(b, pts[i])).unwrap_or(f);
    pts[lo + (f - lo) / step * step..=l].to_vec()
}

/// Links and streets cut to the box `b`: a line leaving it (before its own cut, if it has
/// one) ends at its edge, with a barrier `runout` before that end; one starting outside it
/// is kept along its longest run inside it. Lines with nothing inside are dropped. Returns
/// how many were cut.
pub fn clip_lines(lines: &mut Vec<LinkLine>, b: [f64; 4], runout: f64) -> usize {
    let mut cut = 0;
    lines.retain_mut(|l| {
        let cum: Vec<f64> = std::iter::once(0.0)
            .chain(l.pts.windows(2).scan(0.0, |s, w| {
                *s += line::dist(w[0], w[1]);
                Some(*s)
            }))
            .collect();
        // (what is built of it: up to its cut and the runout beyond)
        let used = l.cut.map_or(f64::INFINITY, |c| c + runout);
        let out = (0..l.pts.len()).find(|&i| !inside(b, l.pts[i]) && (i == 0 || cum[i - 1] < used));
        let Some(j) = out else { return true };
        let (pts, d0, d1) = if j > 0 {
            // (from its start to where it leaves the box)
            let (p, q) = (l.pts[j - 1], l.pts[j]);
            let Some((run, ..)) = inside_run(&[p, q], b) else { return false };
            let e = run[run.len() - 1];
            let mut pts = l.pts[..j].to_vec();
            pts.push(e);
            pts.dedup_by(|p, q| line::dist(*p, *q) < 1e-6);
            (pts, 0.0, cum[j - 1] + line::dist(p, e))
        } else {
            let Some((pts, d0, d1, _)) = inside_run(&l.pts, b) else { return false };
            (pts, d0, d1)
        };
        if pts.len() < 2 {
            return false;
        }
        let len = d1 - d0;
        let shift = |v: &mut Vec<(f64, f64, String)>| {
            v.retain(|r| r.1 > d0 && r.0 < d1);
            for r in v.iter_mut() {
                *r = ((r.0 - d0).max(0.0), (r.1 - d0).min(len), r.2.clone());
            }
        };
        shift(&mut l.tunnels);
        shift(&mut l.bridges);
        l.parts.retain(|r| r.1 > d0 && r.0 < d1);
        for r in l.parts.iter_mut() {
            *r = ((r.0 - d0).max(0.0), (r.1 - d0).min(len), r.2);
        }
        let at = (len - runout).max(0.0);
        l.cut = Some(l.cut.map(|c| c - d0).filter(|c| *c > 0.0).map_or(at, |c| c.min(at)));
        l.pts = pts;
        cut += 1;
        true
    });
    cut
}

/// What lies wholly outside the box `b` taken out of a region's scene (landmarks and
/// other hand-placed features beyond it, built over the clamped edge of the cropped
/// terrain). Returns a report line.
pub fn drop_outside(scene: &mut Scene, b: [f64; 4]) -> String {
    let (nb, nt, nw, np, npl) = (scene.buildings.len(), scene.trees.len(), scene.walls.len(), scene.props.len(), scene.places.len());
    scene.buildings.retain(|x| x.pts.iter().any(|p| inside(b, *p)));
    scene.trees.retain(|x| inside(b, [x.p[0] as f64, x.p[2] as f64]));
    scene.walls.retain(|x| x.pts.iter().any(|p| inside(b, *p)));
    scene.props.retain(|x| inside(b, [x.p[0], x.p[2]]));
    // (the signs naming a place hold its index: renumbered, or no name where it went)
    let mut index = Vec::with_capacity(npl);
    let mut k = 0usize;
    for pl in &scene.places {
        index.push(inside(b, pl.p).then(|| {
            k += 1;
            k - 1
        }));
    }
    for pr in scene.props.iter_mut().filter(|x| matches!(x.kind, prop::TOWN_IN | prop::TOWN_OUT | prop::NAME_SIGN) && x.value >= 0.0) {
        pr.value = index.get(pr.value as usize).copied().flatten().map_or(-1.0, |i| i as f32);
    }
    scene.places.retain(|x| inside(b, x.p));
    let nm = scene.minor.len();
    scene.minor.retain(|x| x.pts.iter().any(|p| inside(b, [p[0], p[2]])));
    format!(
        "region: outside the terrain window dropped: {} buildings, {} trees, {} walls, {} props, {} places, {} minor roads",
        nb - scene.buildings.len(),
        nt - scene.trees.len(),
        nw - scene.walls.len(),
        np - scene.props.len(),
        npl - scene.places.len(),
        nm - scene.minor.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bake::spec;

    #[test]
    fn parses_presets_and_boxes() {
        let r = parse("village", &spec::TUSA_CEFALU).unwrap();
        assert_eq!(r.name, "tusa-village");
        assert_eq!(r.bbox, [9450.0, 950.0, 11000.0, 1750.0]);
        assert!(r.title.contains("REGION BAKE"));
        // Each preset under its own scene name; a box under the spec's.
        assert_eq!(parse("cefalu", &spec::TUSA_CEFALU).unwrap().name, "cefalu-town");
        assert_eq!(parse("10400,1200,10900,1500", &spec::TUSA_CEFALU).unwrap().name, "tusa-village");
        // Corners in either order.
        assert_eq!(parse("10900,1500,10400,1200", &spec::TUSA_CEFALU).unwrap().bbox, [10400.0, 1200.0, 10900.0, 1500.0]);
        assert!(parse("castle", &spec::TUSA_CEFALU).unwrap_err().contains("village"));
        assert!(parse("1,2,3", &spec::TUSA_CEFALU).is_err());
        assert!(parse("0,0,10,1000", &spec::TUSA_CEFALU).is_err());
        // A scene without region bakes.
        let none = spec::Spec { region_scene: None, regions: &[], ..spec::TUSA_CEFALU };
        assert!(parse("village", &none).is_err());
        // Presets but no scene name for a box.
        let presets_only = spec::Spec { region_scene: None, ..spec::TUSA_CEFALU };
        assert!(parse("cefalu", &presets_only).is_ok());
        assert!(parse("10400,1200,10900,1500", &presets_only).is_err());
    }

    #[test]
    fn a_bricks_window_holds_whole_what_is_made_whole() {
        let f = crate::s2frame::busa_frame_fixed();
        let c = f.cell(101_500.0, -8_900.0, 11);
        let k = f.bbox(c);
        let way = |id, tags: &[(&str, &str)], x: [f64; 2]| Way { id, tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), pts: x.map(|x| [k[1] + x, 0.5 * (k[2] + k[3])]).to_vec() };
        let m = BRICKS_MARGIN + crate::world::GRID_ANCHOR;
        // How far past the brick's east edge the window reaches, less its margin.
        let east = |ways: &[Way], waters: &[super::super::input::WaterArea]| {
            let b = bricks_window(&f, &[c], ways, waters);
            assert_eq!([b[0], b[1], b[3]], [k[0] - m, k[2] - m, k[3] + m]);
            (b[2] - BRICKS_MARGIN - k[1]).round()
        };
        let bare = crate::world::GRID_ANCHOR;
        let (road, rail) = (("highway", "track"), ("railway", "rail"));
        assert_eq!(east(&[way(1, &[road], [300.0, 5000.0]), way(2, &[("waterway", "river")], [0.0, 5000.0])], &[]), bare);
        assert_eq!(east(&[way(1, &[road], [200.0, 5000.0]), way(2, &[road], [5000.0, 6000.0])], &[]), 5000.0);
        // A road in three pieces to its junction with another, not past it.
        let main = ("highway", "secondary");
        let mut on = vec![way(1, &[main], [0.0, 1000.0]), way(2, &[main], [3000.0, 1000.0]), way(3, &[main], [3000.0, 4000.0]), way(4, &[main], [4000.0, 5000.0]), way(5, &[main], [4000.0, 4000.0])];
        on[4].pts[1][1] += 100.0;
        assert_eq!(east(&on, &[]), 4000.0);
        // A tunnel out of the brick, a bridge joined to its far end, one further on its own.
        let (bridge, tunnel) = (("bridge", "yes"), ("tunnel", "yes"));
        assert_eq!(east(&[way(2, &[road, bridge], [900.0, 1400.0]), way(3, &[road, tunnel], [-10.0, 900.0]), way(4, &[road, bridge], [1500.0, 1900.0])], &[]), 1400.0);
        // The railway to the far end of the tunnel that ends its open stretch.
        let line = [way(5, &[rail], [2000.0, 3000.0]), way(6, &[rail], [0.0, 1000.0]), way(7, &[rail, bridge], [1000.0, 2000.0]), way(8, &[rail, tunnel], [3000.0, 3500.0]), way(9, &[rail], [3500.0, 9000.0])];
        assert_eq!(east(&line, &[]), 3500.0);
        let z = k[3] - 10.0;
        let lake = |x: f64| super::super::input::WaterArea { id: 1, name: String::new(), kind: "lake".into(), outer: vec![vec![[k[1] + x, z], [k[1] + 4000.0, z], [k[1] + 4000.0, z - 50.0]]], inner: vec![] };
        assert_eq!((east(&[], &[lake(100.0)]), east(&[], &[lake(300.0)])), (4000.0, bare));
        // A lake that touches one in the brick is part of it; one 100 m further is not.
        let mut on = [lake(100.0), lake(4020.0), lake(6100.0)];
        on[1].outer[0].iter_mut().skip(1).for_each(|p| p[0] += 2000.0);
        on[2].outer[0].iter_mut().skip(1).for_each(|p| p[0] += 4000.0);
        assert_eq!(east(&[], &on), 6000.0);
        // (a river is no lake: its level is not measured)
        on[1].kind = "river".into();
        assert_eq!(east(&[], &on), 4000.0);
    }

    #[test]
    fn near_run_keeps_the_subsampling_phase() {
        let pts: Vec<P2> = (0..100).map(|i| [i as f64, 0.0]).collect();
        let b = [33.0, -1.0, 70.0, 1.0];
        let run = near_run(&pts, 2, 99, 4, b);
        // From the last point of the phase (2, 6, 10, ...) at or before the first inside (33).
        assert_eq!(run.first().unwrap()[0], 30.0);
        assert_eq!(run.last().unwrap()[0], 70.0);
        assert!(near_run(&pts, 0, 99, 4, [200.0, 0.0, 300.0, 1.0]).is_empty());
    }

    #[test]
    fn inside_run_ends_on_the_box_edge() {
        let pts: Vec<P2> = vec![[-10.0, 0.0], [10.0, 0.0], [30.0, 0.0]];
        let (run, d0, d1, cut) = inside_run(&pts, [0.0, -1.0, 20.0, 1.0]).unwrap();
        assert!((run[0][0] - 0.0).abs() < 1e-9 && (run.last().unwrap()[0] - 20.0).abs() < 1e-9, "{run:?}");
        assert!((d0 - 10.0).abs() < 1e-9 && (d1 - 30.0).abs() < 1e-9, "{d0} {d1}");
        assert_eq!(cut, [true, true]);
    }
}
