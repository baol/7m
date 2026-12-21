//! The vegetation scatter is fixed to the scene's frame: two bakes whose grounds start at
//! places apart by no multiple of the scatter's 5 m cell, on both sides of the frame's
//! centre, plant the same trees, bushes and reeds where both grounds reach.

use m7_scene::bake::{features, ground};
use m7_scene::format::*;
use m7_scene::SceneTerrain;

/// A flat scene whose ground starts at (x0, z0) and reaches 200 m by 200 m, under woods,
/// scrub and (west of x = -20) wetland on a 4 m cover lattice fixed to the frame, with one
/// road along z = 0.
fn scene(x0: f64, z0: f64) -> Scene {
    let n = 101;
    let grid = Grid::dense(x0, z0, 2.0, n, n, vec![10.0; n * n]);
    let (c0x, c0z) = ((x0 / 4.0).floor() * 4.0, (z0 / 4.0).floor() * 4.0);
    let cn = 52;
    let class = |k: usize| {
        let (x, z) = (c0x + (k % cn) as f64 * 4.0 + 2.0, c0z + (k / cn) as f64 * 4.0 + 2.0);
        (if x < -20.0 { Cover::Wetland } else if z < 20.0 { Cover::Trees } else { Cover::Scrub }) as u8
    };
    let cover = CoverGrid::dense(c0x, c0z, 4.0, cn, cn, (0..cn * cn).map(class).collect());
    let samples: Vec<RoadSample> = (0..=300).map(|i| RoadSample { s: i as f64, p: [-150.0 + i as f64, 0.0], n: [0.0, 1.0], y: 10.0, hw: [3.5, 3.5], verge: 0.5, ..Default::default() }).collect();
    Scene {
        name: "t".into(),
        title: "t".into(),
        attribution: vec![],
        notes: vec![],
        zone: 33,
        origin_utm: [0.0, 0.0],
        origin_latlon: [0.0, 0.0],
        start: [0.0, 0.0, 0.0],
        sea_level: 0.0,
        drawing: 0,
        waters: Vec::new(),
        water: Default::default(),
        grid,
        cover,
        roads: vec![Road { name: "main".into(), kind: RoadKind::Main, osm: vec![], lanes: 2, oneway: false, samples }],
        rails: vec![],
        barriers: vec![],
        railway: vec![],
        minor: vec![],
        trees: vec![],
        structures: vec![],
        patches: vec![],
        islands: vec![],
        paint: vec![],
        buildings: vec![],
        walls: vec![],
        props: vec![],
        scenery: vec![],
        bridge_groups: vec![],
        places: vec![],
        panorama: Default::default(),
        rough: RoughSpec::default(),
        world: Default::default(),
    }
}

#[test]
fn two_grounds_apart_plant_the_same_trees_where_both_reach() {
    // (grounds from (-100, -100) and (-63, -71): 37 m and 29 m apart, no multiple of 5 m)
    let (a, b) = (scene(-100.0, -100.0), scene(-63.0, -71.0));
    let near: Vec<[f64; 2]> = (0..=300).map(|i| [-150.0 + i as f64, 0.0]).collect();
    let plant = |s: &Scene| features::trees(&SceneTerrain::new(s), &s.cover, &[], &near, 500.0, &[], &[], &[], None).0;
    same_where_both_reach(&plant(&a), &plant(&b), true);
    // (the plain scatter of `ground::trees`, the same way)
    let plain = |s: &Scene| ground::trees(&SceneTerrain::new(s), &s.cover, &near, 500.0, &[]);
    same_where_both_reach(&plain(&a), &plain(&b), false);
}

/// The trees of two bakes (`ta`, `tb`) the same where both grounds reach (with `reeds_wanted`:
/// reeds among them too).
fn same_where_both_reach(ta: &[Tree], tb: &[Tree], reeds_wanted: bool) {
    // (where both grounds reach, 10 m in from their edges: whole cells and reed clumps)
    let shared = |t: &&Tree| (t.p[0] as f64) > -53.0 && (t.p[0] as f64) < 90.0 && (t.p[2] as f64) > -61.0 && (t.p[2] as f64) < 90.0;
    let key = |t: &Tree| (t.p[0].to_bits(), t.p[2].to_bits(), t.height.to_bits(), t.kind);
    let (mut sa, mut sb): (Vec<_>, Vec<_>) = (ta.iter().filter(shared).map(key).collect(), tb.iter().filter(shared).map(key).collect());
    sa.sort();
    sb.sort();
    let reeds = ta.iter().filter(shared).filter(|t| t.kind == 5).count();
    let woods = ta.iter().filter(shared).filter(|t| t.kind != 5).count();
    assert!((reeds > 20 || !reeds_wanted) && woods > 50, "{reeds} reeds and {woods} trees and bushes in the shared stretch");
    assert!(ta.iter().any(|t| t.p[0] < 0.0 && t.p[2] < 0.0), "no tree at negative coordinates");
    assert_eq!(sa.len(), sb.len(), "{} against {} in the shared stretch", sa.len(), sb.len());
    assert!(sa == sb, "the trees in the shared stretch differ");
}
