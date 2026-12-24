//! Guard rails as drawn: a W-beam on posts every 2 m, straight until a car bends it.
//!
//! The chunk builder gives a chunk's rails as data (`chunk_rails`: each piece's two ends
//! with their heights, and whether a post stands at its first), and one function makes
//! their mesh (`rail_mesh`), a mesh of its own per chunk (`road_view::LAYER_RAILS`): the
//! rest of the chunk is fixed, this one is made again when a rail in it is bent
//! (`bend_rails`).
//!
//! A rail's bend is the world's (`contact::Rails`, `sim::Sim::rails`): how far each node
//! of a piece (every `contact::RAIL_NODE`) is pushed, and to which side. A drawn piece
//! finds its bend through the obstacle with the same two ends (`link`). A bent piece is
//! split at its nodes, each node drawn where its bend says; a post moves with its node.
//! Where two pieces meet, the end they share is drawn once, at the mean of what each says
//! (the contact spreads a dent from piece to piece by the distance along the beam, a
//! piece's own last node by whole nodes: the two differ by up to `RAIL_SLOPE` times half
//! a node, 5 cm, and each piece is pushed across its own line), so the beam runs on through the joint.
//!
//! The world scene's pictures are built for a whole cell at once (`world_bake`) and keep
//! their rails with the other thin things, straight.

use crate::contact::{rail_joined, rail_left, Rails, RAIL_NODE};
use crate::layout::{Layout, ObstacleKind, Shape};
use crate::meshes::MeshBuilder;
use crate::road_view::{self, v3, CHUNK, POST};
use bevy::prelude::*;
use m7_scene::format::Line3;

const RAIL: [f32; 4] = [0.72, 0.74, 0.77, 1.0];

/// One piece of a guard rail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    /// Its two ends: x, the height of its foot, z [m].
    pub a: [f64; 3],
    pub b: [f64; 3],
    /// Whether a post stands at its first end.
    pub post: bool,
    /// The obstacle with the same two ends, once looked up (`link`): its index in the
    /// layout, the key of its bend.
    pub obstacle: Option<u32>,
    /// The rail pieces joined to its first and its second end: (obstacle, its node there,
    /// the unit direction to its left).
    pub joined: [Vec<(u32, usize, [f64; 2])>; 2],
}

/// The pieces of one rail line, a post every 2 m of beam.
///
/// The 2 m are counted in the mesh's own f32 numbers, as they always were (`v3`, from the
/// origin of the meshes built on this thread): two pieces of 1 m sum to 2 m or just under
/// it by the last bit, so the posts stand where they did only if the line is walked from
/// the same origin (`road_view::scene_origin` for a streamed chunk).
pub(crate) fn pieces(pts: &[[f64; 3]]) -> impl Iterator<Item = Piece> + '_ {
    let mut since = 0.0f32;
    pts.windows(2).map(move |w| {
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        since += (b - a).length();
        let post = since >= 2.0;
        if post {
            since = 0.0;
        }
        Piece {
            a: w[0],
            b: w[1],
            post,
            obstacle: None,
            joined: Default::default(),
        }
    })
}

/// The rails the chunk of square `keep` [x0, x1, z0, z1] draws: the pieces that start in
/// it, in the scene's order (as `road_view::chunk_tiles` draws them).
pub(crate) fn chunk_rails(lines: &[Line3], keep: [f64; 4]) -> Vec<Piece> {
    let tiles = road_view::Tiles::chunk(keep);
    let mut out = Vec::new();
    for l in lines {
        if tiles.overlaps(road_view::bbox2(l.pts.iter().map(|p| [p[0], p[2]])), 4.0) {
            out.extend(pieces(&l.pts).filter(|p| tiles.near(p.a[0], p.a[2], 0.0)));
        }
    }
    out
}

/// The square [x0, x1, z0, z1] of chunk `key`.
pub(crate) fn square(key: (i32, i32)) -> [f64; 4] {
    let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    [x0, x0 + CHUNK, z0, z0 + CHUNK]
}

/// Looks up each piece's obstacle (the rail segment with the same two ends, in any scene's
/// layout) and the pieces joined to its ends. A piece with no obstacle (shorter than the
/// layout keeps) is drawn straight.
pub(crate) fn link(pieces: &mut [Piece], layout: &Layout) {
    let all: Vec<u32> = match layout.grid {
        Some(_) => Vec::new(),
        None => (0..layout.obstacles.len() as u32).collect(),
    };
    for p in pieces {
        let (pa, pb) = ([p.a[0], p.a[2]], [p.b[0], p.b[2]]);
        let near = match &layout.grid {
            Some(g) => g.query(pa[0], pa[1]),
            None => &all,
        };
        p.obstacle = near.iter().copied().find(|&i| {
            let ob = &layout.obstacles[i as usize];
            matches!((ob.kind, ob.shape), (ObstacleKind::Rail, Shape::Segment { a, b, .. }) if a == pa && b == pb)
        });
        let Some(o) = p.obstacle else { continue };
        for end in 0..2 {
            p.joined[end] = rail_joined(layout, o, end)
                .into_iter()
                .filter_map(|(i, node, _)| match layout.obstacles[i as usize].shape {
                    Shape::Segment { a, b, .. } => Some((i, node, rail_left(a, b))),
                    _ => None,
                })
                .collect();
        }
    }
}

/// The foot of a piece's beam as drawn, from its first end to its second: `None` while it
/// is straight (its own two ends); bent, a point per node, each pushed across the piece
/// by its bend (`Rails::pushed`), the two ends at the mean of this piece's push there and
/// those of the pieces joined to it.
pub(crate) fn line(p: &Piece, rails: &Rails) -> Option<Vec<[f64; 3]>> {
    let o = p.obstacle?;
    let (dx, dz) = (p.b[0] - p.a[0], p.b[2] - p.a[2]);
    let len = dx.hypot(dz);
    let left = rail_left([p.a[0], p.a[2]], [p.b[0], p.b[2]]);
    let own = rails.piece(o);
    let last = own.map_or(0, |v| v.by.len().saturating_sub(1));
    let end = |e: usize| {
        let q = rails.pushed(o, if e == 0 { 0 } else { last });
        let mut sum = [q * left[0], q * left[1]];
        for &(i, node, l) in &p.joined[e] {
            let q = rails.pushed(i, node);
            sum = [sum[0] + q * l[0], sum[1] + q * l[1]];
        }
        let n = (1 + p.joined[e].len()) as f64;
        [sum[0] / n, sum[1] / n]
    };
    let (d0, d1) = (end(0), end(1));
    let bent = own.is_some_and(|v| v.by.iter().any(|&q| q > 0.0));
    if !bent && d0 == [0.0; 2] && d1 == [0.0; 2] {
        return None;
    }
    let mut out = vec![[p.a[0] + d0[0], p.a[1], p.a[2] + d0[1]]];
    if bent {
        for j in 1..last {
            // (the last node is the piece's end, wherever the whole nodes end: the ones
            // before it lie at least half a node short of it)
            let s = j as f64 * RAIL_NODE;
            if s >= len {
                break;
            }
            let (t, q) = (s / len, rails.pushed(o, j));
            out.push([
                p.a[0] + t * dx + q * left[0],
                p.a[1] + t * (p.b[1] - p.a[1]),
                p.a[2] + t * dz + q * left[1],
            ]);
        }
    }
    out.push([p.b[0] + d1[0], p.b[1], p.b[2] + d1[1]]);
    Some(out)
}

/// Draws one piece along `line`, the foot of its beam from end to end (two points for a
/// straight piece): the W-beam's two faces and its top between each two points, and its
/// post under the first.
pub(crate) fn draw(bld: &mut MeshBuilder, post: bool, line: &[Vec3]) {
    for (k, w) in line.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let dir = (b - a).with_y(0.0).normalize_or_zero();
        let side = Vec3::new(-dir.z, 0.0, dir.x) * 0.04;
        bld.colour = RAIL;
        for (lo, hi) in [(0.48f32, 0.62f32), (0.62, 0.78)] {
            let (a0, a1, b0, b1) = (
                a + Vec3::Y * lo,
                a + Vec3::Y * hi,
                b + Vec3::Y * lo,
                b + Vec3::Y * hi,
            );
            // Both faces (thin box without ends).
            bld.quad(
                a0 + side,
                b0 + side,
                b1 + side,
                a1 + side,
                Some(a + Vec3::Y * 0.6),
            );
            bld.quad(
                a0 - side,
                b0 - side,
                b1 - side,
                a1 - side,
                Some(a + Vec3::Y * 0.6),
            );
        }
        bld.quad(
            a + Vec3::Y * 0.78 + side,
            b + Vec3::Y * 0.78 + side,
            b + Vec3::Y * 0.78 - side,
            a + Vec3::Y * 0.78 - side,
            Some(a),
        );
        if post && k == 0 {
            bld.colour = POST;
            bld.cuboid(
                a + Vec3::Y * 0.36 - side * 2.0,
                Vec3::new(0.05, 0.40, 0.05),
                Quat::from_rotation_y((-dir.z).atan2(dir.x)),
            );
        }
    }
}

/// Draws a straight piece.
pub(crate) fn draw_straight(bld: &mut MeshBuilder, p: &Piece) {
    draw(
        bld,
        p.post,
        &[v3(p.a[0], p.a[1], p.a[2]), v3(p.b[0], p.b[1], p.b[2])],
    );
}

/// The mesh of a chunk's rails as they are bent (world coordinates, from the origin of
/// the meshes built on this thread), and how many of the pieces are drawn bent. Straight
/// rails give the triangles they always had.
pub(crate) fn rail_mesh(pieces: &[Piece], rails: &Rails) -> (MeshBuilder, usize) {
    let mut b = MeshBuilder::new();
    let mut bent = 0;
    for p in pieces {
        match line(p, rails) {
            Some(l) => {
                bent += 1;
                let l: Vec<Vec3> = l.iter().map(|q| v3(q[0], q[1], q[2])).collect();
                draw(&mut b, p.post, &l);
            }
            None => draw_straight(&mut b, p),
        }
    }
    (b, bent)
}

/// A streamed chunk's rails (`road_view::LAYER_RAILS`), on the entity that draws them.
#[derive(Component)]
pub(crate) struct ChunkRails {
    key: (i32, i32),
    /// Its pieces with their obstacles, looked up when a rail is first bent near it.
    pieces: Option<Vec<Piece>>,
    /// Drawn bent now.
    bent: bool,
    /// To be looked at: just shown, or a bend near it is new.
    dirty: bool,
    /// When it was last looked at or its mesh made again [s].
    last: f64,
}

impl ChunkRails {
    pub(crate) fn new(key: (i32, i32)) -> Self {
        ChunkRails {
            key,
            pieces: None,
            bent: false,
            dirty: true,
            last: f64::NEG_INFINITY,
        }
    }

    /// Whether a bend at (x, z) may show in this chunk: within `REACH` of its square.
    fn near(&self, p: [f64; 2]) -> bool {
        let r = square(self.key);
        p[0] >= r[0] - REACH && p[0] < r[1] + REACH && p[1] >= r[2] - REACH && p[1] < r[3] + REACH
    }
}

/// How far outside a chunk's square a bent rail piece's end may lie and still move a
/// piece the chunk draws: the piece itself starts in the square, or it is joined to one
/// that does and starts a piece's length away. The longest rail piece of the two road
/// scenes is under 16 m (`tests::pieces_are_short`).
pub(crate) const REACH: f64 = 16.0;

/// A chunk's rails are made again at most this often [s]: ten times a second.
const GAP: f64 = 0.1;

/// The mesh of chunk `key`'s rails as bent now, as the chunk's own meshes are built
/// (`road_view::build_chunk`: from the scene's origin, its vertices from the chunk's
/// corner), with its triangles and how many pieces are bent.
pub(crate) fn chunk_mesh(
    road: &crate::scene::RoadScene,
    key: (i32, i32),
    pieces: &[Piece],
    rails: &Rails,
) -> (Mesh, usize, usize) {
    crate::meshes::with_origin(road_view::scene_origin(road), || {
        let (mut b, bent) = rail_mesh(pieces, rails);
        let r = square(key);
        let off = crate::meshes::to_f32(r[0], r[2]);
        for p in &mut b.pos {
            p[0] -= off[0];
            p[2] -= off[1];
        }
        let n = b.pos.len() / 3;
        let mut m = b.build();
        m.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
        (m, n, bent)
    })
}

/// The pieces chunk `key` draws, with their obstacles (`chunk_rails`, `link`).
pub(crate) fn linked(
    road: &crate::scene::RoadScene,
    layout: &Layout,
    key: (i32, i32),
) -> Vec<Piece> {
    let mut p = crate::meshes::with_origin(road_view::scene_origin(road), || {
        chunk_rails(&road.scene.rails, square(key))
    });
    link(&mut p, layout);
    p
}

/// Draws the rails as the cars have bent them: a chunk's rails are made again when a
/// bend near it is new (or the chunk is shown while rails are bent), at most ten times a
/// second each; the rest of the chunk is not touched. One job a frame, the chunk nearest
/// to a car first: a chunk's obstacles looked up (the first time a rail is bent, or when
/// it is shown after that) or its mesh made. Each took under a millisecond where it was
/// measured, a 4-core cloud machine (`tests::time_to_make_a_chunks_rails_again`). A chunk
/// shown while rails are bent is drawn straight until its turn: two frames for each
/// nearer chunk that waits.
///
/// (Rewind shows the rails as they are now.)
pub(crate) fn bend_rails(
    sim: Res<crate::SimRes>,
    time: Res<Time>,
    mut seen: Local<u64>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    mut chunks: Query<(Entity, &mut ChunkRails, &mut Mesh3d)>,
) {
    let rails = &sim.0.rails;
    let seq = rails.seq();
    if seq == *seen && !chunks.iter().any(|(_, c, _)| c.dirty) {
        return;
    }
    let Some(road) = sim.0.road.as_ref() else {
        *seen = seq;
        return;
    };
    let layout = &sim.0.layout;
    // (fewer than were read: the rails were put back straight, a new scene's)
    let cleared = seq < *seen;
    let new: Vec<[f64; 2]> = if cleared {
        Vec::new()
    } else {
        rails
            .since(*seen)
            .filter_map(|o| match layout.obstacles.get(o as usize)?.shape {
                Shape::Segment { a, b, .. } => Some([a, b]),
                _ => None,
            })
            .flatten()
            .collect()
    };
    *seen = seq;
    let now = time.elapsed_secs_f64();
    let cars: Vec<[f64; 2]> = sim
        .0
        .cars
        .iter()
        .map(|c| c.car.chassis_pose().translation)
        .map(|t| [t.x, t.z])
        .collect();
    let mut next: Option<(f64, Entity)> = None;
    for (e, mut c, _) in &mut chunks {
        if !c.dirty && ((cleared && c.bent) || new.iter().any(|p| c.near(*p))) {
            c.dirty = true;
        }
        if c.dirty && !c.bent && rails.is_empty() {
            c.dirty = false;
        }
        if c.dirty && now - c.last >= GAP {
            let d = cars
                .iter()
                .map(|p| crate::stream::dist_to(c.key, p[0], p[1]))
                .fold(f64::MAX, f64::min);
            if next.is_none_or(|(n, _)| d < n) {
                next = Some((d, e));
            }
        }
    }
    let Some((e, mut c, mut mesh)) = next.and_then(|(_, e)| chunks.get_mut(e).ok()) else {
        return;
    };
    let c = &mut *c;
    let Some(pieces) = &c.pieces else {
        c.pieces = Some(linked(road, layout, c.key));
        return;
    };
    c.dirty = false;
    // (also when it draws none of the bend: it waits its turn like the others)
    c.last = now;
    if !c.bent && pieces.iter().all(|p| line(p, rails).is_none()) {
        return;
    }
    let (m, _, bent) = chunk_mesh(road, c.key, pieces, rails);
    c.bent = bent > 0;
    if let Some(aabb) = bevy::camera::primitives::MeshAabb::get_aabb(&m) {
        // (a scene switch may despawn the chunk in this very frame: `world::sync_world`)
        commands.entity(e).try_insert(aabb);
    }
    mesh.0 = meshes.add(m);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::contact::spread_dent;
    use crate::road_view::{Tiles, LAYER_RAILS, LAYER_THIN};
    use crate::scene::SceneId;

    /// The guard rail as the chunk builder drew it before the rails had a mesh of their
    /// own (`road_view::guard_rail` up to 23 December 2026, into the thin things' layer),
    /// kept word for word: what a straight rail's triangles are compared with.
    fn guard_rail_before(tiles: &mut Tiles, pts: &[[f64; 3]]) {
        let mut since = 0.0;
        for w in pts.windows(2) {
            let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
            let bld = tiles.at(w[0][0], w[0][2], LAYER_THIN);
            let dir = (b - a).with_y(0.0).normalize_or_zero();
            let side = Vec3::new(-dir.z, 0.0, dir.x) * 0.04;
            bld.colour = RAIL;
            for (lo, hi) in [(0.48f32, 0.62f32), (0.62, 0.78)] {
                let (a0, a1, b0, b1) = (
                    a + Vec3::Y * lo,
                    a + Vec3::Y * hi,
                    b + Vec3::Y * lo,
                    b + Vec3::Y * hi,
                );
                // Both faces (thin box without ends).
                bld.quad(
                    a0 + side,
                    b0 + side,
                    b1 + side,
                    a1 + side,
                    Some(a + Vec3::Y * 0.6),
                );
                bld.quad(
                    a0 - side,
                    b0 - side,
                    b1 - side,
                    a1 - side,
                    Some(a + Vec3::Y * 0.6),
                );
            }
            bld.quad(
                a + Vec3::Y * 0.78 + side,
                b + Vec3::Y * 0.78 + side,
                b + Vec3::Y * 0.78 - side,
                a + Vec3::Y * 0.78 - side,
                Some(a),
            );
            since += (b - a).length();
            if since >= 2.0 {
                since = 0.0;
                bld.colour = POST;
                bld.cuboid(
                    a + Vec3::Y * 0.36 - side * 2.0,
                    Vec3::new(0.05, 0.40, 0.05),
                    Quat::from_rotation_y((-dir.z).atan2(dir.x)),
                );
            }
        }
    }

    /// A mesh's triangles to the bit: corners, normals, colours, in order.
    fn bits(b: &MeshBuilder) -> Vec<[u32; 10]> {
        (0..b.pos.len())
            .map(|i| {
                let (p, n, c) = (b.pos[i], b.nor[i], b.col[i]);
                [p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2], c[3]].map(f32::to_bits)
            })
            .collect()
    }

    /// The rails of chunk `keep` as they were drawn before.
    fn before(lines: &[Line3], keep: [f64; 4]) -> MeshBuilder {
        let mut tiles = Tiles::chunk(keep);
        for l in lines {
            if tiles.overlaps(road_view::bbox2(l.pts.iter().map(|p| [p[0], p[2]])), 4.0) {
                guard_rail_before(&mut tiles, &l.pts);
            }
        }
        tiles
            .into_layers()
            .find(|((_, _, layer), _)| *layer == LAYER_THIN)
            .map_or_else(MeshBuilder::new, |(_, b)| b)
    }

    /// The chunks that draw a rail piece, with the metres of rail each draws.
    pub(crate) fn rail_chunks(lines: &[Line3]) -> std::collections::BTreeMap<(i32, i32), f64> {
        let mut out = std::collections::BTreeMap::new();
        for l in lines {
            for w in l.pts.windows(2) {
                let key = (
                    (w[0][0] / CHUNK).floor() as i32,
                    (w[0][2] / CHUNK).floor() as i32,
                );
                *out.entry(key).or_insert(0.0) += (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
            }
        }
        out
    }

    fn scenes() -> Vec<(&'static str, std::sync::Arc<crate::scene::RoadScene>)> {
        [
            ("tusa-cefalu", SceneId::TusaCefalu),
            ("busa", SceneId::Busa),
        ]
        .into_iter()
        .filter_map(|(name, id)| match crate::scene::road(id) {
            Ok(r) => Some((name, r)),
            Err(_) => {
                eprintln!("{name} scene not baked: skipped");
                None
            }
        })
        .collect()
    }

    /// One made-up rail line: pieces of 1 m and of other lengths, round a
    /// bend and over a chunk's edge, climbing.
    fn made_up() -> Vec<Line3> {
        let mut pts = Vec::new();
        let (mut x, mut z, mut yaw) = (200.0f64, 240.0f64, 0.3f64);
        for k in 0..90 {
            pts.push([x, 3.0 + 0.02 * k as f64, z]);
            let step = [1.0, 1.0, 1.0, 0.7, 1.3, 2.0, 0.2, 4.0][k % 8];
            yaw += 0.03;
            x += step * yaw.cos();
            z += step * yaw.sin();
        }
        vec![Line3 { pts }]
    }

    /// Straight rails give the triangles they had, to the bit and in their order: in the
    /// made-up scene and in every chunk with rails of the two road scenes, `rail_mesh`
    /// of the chunk's pieces against the guard rail as it was drawn before; and in the
    /// three chunks with most rail of each scene, the chunk builder's own rail layer is
    /// that mesh, and its thin things hold what they held less the rails.
    #[test]
    fn straight_rails_are_the_triangles_they_were() {
        let none = Rails::default();
        let lines = made_up();
        let mut tris = 0;
        for &key in rail_chunks(&lines).keys() {
            let was = before(&lines, square(key));
            let (now, bent) = rail_mesh(&chunk_rails(&lines, square(key)), &none);
            assert_eq!(bent, 0);
            assert!(bits(&was) == bits(&now), "made-up rail, chunk {key:?}");
            tris += now.pos.len() / 3;
        }
        // (89 pieces of 10 triangles, and posts)
        assert!(tris > 890 + 12 * 30, "{tris} triangles");
        for (name, road) in scenes() {
            crate::meshes::with_origin(road_view::scene_origin(&road), || {
                let chunks = rail_chunks(&road.scene.rails);
                let (mut tris, mut pieces) = (0, 0);
                let layout = crate::layout::Layout::road_scene(&road);
                for &key in chunks.keys() {
                    let was = before(&road.scene.rails, square(key));
                    let ps = linked(&road, &layout, key);
                    let (now, bent) = rail_mesh(&ps, &none);
                    assert_eq!(bent, 0);
                    assert!(bits(&was) == bits(&now), "{name}, chunk {key:?}");
                    tris += now.pos.len() / 3;
                    pieces += ps.len();
                }
                let mut most: Vec<_> = chunks.iter().map(|(k, m)| (*m, *k)).collect();
                most.sort_by(|a, b| b.0.total_cmp(&a.0));
                let sh = road_view::shared(&road.terrain, &road.scene);
                for &(m, key) in most.iter().take(3) {
                    let was = before(&road.scene.rails, square(key));
                    let built = road_view::chunk_tiles(&road, &sh, key, Tiles::chunk(square(key)));
                    let layers: std::collections::BTreeMap<u8, MeshBuilder> =
                        built.into_layers().map(|((_, _, l), b)| (l, b)).collect();
                    assert!(
                        bits(&layers[&LAYER_RAILS]) == bits(&was),
                        "{name}, chunk {key:?}: the builder's rail layer"
                    );
                    eprintln!(
                        "{name}: chunk {key:?} draws {m:.0} m of rail, {} triangles",
                        was.pos.len() / 3
                    );
                }
                eprintln!("{name}: {pieces} rail pieces in {} chunks, {tris} triangles, each chunk's equal to the guard rail drawn before", chunks.len());
            });
        }
    }

    /// The car rolls on for `secs`, no hand on the wheel.
    fn drive(sim: &mut crate::sim::Sim, secs: f64) {
        for _ in 0..(secs / crate::sim::DT) as usize {
            sim.tick(&crate::rail_tests::none());
        }
    }

    /// The flat rail of `rail_tests::flat_sim` as drawn pieces, with their obstacles.
    fn flat_pieces(sim: &crate::sim::Sim) -> Vec<Piece> {
        let pts: Vec<[f64; 3]> = (0..=300).map(|k| [-150.0 + k as f64, 0.0, 0.0]).collect();
        let mut ps: Vec<Piece> = pieces(&pts).collect();
        // (a piece built the other way round is the obstacle with its ends the other way)
        for p in &mut ps {
            let turned = sim.layout.obstacles.iter().any(|ob| matches!(ob.shape, Shape::Segment { a, b, .. } if a == [p.b[0], p.b[2]] && b == [p.a[0], p.a[2]]));
            if turned {
                std::mem::swap(&mut p.a, &mut p.b);
            }
        }
        link(&mut ps, &sim.layout);
        assert!(
            ps.iter().all(|p| p.obstacle.is_some()),
            "every drawn piece finds its obstacle"
        );
        ps
    }

    /// After a crash the drawn beam is at each node where its bend says, within 1 mm, on
    /// the side away from the car; where two pieces meet it is drawn once, between what
    /// the two say; its mesh is the straight one with a span more for each node a bent
    /// piece is split at. With every third piece, and the pieces of one stretch, built
    /// the other way round, the dent runs on through them to the same side.
    #[test]
    fn a_crash_bends_the_drawn_beam_where_the_contact_says() {
        for (name, turned) in [
            ("all one way", (|_| false) as fn(usize) -> bool),
            ("some the other way", |k| {
                k % 3 == 0 || (152..158).contains(&k)
            }),
        ] {
            // (the hatchback 4x4 at 130 km/h and 20 degrees, from z < 0 towards +z)
            let mut sim =
                crate::rail_tests::flat_sim(CarKind::Hatchback4x4, 130.0, 20.0, 0.0, turned);
            drive(&mut sim, 3.0);
            let rails = &sim.rails;
            let deepest = rails.max();
            assert!(deepest > 0.3, "{name}: the rail is bent {deepest:.2} m");
            let ps = flat_pieces(&sim);
            let (mut nodes, mut bent_pieces, mut spans, mut ends) = (0, 0, 0, Vec::new());
            for (k, p) in ps.iter().enumerate() {
                let rec = rails.piece(p.obstacle.unwrap());
                let Some(l) = line(p, rails) else {
                    assert!(
                        rec.is_none_or(|v| v.by.iter().all(|&q| q == 0.0)),
                        "{name}: piece {k} is bent and drawn straight"
                    );
                    spans += 1;
                    continue;
                };
                let v = rec.expect("a bent piece has its record");
                assert_eq!(v.by.len(), 3, "1 m: three nodes");
                assert_eq!(l.len(), 3, "{name}: piece {k} is split at its middle node");
                bent_pieces += 1;
                spans += 2;
                // The side kept is the piece's own: the car pushes towards +z, which is
                // the right of a piece built towards +x and the left of one built back.
                let want = if turned(k) { 1 } else { -1 };
                for (j, &q) in v.by.iter().enumerate() {
                    assert!(
                        q == 0.0 || v.side[j] == want,
                        "{name}: piece {k} node {j} pushed {q} to side {}",
                        v.side[j]
                    );
                }
                // Its middle node: where its bend says, away from the car.
                assert!(
                    (l[1][2] - v.by[1]).abs() < 1e-3 && l[1][2] >= 0.0,
                    "{name}: piece {k} drawn at z {} for a bend of {}",
                    l[1][2],
                    v.by[1]
                );
                assert!((l[1][0] - 0.5 * (p.a[0] + p.b[0])).abs() < 1e-9 && l[1][1] == 0.0);
                nodes += 1;
                // Its ends: between its own bend there and the next piece's.
                for (e, q) in [(0, l[0]), (1, l[2])] {
                    let own = v.by[if e == 0 { 0 } else { 2 }];
                    let other: Vec<f64> = p.joined[e]
                        .iter()
                        .map(|&(i, node, _)| rails.pushed(i, node).abs())
                        .collect();
                    assert_eq!(
                        other.len(),
                        1,
                        "{name}: piece {k} is joined to one piece at each end"
                    );
                    let (lo, hi) = (own.min(other[0]), own.max(other[0]));
                    assert!(
                        q[2] >= lo - 1e-9 && q[2] <= hi + 1e-9 && hi - lo <= 0.2 * 0.25 + 1e-9,
                        "{name}: piece {k} end {e} drawn at z {} between {lo} and {hi}",
                        q[2]
                    );
                    ends.push(([p.a, p.b][e], q));
                }
            }
            // One beam: the end two pieces share is drawn at one point.
            for (at, q) in &ends {
                for (at2, q2) in &ends {
                    assert!(
                        at != at2 || (q[2] - q2[2]).abs() < 1e-12,
                        "{name}: the joint at x {} is drawn at z {} and {}",
                        at[0],
                        q[2],
                        q2[2]
                    );
                }
            }
            assert!(nodes >= 8, "{name}: {nodes} bent pieces");
            // The mesh: every beam vertex within the beam's half thickness of the line,
            // none on the car's side of the straight rail, the deepest where the bend is.
            let (b, bent) = rail_mesh(&ps, rails);
            assert_eq!(bent, bent_pieces);
            let posts = ps.iter().filter(|p| p.post).count();
            assert_eq!(b.pos.len() / 3, 10 * spans + 12 * posts, "{name}");
            let zs: Vec<f32> = (0..b.pos.len())
                .filter(|&i| b.col[i] == RAIL)
                .map(|i| b.pos[i][2])
                .collect();
            let (lo, hi) = zs
                .iter()
                .fold((f32::MAX, f32::MIN), |m, &z| (m.0.min(z), m.1.max(z)));
            assert!(
                lo >= -0.0401 && (hi as f64 - deepest - 0.04).abs() < 1e-3,
                "{name}: beam from z {lo} to {hi}, bent {deepest}"
            );
            eprintln!("{name}: rail bent {deepest:.3} m, {bent_pieces} pieces drawn bent, {} triangles ({} straight)", b.pos.len() / 3, 10 * ps.len() + 12 * posts);
        }
    }

    /// A hundred dents 1 m deep, spread over the coast road's rails, and what they add to
    /// the triangles drawn: each bent piece is split at its nodes. (The design note
    /// reckons about 110 triangles a dent, 11,000 for the hundred.) The longest rail
    /// piece of the two road scenes is shorter than `REACH`.
    #[test]
    fn a_hundred_dents_and_their_triangles() {
        for (name, road) in scenes() {
            let layout = crate::layout::Layout::road_scene(&road);
            let rail_obs: Vec<u32> = (0..layout.obstacles.len() as u32)
                .filter(|&i| layout.obstacles[i as usize].kind == ObstacleKind::Rail)
                .collect();
            let longest = rail_obs
                .iter()
                .map(|&i| match layout.obstacles[i as usize].shape {
                    Shape::Segment { a, b, .. } => (b[0] - a[0]).hypot(b[1] - a[1]),
                    _ => 0.0,
                })
                .fold(0.0, f64::max);
            assert!(longest < REACH, "{name}: a rail piece of {longest:.1} m");
            let mut rails = Rails::default();
            for d in 0..100 {
                let o = rail_obs[(2 * d + 1) * rail_obs.len() / 200];
                spread_dent(&layout, &mut rails, o, 0, 1.0, 1, 0);
            }
            let (mut straight, mut dented, mut bent_pieces, mut chunks) = (0, 0, 0, 0);
            crate::meshes::with_origin(road_view::scene_origin(&road), || {
                for &key in rail_chunks(&road.scene.rails).keys() {
                    let ps = linked(&road, &layout, key);
                    let s = rail_mesh(&ps, &Rails::default()).0.pos.len() / 3;
                    let (b, bent) = rail_mesh(&ps, &rails);
                    straight += s;
                    dented += b.pos.len() / 3;
                    bent_pieces += bent;
                    chunks += (bent > 0) as usize;
                }
            });
            let more = dented - straight;
            eprintln!("{name}: longest rail piece {longest:.2} m; a hundred dents 1 m deep bend {bent_pieces} pieces in {chunks} chunks: {more} triangles more than the {straight} of all its rails straight, {:.0} a dent", more as f64 / 100.0);
            assert!(
                bent_pieces >= 100 && more <= 16_000,
                "{name}: {more} triangles more"
            );
        }
    }

    /// The time to make a chunk's rails again, for the chunk with most rail of each road
    /// scene, with a dent 1 m deep in it: the lookup of its pieces' obstacles (once, when
    /// a rail near the chunk is first bent) and the mesh from its bent pieces (each time,
    /// at most ten times a second). The design note's limit for the second is 1 ms on the
    /// owner's machine; here it is printed, the best and the middle of
    /// 101 runs, and the best held to 3 ms (other tests run beside it).
    #[test]
    fn time_to_make_a_chunks_rails_again() {
        for (name, road) in scenes() {
            let layout = crate::layout::Layout::road_scene(&road);
            let (&key, &m) = rail_chunks(&road.scene.rails)
                .iter()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            // (the best and the middle of 101 runs)
            let timed = |f: &mut dyn FnMut()| {
                let mut t: Vec<f64> = (0..101)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        f();
                        t.elapsed().as_secs_f64() * 1e3
                    })
                    .collect();
                t.sort_by(f64::total_cmp);
                (t[0], t[50])
            };
            let mut ps = Vec::new();
            let look = timed(&mut || ps = linked(&road, &layout, key));
            let mut rails = Rails::default();
            let o = ps[ps.len() / 2].obstacle.unwrap();
            spread_dent(&layout, &mut rails, o, 0, 1.0, 1, 0);
            let mut out = (0, 0);
            let make = timed(&mut || {
                let (m, tris, bent) = chunk_mesh(&road, key, &ps, &rails);
                out = (tris, bent);
                std::hint::black_box(m);
            });
            eprintln!("{name}: chunk {key:?}, {m:.0} m of rail in {} pieces: obstacles looked up in {:.3} ms (middle {:.3}), mesh made again in {:.3} ms (middle {:.3}; {} triangles, {} pieces bent)", ps.len(), look.0, look.1, make.0, make.1, out.0, out.1);
            assert!(out.1 > 0 && make.0 < 3.0, "{name}: {:.3} ms", make.0);
        }
    }

    /// The system: a chunk's rail entity keeps its mesh while no rail is bent, takes a new
    /// one when a rail in it is bent (not one 300 m away), not again within a tenth of a
    /// second, and a chunk shown after the bend is drawn bent two frames later.
    #[test]
    fn a_bend_makes_its_chunks_rails_again() {
        let Some((_, road)) = scenes().into_iter().next() else {
            return;
        };
        let mut sim = crate::sim::Sim::new();
        sim.set_scene(SceneId::TusaCefalu).unwrap();
        let chunks = rail_chunks(&road.scene.rails);
        let (&key, _) = chunks.iter().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        let far = *chunks
            .keys()
            .find(|k| (k.0 - key.0).abs() > 1 || (k.1 - key.1).abs() > 1)
            .unwrap();
        let o = linked(&road, &sim.layout, key)[3].obstacle.unwrap();
        let mut app = App::new();
        app.insert_resource(crate::SimRes(sim))
            .init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .add_systems(Update, bend_rails);
        let spawn = |app: &mut App, key| {
            app.world_mut()
                .spawn((ChunkRails::new(key), Mesh3d::default()))
                .id()
        };
        let (e, e_far) = (spawn(&mut app, key), spawn(&mut app, far));
        let mesh = |app: &App, e: Entity| app.world().get::<Mesh3d>(e).unwrap().0.clone();
        let step = |app: &mut App, secs: f64| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(secs));
            app.update();
        };
        let dent = |app: &mut App, top: f64| {
            let sim = &mut app.world_mut().resource_mut::<crate::SimRes>().0;
            let layout = sim.layout.clone();
            spread_dent(&layout, &mut sim.rails, o, 0, top, 1, 0);
        };
        step(&mut app, 1.0);
        assert!(
            mesh(&app, e) == Handle::default() && mesh(&app, e_far) == Handle::default(),
            "no bend: the meshes as built"
        );
        dent(&mut app, 0.3);
        // (one job a frame: the obstacles of this chunk and of any beside it, the meshes)
        for _ in 0..4 {
            step(&mut app, 1.0);
        }
        let first = mesh(&app, e);
        assert!(
            first != Handle::default(),
            "the bent chunk's rails are made again"
        );
        assert!(
            mesh(&app, e_far) == Handle::default(),
            "a chunk away from the bend keeps its mesh"
        );
        assert!(
            app.world()
                .get::<bevy::camera::primitives::Aabb>(e)
                .is_some(),
            "with its box"
        );
        step(&mut app, 1.0);
        assert!(mesh(&app, e) == first, "nothing new: nothing made");
        dent(&mut app, 0.5);
        step(&mut app, 0.03);
        let deeper = mesh(&app, e);
        assert!(deeper != first, "made again with the deeper bend");
        dent(&mut app, 0.7);
        step(&mut app, 0.03);
        assert!(
            mesh(&app, e) == deeper,
            "not again within a tenth of a second"
        );
        step(&mut app, 0.1);
        let second = mesh(&app, e);
        assert!(second != deeper, "then with the deepest");
        // (a chunk that comes into view after the bend)
        let late = spawn(&mut app, key);
        step(&mut app, 0.02);
        step(&mut app, 0.02);
        assert!(
            mesh(&app, late) != Handle::default(),
            "a chunk shown after the bend is drawn bent"
        );
        assert!(mesh(&app, e) == second);
        // (the rails put back straight)
        app.world_mut().resource_mut::<crate::SimRes>().0.rails = Rails::default();
        step(&mut app, 1.0);
        assert!(
            mesh(&app, e) != second && !app.world().get::<ChunkRails>(e).unwrap().bent,
            "straight again"
        );
    }

    /// A bend growing every frame beside a chunk's border: the chunk over the border, all
    /// its own rails straight, does not hold back the bent one, whichever comes first.
    #[test]
    fn a_straight_chunk_does_not_hold_back_the_bent_one() {
        let Some((_, road)) = scenes().into_iter().next() else {
            return;
        };
        let mut sim = crate::sim::Sim::new();
        sim.set_scene(SceneId::TusaCefalu).unwrap();
        let chunks = rail_chunks(&road.scene.rails);
        // A rail piece 4 to 14 m inside its chunk's border, with rails over the border.
        let (key, beside, o) = chunks
            .keys()
            .find_map(|&key| {
                let beside = (key.0 + 1, key.1);
                chunks.get(&beside)?;
                let edge = square(key)[1];
                let p = linked(&road, &sim.layout, key)
                    .into_iter()
                    .find(|p| (4.0..14.0).contains(&(edge - p.a[0].max(p.b[0]))))?;
                Some((key, beside, p.obstacle?))
            })
            .expect("a rail beside a chunk's border");
        let mut app = App::new();
        app.insert_resource(crate::SimRes(sim))
            .init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .add_systems(Update, bend_rails);
        let ids = [beside, key, beside].map(|k| {
            app.world_mut()
                .spawn((ChunkRails::new(k), Mesh3d::default()))
                .id()
        });
        // (the car over the border, so the straight chunk is the nearer one)
        let q = square(beside);
        app.world_mut().resource_mut::<crate::SimRes>().0.teleport(
            0,
            [q[0] + 100.0, q[2] + 100.0],
            0.0,
        );
        let mut made = 0;
        let mut was = Handle::default();
        for f in 0..60 {
            {
                let sim = &mut app.world_mut().resource_mut::<crate::SimRes>().0;
                let layout = sim.layout.clone();
                spread_dent(&layout, &mut sim.rails, o, 0, 0.1 + 0.002 * f as f64, 1, 0);
            }
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            let now = app.world().get::<Mesh3d>(ids[1]).unwrap().0.clone();
            made += (now != was) as usize;
            was = now;
        }
        assert!((7..=10).contains(&made), "made {made} times in a second");
        assert!(
            app.world().get::<Mesh3d>(ids[0]).unwrap().0 == Handle::default(),
            "the straight chunk keeps its mesh"
        );
    }
}
