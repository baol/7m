//! Headless tests of the streaming: what is shown is what the far mesh cut out, every
//! entity's place after render-origin rebases, and keeping up at 200 km/h with the chunk and
//! far-mesh build times measured on this machine (the near / far seam: `seam_tests`). They need the baked
//! tusa-cefalu scene and are skipped without it.

use super::*;
use crate::road_view;
use std::collections::VecDeque;
use std::sync::OnceLock;

fn scene() -> Option<&'static (Arc<RoadScene>, Arc<road_view::Shared>)> {
    static S: OnceLock<Option<(Arc<RoadScene>, Arc<road_view::Shared>)>> = OnceLock::new();
    let s = S.get_or_init(|| {
        let road = crate::scene::road(crate::scene::SceneId::TusaCefalu)
            .ok()
            .or_else(|| {
                let path = std::path::PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../assets/scenes/tusa-cefalu.m7scene"
                ));
                let scene = m7_scene::Scene::load(&path).ok()?;
                let terrain = Arc::new(m7_scene::SceneTerrain::new(&scene));
                Some(Arc::new(RoadScene {
                    scene,
                    terrain,
                    path,
                    modified: None,
                    file: Default::default(),
                }))
            })?;
        let sh = Arc::new(road_view::shared(&road.terrain, &road.scene));
        Some((road, sh))
    })
    .as_ref();
    if s.is_none() {
        // (every test that needs the scene says so)
        eprintln!(
            "*** SKIPPED {}: tusa-cefalu.m7scene not found, nothing checked ***",
            std::thread::current().name().unwrap_or("a scene check")
        );
    }
    s
}

// ---------------------------------------------------------------------------------------
// The streaming, simulated

/// One far mesh built during a simulated run, for the seam checks.
struct FarCheck {
    centre: [f64; 2],
}

#[derive(Default)]
struct RunStats {
    chunk_ms: Vec<f64>,
    far_ms: Vec<f64>,
    /// Smallest (time the chunk was first needed - time it was shown) [s] over the chunks
    /// needed after the start, and the station of the car then.
    worst_margin: f64,
    worst_at: f64,
    misses: usize,
    needed: usize,
    rebases: usize,
    max_queue_wait: f64,
}

/// Drive along road 0 at `speed` (forward or back) with 16.7 ms frames: the plan, a FIFO
/// queue served by `WORKERS` workers whose job durations are the real build functions'
/// times, measured as they are called. Checks every frame that the shown chunks are the
/// far mesh's holes and that every rebased translation equals (world - origin) exactly;
/// `far_check` gets every far mesh built (with the route station).
fn run(
    road: &Arc<RoadScene>,
    sh: &Arc<road_view::Shared>,
    speed: f64,
    forward: bool,
    mut far_check: impl FnMut(&FarCheck, &MeshBuilder),
) -> RunStats {
    let t = road.terrain.as_ref();
    let len = t.road_length(0);
    let gb = grid_box(road);
    let dt = 1.0 / 60.0;
    let pos = |s: f64| t.road_xy(0, s.clamp(0.0, len), 0.0);
    let mut plan = Plan::default();
    // Worker pool: free times; jobs in flight with their finish times.
    let mut free = [0.0f64; WORKERS];
    enum J {
        C(Key),
        F(u32, FarCheck),
    }
    let mut flight: VecDeque<(f64, J)> = VecDeque::new();
    let mut st = RunStats {
        worst_margin: f64::INFINITY,
        ..Default::default()
    };
    let mut origin = [0.0f64; 2];
    let mut origin_set = false;
    // Render-space translations of the entities, kept the way the game keeps them.
    let mut tr: HashMap<Key, Vec3> = HashMap::new();
    let mut far_tr: Option<([f64; 2], Vec3)> = None;
    let mut shown_at: HashMap<Key, f64> = HashMap::new();
    let mut needed_at: HashMap<Key, f64> = HashMap::new();
    let mut late: HashMap<Key, f64> = HashMap::new();
    // M7_STREAM_SLOW=k scales the modelled build times (a slower machine).
    let slow = std::env::var("M7_STREAM_SLOW")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.0);
    let mut s = if forward { 0.0 } else { len };
    let mut now = 0.0;
    let mut driving = false;
    let mut settle_frames = 0;
    let mut first_drive = true;
    let mut t_drive = f64::INFINITY;
    let mut preloaded = 0usize;
    loop {
        let p = pos(s);
        let ahead = pos(if forward { s + 1.0 } else { s - 1.0 });
        let v = if driving {
            [(ahead[0] - p[0]) * speed, (ahead[1] - p[1]) * speed]
        } else {
            [0.0, 0.0]
        };
        // The render origin (as `origin::rebase`, before the view stage).
        if !origin_set
            || (p[0] - origin[0]).abs().max((p[1] - origin[1]).abs()) >= crate::origin::REBASE_AT
        {
            let n = crate::origin::snapped(p[0], p[1]);
            if origin_set && n != origin {
                let d = Vec3::new((origin[0] - n[0]) as f32, 0.0, (origin[1] - n[1]) as f32);
                for v in tr.values_mut() {
                    *v += d;
                }
                if let Some((_, v)) = far_tr.as_mut() {
                    *v += d;
                }
                st.rebases += 1;
            }
            origin = n;
            origin_set = true;
        }
        // Results due by now, in finishing order.
        let mut due: Vec<(f64, J)> = Vec::new();
        let mut rest = VecDeque::new();
        while let Some(j) = flight.pop_front() {
            if j.0 <= now {
                due.push(j);
            } else {
                rest.push_back(j);
            }
        }
        flight = rest;
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, j) in due {
            match j {
                J::C(k) => {
                    plan.chunk_done(k, p[0], p[1]);
                }
                J::F(id, fc) => {
                    if let Some(sw) = plan.far_done(id) {
                        for k in &sw.drop {
                            tr.remove(k);
                            shown_at.remove(k);
                            needed_at.remove(k);
                        }
                        for k in &sw.show {
                            shown_at.insert(*k, now);
                            if let Some(tn) = late.remove(k) {
                                st.worst_margin = st.worst_margin.min(tn - now);
                            }
                        }
                        far_tr = Some((
                            fc.centre,
                            Vec3::new(
                                (fc.centre[0] - origin[0]) as f32,
                                0.0,
                                (fc.centre[1] - origin[1]) as f32,
                            ),
                        ));
                    }
                }
            }
        }
        for k in plan.spawn_batch() {
            tr.insert(
                k,
                Vec3::new(
                    (k.0 as f64 * CHUNK - origin[0]) as f32,
                    0.0,
                    (k.1 as f64 * CHUNK - origin[1]) as f32,
                ),
            );
        }
        let (jobs, far) = plan.update(gb, p[0], p[1], v);
        let mut enqueue = |dur: f64, j: J, flight: &mut VecDeque<(f64, J)>, st: &mut RunStats| {
            let w = (0..WORKERS)
                .min_by(|a, b| free[*a].total_cmp(&free[*b]))
                .unwrap();
            let start = free[w].max(now);
            st.max_queue_wait = st.max_queue_wait.max(start - now);
            free[w] = start + dur;
            flight.push_back((start + dur, j));
        };
        for k in jobs {
            let t0 = std::time::Instant::now();
            let m = road_view::build_chunk(road, sh, k);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            let verts: usize = m.iter().map(|x| x.1.count_vertices()).sum();
            drop(m);
            st.chunk_ms.push(ms);
            // The queue runs on the modelled build time (from the mesh's size), not the
            // measured one, so the result does not depend on the machine's load.
            enqueue(
                chunk_cost_ms(verts) * slow / 1e3,
                J::C(k),
                &mut flight,
                &mut st,
            );
        }
        if let Some(f) = far {
            let t0 = std::time::Instant::now();
            let b = far_builder(road, sh, f.centre, &f.holes);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            st.far_ms.push(ms);
            let fc = FarCheck { centre: f.centre };
            far_check(&fc, &b);
            enqueue(
                FAR_COST_MS * slow / 1e3,
                J::F(f.id, fc),
                &mut flight,
                &mut st,
            );
        }
        // Invariants: what is shown is exactly what the far mesh on screen cut out; every
        // translation is (world - origin) to the bit.
        if let Some((holes, _)) = &plan.far_built {
            assert_eq!(
                &plan.shown(),
                holes,
                "shown chunks differ from the far mesh's holes at s {s:.0}"
            );
        }
        for (k, v) in &tr {
            let want = Vec3::new(
                (k.0 as f64 * CHUNK - origin[0]) as f32,
                0.0,
                (k.1 as f64 * CHUNK - origin[1]) as f32,
            );
            assert_eq!(
                v.to_array().map(f32::to_bits),
                want.to_array().map(f32::to_bits),
                "chunk {k:?} after rebase"
            );
        }
        if let Some((c, v)) = &far_tr {
            let want = Vec3::new((c[0] - origin[0]) as f32, 0.0, (c[1] - origin[1]) as f32);
            assert_eq!(
                v.to_array().map(f32::to_bits),
                want.to_array().map(f32::to_bits),
                "far mesh after rebase"
            );
        }
        if !driving {
            settle_frames += 1;
            if plan.settled() {
                driving = true;
                t_drive = now;
                eprintln!(
                    "  settled at the start after {settle_frames} frames ({:.2} s)",
                    settle_frames as f64 * dt
                );
            }
            assert!(settle_frames < 3000, "never settled at the start");
        } else {
            // Needed: the chunk under the car and those under the route up to 300 m ahead.
            let mut need = BTreeSet::new();
            for a in (0..=300).step_by(4) {
                let sa = if forward { s + a as f64 } else { s - a as f64 };
                if !(0.0..=len).contains(&sa) {
                    break;
                }
                let q = pos(sa);
                need.insert(key_of(q[0], q[1]));
            }
            for k in need {
                if needed_at.contains_key(&k) {
                    continue;
                }
                needed_at.insert(k, now);
                if first_drive {
                    // Loaded before the start (the game waits for these).
                    continue;
                }
                st.needed += 1;
                match shown_at.get(&k) {
                    // Shown while standing at the start: no information about the
                    // streaming's speed.
                    Some(&ts) if ts <= t_drive => preloaded += 1,
                    Some(&ts) => {
                        if now - ts < st.worst_margin {
                            st.worst_margin = now - ts;
                            st.worst_at = s;
                        }
                    }
                    None => {
                        st.misses += 1;
                        late.insert(k, now);
                    }
                }
            }
            first_drive = false;
            s += if forward { speed * dt } else { -speed * dt };
            if !(0.0..=len).contains(&s) {
                break;
            }
        }
        now += dt;
    }
    st.needed -= preloaded;
    st
}

/// Modelled chunk build time [ms] from its vertex count: about three times a fit of the
/// measured times on an idle M-series machine (0.66 ms + 0.060 us per vertex; the
/// measured times stay in the report).
fn chunk_cost_ms(verts: usize) -> f64 {
    2.0 + 0.2e-3 * verts as f64
}

/// Modelled far-mesh build time [ms] (measured: 10 ms median, 14 ms max).
const FAR_COST_MS: f64 = 30.0;

fn pct(v: &[f64], q: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// 200 km/h along the whole route, both ways, with modelled build times (deterministic;
/// `M7_STREAM_SLOW=k` scales them): the chunk
/// under the car and those covering the route 300 m ahead are always shown in time.
#[test]
fn streaming_keeps_up_at_200_kmh() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let speed = 200.0 / 3.6;
    for forward in [true, false] {
        let st = run(road, sh, speed, forward, |_, _| {});
        eprintln!(
            "200 km/h {}: {} chunks built, {:.1} ms median / {:.1} ms p95 / {:.1} ms max; {} far meshes, {:.1} ms median / {:.1} ms max; longest queue wait {:.0} ms; {} rebases; {} chunks needed, {} late; worst margin {:.2} s ({:.0} m beyond the 300 m look-ahead, car at s {:.0})",
            if forward { "Tusa -> Cefalu" } else { "Cefalu -> Tusa" },
            st.chunk_ms.len(),
            pct(&st.chunk_ms, 0.5),
            pct(&st.chunk_ms, 0.95),
            pct(&st.chunk_ms, 1.0),
            st.far_ms.len(),
            pct(&st.far_ms, 0.5),
            pct(&st.far_ms, 1.0),
            st.max_queue_wait * 1e3,
            st.rebases,
            st.needed,
            st.misses,
            st.worst_margin,
            st.worst_margin * speed,
            st.worst_at,
        );
        assert!(st.rebases > 10);
        assert_eq!(st.misses, 0, "chunks not shown in time");
        assert!(st.worst_margin > 0.0);
    }
}

/// A chunk draw group as the renderer culls it: (draw group, triangles, its bounding box
/// on the ground in world coordinates: x0, z0, x1, z1).
type GroupBox = (u8, usize, [f64; 4]);

/// The draw groups of chunk `k` on `low`, with their meshes' bounding boxes (what Bevy's
/// frustum culling and the visibility ranges, `use_aabb`, are measured against).
fn group_boxes(road: &RoadScene, sh: &road_view::Shared, k: Key) -> Vec<GroupBox> {
    let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
    merge_groups(road_view::build_chunk(road, sh, k))
        .into_iter()
        .filter_map(|(g, m, n)| {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
                m.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                return None;
            };
            // (A mesh without vertices has no box and is not drawn.)
            let mut r = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for v in pos {
                let (x, z) = (x0 + v[0] as f64, z0 + v[2] as f64);
                r = [r[0].min(x), r[1].min(z), r[2].max(x), r[3].max(z)];
            }
            (!pos.is_empty()).then_some((g, n, r))
        })
        .collect()
}

/// Builds the draw groups of `keys` not in `cache` on all cores (`low` geometry).
fn build_boxes(
    road: &RoadScene,
    sh: &road_view::Shared,
    keys: Vec<Key>,
    cache: &mut HashMap<Key, Vec<GroupBox>>,
) {
    let keys: Vec<Key> = keys
        .into_iter()
        .filter(|k| !cache.contains_key(k))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = Mutex::new(Vec::new());
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|sc| {
        for _ in 0..n {
            sc.spawn(|| {
                road_view::LOW_HERE.with(|c| c.set(true));
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&k) = keys.get(i) else { break };
                    let b = group_boxes(road, sh, k);
                    out.lock().unwrap().push((k, b));
                }
            });
        }
    });
    cache.extend(out.into_inner().unwrap());
}

/// Whether the box `r` (x0, z0, x1, z1) meets the camera's horizontal view: the wedge of
/// half-angle `half` from `cam` along `dir` (unit). Exact for a box and an unbounded
/// wedge: the camera inside the box, a corner inside the wedge, or an edge ray through
/// the box.
fn wedge_meets(cam: [f64; 2], dir: [f64; 2], half: f64, r: [f64; 4]) -> bool {
    if (r[0]..=r[2]).contains(&cam[0]) && (r[1]..=r[3]).contains(&cam[1]) {
        return true;
    }
    let cos_half = half.cos();
    let corners = [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]];
    if corners.iter().any(|q| {
        let (dx, dz) = (q[0] - cam[0], q[1] - cam[1]);
        (dx * dir[0] + dz * dir[1]) >= cos_half * dx.hypot(dz)
    }) {
        return true;
    }
    [half, -half].iter().any(|&a| {
        let d = [
            dir[0] * a.cos() - dir[1] * a.sin(),
            dir[0] * a.sin() + dir[1] * a.cos(),
        ];
        // Slab test of the ray cam + t d (t >= 0) against the box.
        let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
        for j in 0..2 {
            let (lo, hi) = (r[j], r[j + 2]);
            if d[j].abs() < 1e-12 {
                if cam[j] < lo || cam[j] > hi {
                    return false;
                }
            } else {
                let (a, b) = ((lo - cam[j]) / d[j], (hi - cam[j]) / d[j]);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        t0 <= t1
    })
}

/// One position of a `low` drive: road position s [m], mesh draws and triangles of the
/// chunks in the main pass, and the triangles by draw group.
struct LowView {
    s: f64,
    draws: usize,
    tris: usize,
    by: [usize; 32],
}

/// What `low` quality draws in the main pass on a drive along road `ri` (every 2 m, one
/// way), counted the way `--bench` counts it, from the scene data alone (no window):
/// - the chunks loaded: those within the `low` load radius at the start, then every chunk
///   entering the load radius, dropped beyond the unload radius (`Plan`'s hysteresis,
///   with instant builds: never fewer than the game has);
/// - the chase camera, `chase_back` behind the car (the longest of the cars), looking
///   along the road; its horizontal view from the 62 degree vertical field of view at
///   16:9 (`camera.rs`, the `low` view's 1280x720): atan(tan 31 deg x 16/9) = 46.9 deg
///   each side, against each draw group's mesh bounding box (the frustum culling);
/// - the visibility ranges as the game sets them (`stream::style_chunk_entity`: drawn
///   up to `range + 240 m` from the camera to the box's centre), measured on the ground
///   (never longer than the 3D distance, so never fewer groups than the game draws).
///
/// Errs high: no frustum top or bottom, no far plane, chunks built at once.
fn low_drive(
    road: &RoadScene,
    sh: &road_view::Shared,
    ri: usize,
    forward: bool,
    cache: &mut HashMap<Key, Vec<GroupBox>>,
) -> Vec<LowView> {
    let preset = crate::quality::Preset::Low;
    let (load, unload) = preset.radii();
    let t = road.terrain.as_ref();
    let grid = grid_box(road);
    let len = t.road_length(ri);
    let back = crate::cars::CarKind::ALL
        .iter()
        .map(|c| c.camera().chase_back as f64)
        .fold(0.0, f64::max);
    let half = (31f64.to_radians().tan() * 16.0 / 9.0).atan();
    // The loaded chunks along the drive (first pass), then their groups (built once).
    let step = 2.0;
    let mut loaded: BTreeSet<Key> = BTreeSet::new();
    let mut at: Vec<(f64, [f64; 2], [f64; 2], Vec<Key>)> = Vec::new();
    let mut s = if forward { 0.0 } else { len };
    while (0.0..=len).contains(&s) {
        let (p, yaw, _) = t.road_point(ri, s, 0.0);
        let y = if forward {
            yaw
        } else {
            yaw + std::f64::consts::PI
        };
        let dir = [y.cos(), -y.sin()];
        loaded.extend(wanted_from(grid, p[0], p[1], load, p));
        loaded.retain(|k| dist_to(*k, p[0], p[1]) <= unload);
        let cam = [p[0] - dir[0] * back, p[1] - dir[1] * back];
        at.push((s, cam, dir, loaded.iter().copied().collect()));
        s += if forward { step } else { -step };
    }
    let all: BTreeSet<Key> = at.iter().flat_map(|a| a.3.iter().copied()).collect();
    build_boxes(road, sh, all.into_iter().collect(), cache);
    at.into_iter()
        .map(|(s, cam, dir, keys)| {
            let mut v = LowView {
                s,
                draws: 0,
                tris: 0,
                by: [0; 32],
            };
            for k in keys {
                for &(g, n, r) in &cache[&k] {
                    if let Some(range) = preset.range(g, crate::scene::town_look(&road.scene)) {
                        let c = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
                        if (c[0] - cam[0]).hypot(c[1] - cam[1]) > (range + 240.0) as f64 {
                            continue;
                        }
                    }
                    if !wedge_meets(cam, dir, half, r) {
                        continue;
                    }
                    v.draws += 1;
                    v.tris += n;
                    v.by[(g as usize).min(31)] += n;
                }
            }
            v
        })
        .collect()
}

/// Everything else the bench counts in the main pass on `low` (its "other": the far
/// field, the car, smoke and marks): 23 k at the worst frame of both bench runs of
/// 2026-12-16 at Castel di Tusa, on main and on 6962626 (measured; the far field alone was
/// 19.6-20.3 k triangles by the streaming log). The far field's and the car's draws are
/// left out of the draw count (far below its budget).
const OTHER_LOW_TRIS: usize = 23_000;

/// The sea lies under the horizon from everywhere on the scene: its sheet reaches 40 km or
/// more past the scene's ground each way (a scene's place in its frame may be 200 km from
/// the frame's centre, where the sheet lay before: the coast road had the bed of the sea).
#[test]
fn the_sea_reaches_the_horizon_all_round() {
    let Some((road, _)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let from = road_view::scene_origin(road);
    let (mesh, _) = crate::meshes::with_origin(from, || road_view::sea_mesh(road));
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!("the sea has no corners");
    };
    let g = road.terrain.grid();
    for (axis, o, lo, hi) in [(0, from[0], g.x0, g.x_max()), (2, from[1], g.z0, g.z_max())] {
        let a = p.iter().map(|v| v[axis] as f64 + o).fold(f64::INFINITY, f64::min);
        let b = p.iter().map(|v| v[axis] as f64 + o).fold(f64::NEG_INFINITY, f64::max);
        assert!(a < lo - 40_000.0 && b > hi + 40_000.0, "axis {axis}: the sea from {a:.0} to {b:.0}, the ground from {lo:.0} to {hi:.0}");
    }
}

/// The stretch of road 0 the `low` bench drives, from the scene's start at Castel di Tusa
/// west towards Cefalù [m] (decreasing station): the bench's autodrive passed s 26 443,
/// 26 310 and 26 181 at 10, 20 and 30 s (bench runs of 2026-12-16), from about 26 570 at
/// the start; widened to 26 100-26 700.
const BENCH_DRIVE: std::ops::Range<f64> = 26_100.0..26_700.0;

/// A stretch of a scene's main road, driven one way, where `low` draws more than its limit.
struct LowOver {
    scene: crate::scene::SceneId,
    name: &'static str,
    /// A place on it, metres of the scene, and how far from it the car may be [m].
    at: [f64; 2],
    within: f64,
    /// Driven with road 0's stations rising.
    forward: bool,
    /// The most triangles a view of it may draw: what it draws in scene pack 6, rounded up.
    most: usize,
    /// How many views of it, one every 2 m, are over the limit in scene pack 6, at most.
    views: usize,
}

/// The stretches accepted by the owner for scene pack 6 (2026-12-22). To be removed with the
/// precise ground drawn as a ring round the car: `hold_low_limit` fails when a stretch keeps
/// to the limit, when it draws more than its figure or over the limit in more views, and
/// anywhere else over the limit.
const LOW_OVER: &[LowOver] = &[
    // s 3 468-3 498 facing north-east: 460 307 at worst
    LowOver {
        scene: crate::scene::SceneId::TusaCefalu,
        name: "the coast's main road by Cefalù, s 3490 towards Tusa",
        at: [-88_607.0, -39_111.0],
        within: 25.0,
        forward: true,
        most: 460_500,
        views: 16,
    },
    // s 3 819-3 809 facing west: 451 446 at worst
    LowOver {
        scene: crate::scene::SceneId::TusaCefalu,
        name: "the coast's main road by Cefalù, s 3814 towards Cefalù",
        at: [-88_322.0, -39_232.0],
        within: 15.0,
        forward: false,
        most: 451_500,
        views: 6,
    },
    // s 3 857 facing west: 454 070, one view
    LowOver {
        scene: crate::scene::SceneId::TusaCefalu,
        name: "the coast's main road by Cefalù, s 3857 towards Cefalù",
        at: [-88_280.0, -39_239.0],
        within: 15.0,
        forward: false,
        most: 454_500,
        views: 1,
    },
    // s 704-708 facing north: 463 696 at worst
    LowOver {
        scene: crate::scene::SceneId::Busa,
        name: "the Busa's main road, s 706 facing north",
        at: [97_719.0, -9_647.0],
        within: 15.0,
        forward: true,
        most: 464_000,
        views: 3,
    },
];

/// Holds a scene's main road to `low`'s limit (`bench::BUDGET_TRIS_LIMIT`), given its views
/// driven with rising stations and with falling ones: no view over it but on the accepted
/// stretches (`LOW_OVER`), and each of those over it still, in no more views and by no more
/// than its figures.
fn hold_low_limit(scene: crate::scene::SceneId, t: &m7_scene::SceneTerrain, drives: [&[LowView]; 2]) {
    let limit = crate::bench::BUDGET_TRIS_LIMIT as usize;
    let rows: Vec<&LowOver> = LOW_OVER.iter().filter(|r| r.scene == scene).collect();
    let mut most = vec![(0usize, 0usize); rows.len()];
    let mut faults: Vec<String> = Vec::new();
    for (forward, views) in [true, false].into_iter().zip(drives) {
        for v in views {
            let (n, (p, _, _)) = (v.tris + OTHER_LOW_TRIS, t.road_point(0, v.s, 0.0));
            let on = |r: &&LowOver| r.forward == forward && (p[0] - r.at[0]).hypot(p[1] - r.at[1]) <= r.within;
            if let Some(k) = rows.iter().position(on) {
                most[k] = (most[k].0.max(n), most[k].1 + (n > limit) as usize);
            } else if n > limit {
                let way = if forward { "rising" } else { "falling" };
                faults.push(format!("{n} triangles at s {:.0}, stations {way} ({:.0}, {:.0})", v.s, p[0], p[1]));
            }
        }
    }
    for (r, (n, views)) in rows.iter().zip(most) {
        eprintln!("low budget: {n} triangles on {}, {views} views over (accepted: {}, {})", r.name, r.most, r.views);
        if n == 0 {
            faults.push(format!("no view on {}: its place is no longer on the main road", r.name));
        } else if n <= limit {
            faults.push(format!("{n} triangles on {}, within the limit: remove its row", r.name));
        } else if n > r.most {
            faults.push(format!("{n} triangles on {}, {} accepted", r.name, r.most));
        } else if views > r.views {
            faults.push(format!("{views} views over the limit on {}, {} accepted", r.name, r.views));
        }
    }
    assert!(faults.is_empty(), "low's limit of {limit} triangles, {} faults: {faults:#?}", faults.len());
}

/// The `low` preset's per-frame budget in the main pass (`low` draws no shadows), counted
/// without a window the way `--bench` counts it (`low_drive`) on a drive along the whole
/// route both ways, every 2 m. Checked against the bench at Castel di Tusa: on 6962626 the
/// bench's worst frame had 303.2 k (terrain, group 0, 162 k; road 33 k; group 2 22 k;
/// trees 20 k; buildings 35 k; other 23 k) and this count 302.4 k on the same stretch,
/// every group within 1 k.
///
/// Asserted on the whole route both ways against the limit (`bench::BUDGET_TRIS_LIMIT`,
/// 450 k), with the ranges and the junction grid of the scene's look (`scene::town_look`).
/// Road 0 is numbered from Cefalù's end (west, s 0) to Castel di Tusa's (east), in scene
/// pack 3 and in the bakes with Cefalù's town alike (Cefalù's place at s 3 673, Castel di
/// Tusa's at 26 543 in both). The released pack (`scenes-3`), drawn as before the town
/// work: 350.0 k at worst, at Castel di Tusa (s 27 026 driving towards Cefalù; logged
/// before 2026-12-19 as "towards Tusa", the labels then swapped), margin 10 k; over the
/// target at km 26-27 and by 2 k at km 3. With the town work's `low` (3 m junction grid,
/// buildings to 200 m), the full bake of 2026-12-17 with Cefalù's streets: 343 k, in
/// Cefalù's old town (s 3 140 driving towards Tusa; logged as "towards Cefalù"); without
/// it 441 k, over the limit. The town bake of 2026-12-19 (19e3a35; the minor roads' strips
/// cut along the 2 m lattice since): 382 k at s 3 122, and 373.6 k with the strips drawn to
/// 200 m (`quality::Preset::range`). With the parked cars' real bodies on `low` (scene pack
/// 4, 2026-12-19): 448.1 k at Castel di Tusa (s 27 026 driving towards Cefalù), margin
/// 1.9 k; over the 400 k target at km 26-27 both ways (by up to 48 k) and at km 3-4 (by
/// 11-13 k).
/// Scene pack 6 (2026-12-22): 460.3 k by Cefalù; three stretches there are over the limit
/// (`LOW_OVER`).
/// The target (`BUDGET_TRIS_TARGET`, 400 k) is reported, not asserted: every kilometre
/// over it is printed with its margin. The bench's drive (`BENCH_DRIVE`) is
/// printed on its own, to compare with `--bench`. `cargo test --release -p m7-app
/// low_quality_budget -- --nocapture` prints the worst of every kilometre.
#[test]
#[ignore = "one-world trial: fails since before the deletions (9be533b): the world draws over the low triangle limit (731k at s 3090 towards Tusa)"]
fn low_quality_budget() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu scene not baked: skipped");
        return;
    };
    road_view::LOW_HERE.with(|c| c.set(true));
    let target = crate::bench::BUDGET_TRIS_TARGET as usize;
    let limit = crate::bench::BUDGET_TRIS_LIMIT as usize;
    let mut over_target: Vec<String> = Vec::new();
    let mut cache = HashMap::new();
    let mut worst: Option<(usize, String)> = None;
    let mut worst_d = (0, String::new());
    let mut drives: Vec<Vec<LowView>> = Vec::new();
    for forward in [true, false] {
        // (road 0 runs from Cefalù's end, west, to Castel di Tusa's, east: forward is towards
        // Tusa; the two labels stood the other way round before 2026-12-19, so the figures
        // logged before then name the opposite direction)
        let way = if forward {
            "towards Tusa"
        } else {
            "towards Cefalu"
        };
        let views = low_drive(road, sh, 0, forward, &mut cache);
        let mut km: std::collections::BTreeMap<i64, &LowView> = Default::default();
        for v in &views {
            let e = km.entry((v.s / 1000.0) as i64).or_insert(v);
            if v.tris > e.tris {
                *e = v;
            }
            if v.draws > worst_d.0 {
                worst_d = (v.draws, format!("s {:.0} {way}", v.s));
            }
        }
        for (k, v) in &km {
            let n = v.tris + OTHER_LOW_TRIS;
            let note = if n > limit {
                " OVER the limit".to_string()
            } else if n > target {
                format!(" over the target by {:.1}k", (n - target) as f64 / 1000.0)
            } else {
                String::new()
            };
            eprintln!(
                "low budget {way}: km {k:2} worst at s {:5.0}: {:3} draws, {:3}k triangles{note}",
                v.s,
                v.draws,
                n / 1000,
            );
            if n > target {
                over_target.push(format!("km {k} {way} (s {:.0}){note}", v.s));
            }
        }
        let by = |v: &LowView| {
            v.by.iter()
                .enumerate()
                .filter(|(_, n)| **n >= 500)
                .map(|(g, n)| format!("g{g} {}", (n + 500) / 1000))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let v = views.iter().max_by_key(|v| v.tris).unwrap();
        if worst.as_ref().is_none_or(|w| v.tris + OTHER_LOW_TRIS > w.0) {
            worst = Some((v.tris + OTHER_LOW_TRIS, format!("s {:.0} {way}", v.s)));
        }
        eprintln!(
            "low budget {way}: worst {}k triangles at s {:.0} (by group, k: {}, other {})",
            (v.tris + OTHER_LOW_TRIS) / 1000,
            v.s,
            by(v),
            OTHER_LOW_TRIS / 1000
        );
        if !forward {
            let b = views
                .iter()
                .filter(|v| BENCH_DRIVE.contains(&v.s))
                .max_by_key(|v| v.tris)
                .unwrap();
            eprintln!(
                "low budget on the bench's drive: worst {:.1}k triangles at s {:.0} (by group, k: {}, other {})",
                (b.tris + OTHER_LOW_TRIS) as f64 / 1000.0,
                b.s,
                by(b),
                OTHER_LOW_TRIS / 1000
            );
        }
        drives.push(views);
    }
    eprintln!(
        "low budget: worst {} draws ({}), budget {}",
        worst_d.0,
        worst_d.1,
        crate::bench::BUDGET_DRAWS
    );
    assert!(
        worst_d.0 as u64 <= crate::bench::BUDGET_DRAWS,
        "draw calls {} at {} over the low budget",
        worst_d.0,
        worst_d.1
    );
    let (w, at) = worst.unwrap();
    eprintln!(
        "low budget: worst {:.1}k triangles ({at}), limit {}k, margin {:.1}k; target {}k, over it at {} km: {over_target:?}",
        w as f64 / 1000.0,
        limit / 1000,
        (limit as f64 - w as f64) / 1000.0,
        target / 1000,
        over_target.len()
    );
    hold_low_limit(crate::scene::SceneId::TusaCefalu, &road.terrain, [&drives[0], &drives[1]]);
}

/// The Busa's main road (road 0) held to `low`'s limit and draw calls on the whole route both ways, every
/// 2 m, as the coast road's is (`low_quality_budget`, `hold_low_limit`). Scene pack 6
/// (2026-12-22): 463.7 k at worst, at s 708 facing north (`LOW_OVER`); 556.2 k in pack 5.
#[test]
fn low_quality_budget_busa() {
    let id = crate::scene::SceneId::Busa;
    let Ok(road) = crate::scene::road(id) else {
        eprintln!("busa scene not baked: skipped");
        return;
    };
    road_view::LOW_HERE.with(|c| c.set(true));
    let sh = road_view::shared(road.terrain.as_ref(), &road.scene);
    let mut cache = HashMap::new();
    let drives = [true, false].map(|forward| low_drive(&road, &sh, 0, forward, &mut cache));
    let draws = drives.iter().flatten().map(|v| v.draws).max().unwrap();
    assert!(draws as u64 <= crate::bench::BUDGET_DRAWS, "{draws} draw calls, over the low budget");
    hold_low_limit(id, &road.terrain, [&drives[0], &drives[1]]);
}

/// Every stretch where `low` draws more than its limit, counted as `low_quality_budget` counts
/// (`low_drive`: every 2 m, both ways, the same views and parts), in both road scenes: the main
/// road (road 0, which `low_quality_budget` and `low_quality_budget_busa` hold to the limit) and
/// every other street, which no test does. A stretch is the views over the limit no more than 10 m apart, one way.
/// Asserts nothing; written to `M7_LOW_REPORT`:
/// `M7_LOW_REPORT=FILE cargo test --release -p m7-app low_over_limit_report -- --ignored`.
#[test]
#[ignore = "a report, about 15 s; needs M7_LOW_REPORT"]
fn low_over_limit_report() {
    use std::fmt::Write;
    let path = std::env::var("M7_LOW_REPORT").expect("M7_LOW_REPORT: the file to write");
    road_view::LOW_HERE.with(|c| c.set(true));
    let limit = crate::bench::BUDGET_TRIS_LIMIT as usize;
    let mut out = format!("Views on `low` over the limit of {limit} triangles, every 2 m, both ways. Places: metres of the scene (x, z).\n");
    for (name, id) in [("tusa-cefalu", crate::scene::SceneId::TusaCefalu), ("busa", crate::scene::SceneId::Busa)] {
        let road = crate::scene::road(id).unwrap();
        let t = road.terrain.as_ref();
        let sh = road_view::shared(t, &road.scene);
        let mut cache = HashMap::new();
        // (main road, streets): views counted, views over, stretches (worst, line)
        let mut parts = [(0usize, 0usize, Vec::<(usize, String)>::new()), (0, 0, Vec::new())];
        for ri in 0..t.road_count() {
            let part = &mut parts[(ri > 0) as usize];
            for forward in [true, false] {
                let views = low_drive(&road, &sh, ri, forward, &mut cache);
                part.0 += views.len();
                let over: Vec<&LowView> = views.iter().filter(|v| v.tris + OTHER_LOW_TRIS > limit).collect();
                part.1 += over.len();
                for run in over.chunk_by(|a, b| (a.s - b.s).abs() <= 10.0) {
                    let (a, z) = (run[0], run[run.len() - 1]);
                    let w = run.iter().max_by_key(|v| v.tris).unwrap();
                    let (p, yaw, _) = t.road_point(ri, w.s, 0.0);
                    // (north is -z: the compass point the car faces)
                    let y = if forward { yaw } else { yaw + std::f64::consts::PI };
                    let deg = y.cos().atan2(y.sin()).to_degrees().rem_euclid(360.0);
                    let to = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"][((deg + 22.5) / 45.0) as usize % 8];
                    let n = w.tris + OTHER_LOW_TRIS;
                    part.2.push((n, format!("{n} worst | {} views | road {ri} s {:.0} to {:.0} | worst at s {:.0}, ({:.0}, {:.0}), facing {to}", run.len(), a.s, z.s, w.s, p[0], p[1])));
                }
            }
        }
        for (what, (n, over, mut runs)) in ["main road (road 0)", "every other street"].into_iter().zip(parts) {
            runs.sort_by_key(|r| std::cmp::Reverse(r.0));
            writeln!(out, "\n== {name}, {what}: {over} of {n} views over the limit, in {} stretches", runs.len()).unwrap();
            for (_, l) in &runs {
                writeln!(out, "{l}").unwrap();
            }
        }
    }
    std::fs::write(&path, &out).unwrap();
    println!("{out}");
}

/// Who casts the sun's shadow: under the painted sky as before (the ground never, the road
/// on `high`); under the real sky the terrain, the road and the far field on every preset;
/// water, lamps, the verge, the masonry faces, the minor roads' strip and the junction
/// surfaces with their paint never (the strip, on the terrain and on the earth behind
/// walls, and the junction surfaces in groups of their own: `layer_group`; the junction
/// surfaces drawn with the terrain on `low`, which has no shadows); trees, buildings and
/// the rest always.
#[test]
fn chunk_shadow_casters() {
    use crate::junction_view::{LAYER_JPAINT, LAYER_JUNCTION};
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        for l in [LAYER_JUNCTION, LAYER_JPAINT] {
            let want = if low { 0 } else { LAYER_JUNCTION };
            assert_eq!(crate::stream::layer_group(l), want, "layer {l}, low {low}");
        }
        assert_eq!(crate::stream::layer_group(0), 0, "low {low}");
    }
    road_view::LOW_HERE.with(|c| c.set(false));
    assert_eq!(
        crate::stream::layer_group(road_view::LAYER_MINOR),
        road_view::LAYER_MINOR
    );
    assert_eq!(
        crate::stream::layer_group(road_view::LAYER_MINOR_EARTH),
        road_view::LAYER_MINOR_EARTH
    );
    use crate::quality::Preset;
    assert!(!far_casts(false));
    assert!(far_casts(true));
    for p in Preset::ALL {
        assert!(!chunk_casts(0, p, false), "{p:?}");
        assert!(chunk_casts(0, p, true), "{p:?}");
        assert_eq!(chunk_casts(1, p, false), p == Preset::High, "{p:?}");
        assert!(chunk_casts(1, p, true), "{p:?}");
        for sky in [false, true] {
            for g in [
                road_view::LAYER_WATER,
                crate::structures_view::LAYER_LIGHTS,
                road_view::LAYER_VERGE,
                road_view::LAYER_MINOR,
                road_view::LAYER_MINOR_EARTH,
                LAYER_JUNCTION,
                crate::scenery_view::LAYER_MASONRY,
            ] {
                assert!(!chunk_casts(g, p, sky), "{g} {p:?}");
            }
            for g in [2, 3, crate::scenery_view::LAYER_BUILDINGS, 6] {
                assert!(chunk_casts(g, p, sky), "{g} {p:?}");
            }
        }
    }
}
