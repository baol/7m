//! Measurements of why a level-15 picture built from a brick differs from the area's
//! (`world_bricks`): ignored tests, run by hand on a bake of the coast road
//! (docs/developing.md, "Scene bricks").

use super::tests::area;
use super::*;

/// Why a level-15 picture built from a brick differs from the area's (a measurement,
/// run by hand): each tile of `$M7_DIAG_V10` (a v10 bake of the coast road) whose
/// pictures at `low` differ when built from its brick (cut with `BRICK_MARGIN`) is built
/// again from bricks cut with wider margins and from the whole area, and each differing
/// piece is named with the narrowest margin that gives the area's picture.
#[test]
#[ignore]
fn why_pictures_differ() {
    let (Some((road, _, f, face)), Ok(v10), Ok(v11)) = (area(), std::env::var("M7_DIAG_V10"), std::env::var("M7_DIAG_V11")) else {
        eprintln!("needs $M7_SCENES/world-tusa-cefalu.m7scene, $M7_DIAG_V10 and $M7_DIAG_V11");
        return;
    };
    let stored = Bricks::open_uncached(&resolve(&v11, bricks::FOLDER)).unwrap();
    let low = std::env::var("M7_DIAG_FULL").is_err();
    // (the area numbered as its bricks number it: `$M7_DIAG_V10` is its reference bake,
    // `--numbers local`)
    let keys = world::road_keys(&road.scene);
    let (road, wl) = numbered(&road, &f);
    let wl = Arc::new(wl);
    let whole = &road.scene;
    let r10 = resolve(&v10, &world::version_folder());
    let mut tiles: Vec<(Cell, Vec<u64>)> = std::fs::read_dir(r10.join(TILE_LEVEL.to_string()))
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let mut p = n.strip_suffix(".m7t")?.split('.');
            let (tok, sum) = (p.next()?, p.next()?);
            let rel = format!("{TILE_LEVEL}/{n}");
            let t = world::Tile::read(&std::fs::read(r10.join(&rel)).ok()?, u64::from_str_radix(sum, 16).ok()?).ok()?;
            Some((Cell::from_token(tok)?, t.scene.world.kids.clone()))
        })
        .collect();
    tiles.sort_by_key(|t| t.0);
    let pass = crate::parking::for_road(&road);
    // (a brick of margin `m` made ready to draw, as `Bricks::drawn` does)
    let made = |b: Cell, m: f64| -> (RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>) {
        let mut cut = world::cut_in(whole, b, "", 0, m, m.max(BRICK_GROUND_MARGIN));
        let mut look = crate::scenery_view::Look::of(whole, &mut cut);
        world::keyed_pieces(&mut cut, &keys);
        let (g, gw) = world::tile_boxes(&f, b);
        cut.grid.far = world::mask_dense(&whole.grid.far, g);
        cut.cover.far = world::mask_dense(&whole.cover.far, g);
        cut.water = world::mask_dense(&whole.water, gw);
        let bb = f.bbox(b);
        let parked: Vec<crate::parking::Parked> = pass.iter().filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m).cloned().collect();
        let terrain = Arc::new(SceneTerrain::new(&cut));
        let r = RoadScene { scene: cut, terrain, path: PathBuf::new(), modified: None, file: Default::default() };
        crate::parking::preset(&r, parked);
        look.roads = r.scene.world.roads.iter().map(|p| (p.id, p.first, p.s0, p.s1)).collect();
        let look = Arc::new(look);
        let sh = crate::scenery_view::with_look(Some(look.clone()), || road_view::with_low(low, || road_view::shared(&r.terrain, &r.scene)));
        (r, sh, look)
    };
    let g = if low { 0 } else { 1 };
    let margins = [BRICK_MARGIN, 128.0, 512.0, 2048.0];
    let sh_whole = crate::scenery_view::with_look(Some(wl.clone()), || road_view::with_low(low, || road_view::shared(&road.terrain, &road.scene)));
    let mut by_brick: BTreeMap<Cell, Vec<&(Cell, Vec<u64>)>> = BTreeMap::new();
    for t in &tiles {
        by_brick.entry(t.0.parent(BRICK_LEVEL)).or_default().push(t);
    }
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut lines = Vec::new();
    for (b, ts) in by_brick {
        // [margin] -> the brick made, built only once something differs at the margin before
        let mut ready: Vec<Option<(RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>)>> = vec![None, None, None, None];
        for &&(c, ref kids) in &ts {
            let want = |k: usize| kids.get(2 * k + g).copied().unwrap_or(0);
            let sums = |m: &BTreeMap<(u32, u32), MeshObject>, k: usize, kc: Cell| { let _ = k; m.get(&(kc.i, kc.j)).map_or(0, |o| MeshObject::checksum(&o.to_bytes())) };
            // (the pieces that differ as the bricks are stored and read)
            let first = stored.build_chunks(c, low).unwrap();
            let mut open: Vec<(usize, Cell)> = c.children(CHUNK_LEVEL - c.level).enumerate().filter(|&(k, kc)| sums(&first, k, kc) != want(k)).collect();
            let mut found: BTreeMap<usize, String> = BTreeMap::new();
            for (mi, &m) in margins.iter().enumerate() {
                if open.is_empty() {
                    break;
                }
                if ready[mi].is_none() {
                    ready[mi] = Some(made(b, m));
                }
                let (r, sh, look) = ready[mi].as_ref().unwrap();
                let built = crate::scenery_view::with_look(Some(look.clone()), || brick_pictures(r, sh, &f, face, c, low));
                open.retain(|&(k, kc)| {
                    let w = want(k);
                    let got = sums(&built, k, kc);
                    if w == got {
                        found.insert(k, if mi == 0 { "the cut read back (not the cut)".into() } else { format!("margin {m} m") });
                        return false;
                    }
                    true
                });
            }
            if !open.is_empty() {
                let built = crate::scenery_view::with_look(Some(wl.clone()), || brick_pictures(&road, &sh_whole, &f, face, c, low));
                for &(k, kc) in &open {
                    let w = want(k);
                    found.insert(k, if sums(&built, k, kc) == w { "the whole area only".into() } else { "not even the whole area".into() });
                }
            }
            for (k, why) in found {
                let kc = c.children(CHUNK_LEVEL - c.level).nth(k).unwrap();
                let depth = f.corners(kc).iter().map(|p| world::depth_in(&f, b, p[0], p[1])).fold(f64::INFINITY, f64::min);
                let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
                let rel = format!("{}/{}.{:016x}.{}.m7m", kc.level, kc.token(), want(k), kind.name());
                let theirs = std::fs::read(r10.join(&rel)).ok().and_then(|b| MeshObject::from_bytes(&b).ok());
                *tally.entry(why.clone()).or_default() += 1;
                lines.push(format!("{} (depth {:.0} m): {why}; at {BRICK_MARGIN} m: {}", kc.token(), depth, piece_diff(theirs.as_ref(), first.get(&(kc.i, kc.j)))));
            }
        }
        eprintln!("brick {} done ({} pieces differ so far)", b.token(), lines.len());
    }
    println!("WHY {} pieces at {}:", lines.len(), if low { "low" } else { "full" });
    for l in &lines {
        println!("WHY   {l}");
    }
    for (k, n) in tally {
        println!("WHY TALLY {k}: {n}");
    }
}

/// What differs, layer by layer, in the level-15 pictures `$M7_DIAG_PIECES` (tokens)
/// built from the whole area and from bricks cut otherwise (`$M7_DIAG_VARIANTS`: `M/GM`
/// cut with margin M and ground margin GM; `roads`, the brick with its roads whole,
/// every sample from the first), at `low`, and whether they come out as the area's (a
/// measurement, run by hand).
#[test]
#[ignore]
fn why_far_pictures_differ() {
    let (Some((road, _, f, face)), Ok(list)) = (area(), std::env::var("M7_DIAG_PIECES")) else {
        eprintln!("needs $M7_SCENES/world-tusa-cefalu.m7scene and $M7_DIAG_PIECES");
        return;
    };
    let low = std::env::var("M7_DIAG_FULL").is_err();
    let keys = world::road_keys(&road.scene);
    let (road, wl) = numbered(&road, &f);
    let wl = Arc::new(wl);
    let whole = &road.scene;
    let pass = crate::parking::for_road(&road);
    let pieces: Vec<Cell> = list.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| Cell::from_token(t).expect("a token")).collect();
    // (variants: `roads`, the brick with its roads whole; `M/GM`, cut with margin M and
    // ground margin GM)
    let variants: Vec<String> = std::env::var("M7_DIAG_VARIANTS").unwrap_or("32/128,roads".into()).split(',').map(str::to_string).collect();
    let made = |b: Cell, v: &str| -> (RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>) {
        // (`roads<`: from the first sample only; `roads>`: to the last only)
        let roads_whole = v.starts_with("roads");
        let (m, gm) = match v.split_once('/') {
            Some((a, g)) => (a.parse().unwrap(), g.parse().unwrap()),
            None => (BRICK_MARGIN, BRICK_GROUND_MARGIN),
        };
        let mut cut = world::cut_in(whole, b, "", 0, m, gm);
        if roads_whole {
            for (k, p) in cut.world.roads.iter_mut().enumerate() {
                let all = &whole.roads[p.id as usize].samples;
                let (lo, hi) = (p.first as usize, p.first as usize + cut.roads[k].samples.len() - 1);
                let (a, z) = match v {
                    "roads<" => (0, hi),
                    "roads>" => (lo, all.len() - 1),
                    _ => (0, all.len() - 1),
                };
                cut.roads[k].samples = all[a..=z].to_vec();
                p.first = a as u32;
                p.cut = if a > 0 { m7_scene::format::cut::FIRST } else { 0 } | if z + 1 < all.len() { m7_scene::format::cut::LAST } else { 0 };
            }
        }
        let mut look = crate::scenery_view::Look::of(whole, &mut cut);
        world::keyed_pieces(&mut cut, &keys);
        let (g, gw) = world::tile_boxes(&f, b);
        cut.grid.far = world::mask_dense(&whole.grid.far, g);
        cut.cover.far = world::mask_dense(&whole.cover.far, g);
        cut.water = world::mask_dense(&whole.water, gw);
        let bb = f.bbox(b);
        let parked: Vec<crate::parking::Parked> = pass.iter().filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m).cloned().collect();
        let terrain = Arc::new(SceneTerrain::new(&cut));
        let r = RoadScene { scene: cut, terrain, path: PathBuf::new(), modified: None, file: Default::default() };
        crate::parking::preset(&r, parked);
        look.roads = r.scene.world.roads.iter().map(|p| (p.id, p.first, p.s0, p.s1)).collect();
        let look = Arc::new(look);
        let sh = crate::scenery_view::with_look(Some(look.clone()), || road_view::with_low(low, || road_view::shared(&r.terrain, &r.scene)));
        (r, sh, look)
    };
    // (the pieces of level-15 cell `kc`, from every square meeting it)
    let out_of = |r: &RoadScene, sh: &road_view::Shared, kc: Cell| -> world_bake::CellOut {
        road_view::with_low(low, || {
            let bb = f.bbox(kc);
            let mut o = world_bake::CellOut::default();
            for k in (bb[2] / CHUNK).floor() as i32..=(bb[3] / CHUNK).floor() as i32 {
                for i in (bb[0] / CHUNK).floor() as i32..=(bb[1] / CHUNK).floor() as i32 {
                    if let Some(co) = world_bake::chunk_pieces(r, sh, (i, k), &f, face).remove(&(kc.i, kc.j)) {
                        o.merge(co);
                    }
                }
            }
            o
        })
    };
    let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
    let sum = |kc: Cell, o: world_bake::CellOut| world_bake::cell_object(&f, kc, kind, o).map_or(0, |(m, _)| MeshObject::checksum(&m.to_bytes()));
    let sh_whole = crate::scenery_view::with_look(Some(wl.clone()), || road_view::with_low(low, || road_view::shared(&road.terrain, &road.scene)));
    let mut ready: BTreeMap<(Cell, String), (RoadScene, road_view::Shared, Arc<crate::scenery_view::Look>)> = BTreeMap::new();
    for kc in pieces {
        let b = kc.parent(BRICK_LEVEL);
        let a = crate::scenery_view::with_look(Some(wl.clone()), || out_of(&road, &sh_whole, kc));
        let mut line = format!("{}:", kc.token());
        for v in &variants {
            let (r, sh, look) = ready.entry((b, v.clone())).or_insert_with(|| made(b, v));
            let o = crate::scenery_view::with_look(Some(look.clone()), || out_of(r, sh, kc));
            let (la, ca, ga) = a.sizes();
            let (lb, cb, gb) = o.sizes();
            let mut d: Vec<String> = la.keys().chain(lb.keys()).collect::<BTreeSet<_>>().into_iter().filter(|l| la.get(l) != lb.get(l)).map(|l| format!("layer {l} {}/{}", la.get(l).unwrap_or(&0), lb.get(l).unwrap_or(&0))).collect();
            if ca != cb {
                d.push(format!("calls {ca:?}/{cb:?}"));
            }
            if ga != gb {
                d.push(format!("grid tris {ga}/{gb}"));
            }
            // (where the triangles of the first layer that differs lie, in one and not the other)
            if let Some(l) = la.keys().chain(lb.keys()).find(|l| la.get(l) != lb.get(l)) {
                let (ta, tb) = (a.tris(*l), o.tris(*l));
                let key = |t: &[[f32; 3]; 3]| t.map(|p| p.map(|x| (x * 100.0).round() as i64));
                let (ka, kb): (BTreeSet<_>, BTreeSet<_>) = (ta.iter().map(key).collect(), tb.iter().map(key).collect());
                for (name, from, other) in [("only in the area's", &ta, &kb), ("only in the brick's", &tb, &ka)] {
                    let only: Vec<&[[f32; 3]; 3]> = from.iter().filter(|t| !other.contains(&key(t))).collect();
                    if let Some(c) = (!only.is_empty()).then(|| only.iter().fold([0.0f64; 3], |s, t| [s[0] + t[0][0] as f64, s[1] + t[0][1] as f64, s[2] + t[0][2] as f64]).map(|v| v / only.len() as f64)) {
                        let bx = only.iter().fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |b, t| [b[0].min(t[0][0]), b[1].max(t[0][0]), b[2].min(t[0][2]), b[3].max(t[0][2])]);
                        d.push(format!("layer {l}: {} triangles {name}, about x {:.1} y {:.1} z {:.1} (x {:.0}..{:.0}, z {:.0}..{:.0})", only.len(), c[0], c[1], c[2], bx[0], bx[1], bx[2], bx[3]));
                    }
                }
            }
            let same = sum(kc, crate::scenery_view::with_look(Some(look.clone()), || out_of(r, sh, kc))) == sum(kc, crate::scenery_view::with_look(Some(wl.clone()), || out_of(&road, &sh_whole, kc)));
            line.push_str(&format!(" | {v}: {} [{}]", if same { "equal" } else { "differs" }, d.join(", ")));
        }
        println!("WHYFAR {line}");
    }
}

/// The walls of the level-15 cells `$M7_DIAG_PIECES` in the whole area and in their
/// brick (cut with `BRICK_MARGIN`): which wall's backfill, foot or ground differs on
/// the segments the cell draws (a measurement, run by hand).
#[test]
#[ignore]
fn why_walls_differ() {
    let (Some((road, _, f, _)), Ok(list)) = (area(), std::env::var("M7_DIAG_PIECES")) else {
        eprintln!("needs $M7_SCENES/world-tusa-cefalu.m7scene and $M7_DIAG_PIECES");
        return;
    };
    let whole = &road.scene;
    for kc in list.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| Cell::from_token(t).unwrap()) {
        let b = kc.parent(BRICK_LEVEL);
        let cut = world::cut_in(whole, b, "", 0, BRICK_MARGIN, BRICK_GROUND_MARGIN);
        let tb = SceneTerrain::new(&cut);
        let mine = |p: [f64; 2]| f.cell(p[0], p[1], CHUNK_LEVEL) == kc;
        let mut out = Vec::new();
        for (wi, w) in whole.walls.iter().enumerate() {
            if w.pts.len() < 2 || !(0..w.pts.len() - 1).any(|i| mine(w.pts[i])) {
                continue;
            }
            let Some(wj) = cut.walls.iter().position(|x| x.pts == w.pts && x.kind == w.kind) else {
                out.push(format!("wall {wi} (kind {}, {} points) not in the brick", w.kind, w.pts.len()));
                continue;
            };
            let (ba, bb) = (road.terrain.backfill(wi), tb.backfill(wj));
            let mut d = Vec::new();
            if ba.is_some() != bb.is_some() {
                d.push(format!("backfill {}/{}", ba.is_some(), bb.is_some()));
            }
            for i in (0..w.pts.len() - 1).filter(|&i| mine(w.pts[i])) {
                if let (Some(x), Some(y)) = (ba, bb) {
                    if x.quads(i) != y.quads(i) {
                        d.push(format!("seg {i}: strip {}/{} quads", x.quads(i).len(), y.quads(i).len()));
                    }
                    if x.segs[i] != y.segs[i] {
                        d.push(format!("seg {i}: side, held {:?}/{:?}", x.segs[i], y.segs[i]));
                    }
                }
                let (fa, fb) = (crate::scenery_view::wall_bottom(&road.terrain, w, i), crate::scenery_view::wall_bottom(&tb, w, i));
                if fa != fb {
                    d.push(format!("seg {i}: foot {fa:?}/{fb:?}"));
                }
                let m = [0.5 * (w.pts[i][0] + w.pts[i + 1][0]), 0.5 * (w.pts[i][1] + w.pts[i + 1][1])];
                let (ga, gb) = (road.terrain.ground_at(m[0], m[1]), tb.ground_at(m[0], m[1]));
                if ga != gb {
                    d.push(format!("seg {i}: ground {ga:.3}/{gb:.3}"));
                }
            }
            if !d.is_empty() {
                d.truncate(6);
                out.push(format!("wall {wi} (kind {}, {} points, {:.0} m long): {}", w.kind, w.pts.len(), w.pts.windows(2).map(|p| dist2(p[0], p[1])).sum::<f64>(), d.join("; ")));
            }
        }
        // (the ground set's triangles each square of the cell keeps, by part: whole/brick)
        let bb = f.bbox(kc);
        for k in (bb[2] / CHUNK).floor() as i32..=(bb[3] / CHUNK).floor() as i32 {
            for i in (bb[0] / CHUNK).floor() as i32..=(bb[1] / CHUNK).floor() as i32 {
                let parts = |t: &SceneTerrain| {
                    let mut m: BTreeMap<String, usize> = BTreeMap::new();
                    if let Some(g) = t.ground_chunk((i, k)) {
                        for tri in g.tris().iter().filter(|x| x.own && mine([(tri_mid(x.p))[0], tri_mid(x.p)[1]])) {
                            *m.entry(format!("{:?}", tri.part).split(['(', ' ', '{']).next().unwrap().to_string()).or_default() += 1;
                        }
                    }
                    m
                };
                let (pa, pb) = (parts(&road.terrain), parts(&tb));
                if pa != pb {
                    out.push(format!("ground set of square ({i}, {k}) in the cell: {pa:?} / {pb:?}"));
                }
            }
        }
        println!("WHYWALL {}: {}", kc.token(), if out.is_empty() { "no wall differs".into() } else { out.join(" | ") });
    }
    fn tri_mid(p: [[f64; 3]; 3]) -> [f64; 2] {
        [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][2] + p[1][2] + p[2][2]) / 3.0]
    }
    fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }
}

/// The middle of each level-15 cell `$M7_DIAG_PIECES` in the area's frame (x, z), for
/// a picture of it (`7m --at X,Z,...`).
#[test]
#[ignore]
fn where_pieces_are() {
    let (Some((_, _, f, _)), Ok(list)) = (area(), std::env::var("M7_DIAG_PIECES")) else {
        return;
    };
    for kc in list.split([',', ' ']).filter(|t| !t.is_empty()).map(|t| Cell::from_token(t).unwrap()) {
        let b = f.bbox(kc);
        println!("WHERE {} {:.1},{:.1} ({:.0} x {:.0} m)", kc.token(), 0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3]), b[1] - b[0], b[3] - b[2]);
    }
}
