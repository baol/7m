//! The coast road's timed run on `tusa-cefalu`: from the restaurant on the Lampare (the
//! fishing beach below the castle at Castel di Tusa), up the village's streets to the
//! SS113, west along it to Cefalù and through the town to its finish line, with splits
//! at named places on the way (plain data, no Bevy; timed by `courses::Run`, kept by
//! `road_records`).
//!
//! The course is read from its file (`assets/challenges/coast.json`, `challenge_file`),
//! where every point is on the earth, and put on this scene's roads when the scene loads
//! (`from_file`): each street found by its OpenStreetMap ways (what a scene's roads keep),
//! each line, split and town end taken to its station there. Nothing is searched by name
//! here: the names were turned into points once, by the tool that wrote the file
//! (`challenge_fix`, a test). A line that lies off its street is refused with the file,
//! the line and the field, and the scene goes on without its run.
//!
//! The start stands off the route: its box, its line and the streets climbed from there
//! to the route (`Lead`). The finish stands off the route in the same way, with the ways
//! in to it from the route (`InPath`), any of which the run may take; the course is
//! measured along the first. In the towns it passes through any street will do.
//!
//! The course's version is the file's (`challenge_file`: a fingerprint of its course), or
//! the earlier version the file names as the same course (`same_as`), so times saved
//! under it stay current (`road_records`).

use crate::data_file::FileError;
use m7_scene::format::Scene;
use m7_scene::SceneTerrain;
use std::sync::{Arc, Mutex, Weak};

/// The scene the course is on.
pub const SCENE_KEY: &str = "tusa-cefalu";

/// The coast road's run in the table of timed places (`challenges`): one way, on its
/// scene, its course built when the scene loads (`course`); no challenge of the lot.
/// (It has no cards: its finish is a line of its readout; the record word and what is
/// missed are a card's.)
pub const PLACE: crate::challenges::PlaceDef = crate::challenges::PlaceDef {
    place: crate::challenges::Place::Coast,
    key: "coast",
    label: "LAMPARE - CEFALÙ",
    record_word: "COAST",
    missed: ["SPLIT", "SPLITS"],
    armed: "go when ready",
    lot: None,
};

/// Every gate's posts (start and finish): their half side [m]. (Estimate: a light
/// banner's gantry stands on 100 to 150 mm square steel posts; 120 mm here.)
pub const POST_HALF: f64 = 0.06;
/// The start box's side [m] (as the lot's challenges': 6 m by 6 m).
pub const BOX_SIDE: f64 = 6.0;
/// The START board stands at least this far beyond the start box's side, level with its
/// far side, on the right-hand side for the run's way, else on the left [m] (a choice),
/// moved out by up to `BOARD_SEARCH` until it is off every road and `BOARD_CLEAR` from
/// every building and wall (`board_spot`).
#[cfg(test)]
pub const BOARD_OUT: f64 = 1.0;
#[cfg(test)]
pub const BOARD_SEARCH: f64 = 6.0;
/// ... its foot's distance from a building's or a wall's line [m] (a choice: half the
/// board's 2.5 m width and a little).
pub const BOARD_CLEAR: f64 = 1.5;
/// The car is on the route while within this distance of the course's centre line [m]
/// (a choice: the road's width, its verges and a lay-by or a forecourt beside it);
/// farther, the readout says it is off the route (the run goes on).
pub const OFF_ROUTE: f64 = 60.0;
/// Before a start the HUD shows the run's panel only this near the start box [m] (a
/// choice: the box and a few car lengths around it, as the loop's panel shows on the
/// loop's own ground).
pub const SHOW_NEAR: f64 = 40.0;

/// A course point found in the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    /// Station on the route [m] (the start's and the finish's: on their own streets,
    /// `Lead::roads`, `Resolved::finish_road`).
    pub s: f64,
    /// From the start along the route [m].
    pub m: f64,
    pub from: String,
}

/// The course as found in one scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// The start line: `s` its station on the lead's first street (`Lead::road`).
    pub start: Point,
    /// The streets from the start to the route.
    pub lead: Lead,
    pub splits: Vec<Point>,
    /// The finish line: `s` its station on its street, `finish_road`.
    pub finish: Point,
    pub finish_road: usize,
    /// The ways in from the route to the finish, the course's own first (`way_in`).
    pub ins: Vec<InPath>,
    /// The towns' stretches of the course: name, along the course from and to [m], and
    /// their reach (`Town`).
    pub towns: Vec<(String, [f64; 2], f64)>,
    /// The lines as timed: the start's, each split's (as `splits`), the finish's (oriented
    /// for a run by the course's own way in).
    pub start_line: [[f64; 2]; 2],
    pub split_lines: Vec<[[f64; 2]; 2]>,
    pub finish_line: [[f64; 2]; 2],
    /// The start box's middle (x, z) and its turn (a car's yaw: facing the start line).
    pub box_at: ([f64; 2], f64),
    /// The START board's foot (x, z), if a clear spot was found for it.
    pub board: Option<[f64; 2]>,
    /// The gates' posts' middles (x, z), left and right: the start's, the finish's.
    pub posts: [[[f64; 2]; 2]; 2],
    /// The route hint's cones, across the side roads meeting the route.
    pub hints: Vec<[f64; 2]>,
    /// How far from the course the readout says the car is off it [m] (the file's
    /// `rules.off_route_m`, else `OFF_ROUTE`).
    pub off_route: f64,
    /// Whether the finish counts crossed either way (the file's `finish.either_way`).
    pub finish_either_way: bool,
    /// Each split's band and flags drawn (the file's `visible`), as `splits`.
    pub split_shown: Vec<bool>,
    /// +1 when the run goes the way the station grows, -1 when against it.
    pub dir: f64,
    /// The course's version: the fingerprint of the file's course, or the earlier version
    /// it names as the same course (`challenge_file::Challenge::version`, `same_as`).
    pub version: String,
    /// The scene's identity (`scene_id`).
    pub scene: String,
}

impl Resolved {
    /// Start to finish along the course [m].
    pub fn length(&self) -> f64 {
        self.finish.m
    }

    /// From the start along the course to the route's station `s` [m] (under the lead's
    /// length before the lead joins the route).
    pub fn along(&self, s: f64) -> f64 {
        self.lead.len + (s - self.lead.join) * self.dir
    }

    /// The route's station `m` along the course [m] (from the lead's length on).
    #[cfg(test)]
    pub fn station(&self, m: f64) -> f64 {
        self.lead.join + (m - self.lead.len) * self.dir
    }

    /// Where the point `p` is on the course: along it [m] (negative in the box, before the
    /// line) and how far off it [m]: on the lead's streets, the route or a way in to the
    /// finish, whichever is nearest.
    ///
    /// On the route only between the lead's join and where the course's way in leaves it
    /// (farther along: the distance to that point). On a way in to the finish: along the
    /// course's own, from where it leaves the route; along another, the finish less what
    /// is left of that way (so the readout's distance to the finish is that way's).
    pub fn locate(&self, t: &SceneTerrain, p: [f64; 2]) -> Option<(f64, f64)> {
        self.nearest(t, p).map(|(m, d, _)| (m, d))
    }

    /// `locate`, and a third figure: along the course as a stretch of it sees it (on a
    /// way in other than the course's own, from where it leaves the route to the finish
    /// in proportion to the way's length: no jump where it leaves).
    fn nearest(&self, t: &SceneTerrain, p: [f64; 2]) -> Option<(f64, f64, f64)> {
        let turn = self.ins[0].leave;
        let route = t.nearest_on(0, p[0], p[1]).map(|(s, d, _)| {
            if self.along(s) > self.along(turn) {
                let (q, _, _) = t.road_point(0, turn, 0.0);
                let m = self.along(turn);
                (m, (p[0] - q[0]).hypot(p[1] - q[1]), m)
            } else {
                let m = self.along(s);
                (m, d.abs(), m)
            }
        });
        let lead = self.lead.nearest(p).map(|(m, d)| (m, d, m));
        let ins = self.ins.iter().enumerate().filter_map(|(k, w)| {
            nearest_on_path(&w.path, p).map(|(u, d)| {
                let from = self.along(w.leave);
                if k == 0 {
                    (from + u, d, from + u)
                } else {
                    let f = u / w.len.max(1.0);
                    (
                        self.finish.m - (w.len - u),
                        d,
                        from + f * (self.finish.m - from),
                    )
                }
            })
        });
        route
            .into_iter()
            .chain(lead)
            .chain(ins)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The town the point `p` is in, if any (`Town`): within its reach of the course's
    /// centre line, along the course in its stretch.
    pub fn town_at(&self, t: &SceneTerrain, p: [f64; 2]) -> Option<&str> {
        let (_, d, m) = self.nearest(t, p)?;
        self.towns
            .iter()
            .find(|(_, r, reach)| d <= *reach && (r[0]..=r[1]).contains(&m))
            .map(|(n, _, _)| n.as_str())
    }

    /// Where the first way in to the finish leaves the route, along the course [m]: no
    /// split past it.
    #[cfg(test)]
    pub fn fork(&self) -> f64 {
        crate::challenge_fix::fork_of(&self.lead, self.dir, &self.ins)
    }

    /// The course's own street under `p` (on its asphalt, kerbs or verge): the route
    /// between the lead's join and where the course's way in leaves it, the lead's
    /// streets, the ways in to the finish; the nearest of them, `None` when `p` is on
    /// none (off the road, or on another street).
    pub fn on_course(&self, t: &SceneTerrain, p: [f64; 2]) -> Option<OnCourse> {
        let lo = |a: f64, b: f64| a.min(b) - 1.0;
        let hi = |a: f64, b: f64| a.max(b) + 1.0;
        let route = {
            let (a, b) = (self.lead.join, self.ins[0].leave);
            t.nearest_on(0, p[0], p[1])
                .filter(|(s, _, _)| (lo(a, b)..=hi(a, b)).contains(s))
                .map(|(s, d, _)| (0, s, self.dir, d))
        };
        let legs = self
            .lead
            .legs
            .iter()
            .chain(self.ins.iter().flat_map(|w| w.legs.iter()))
            .filter_map(|&(road, a, b)| {
                t.nearest_on(road, p[0], p[1])
                    .filter(|(s, _, _)| (lo(a, b)..=hi(a, b)).contains(s))
                    .map(|(s, d, _)| (road, s, if b >= a { 1.0 } else { -1.0 }, d))
            });
        route
            .into_iter()
            .chain(legs)
            .min_by(|x, y| x.3.abs().total_cmp(&y.3.abs()))
            .filter(|&(road, s, _, d)| {
                let smp = sample_on(t, road, s);
                let k = usize::from(d > 0.0);
                d.abs() <= smp.hw[k] + smp.kerb[k] + smp.verge
            })
            .map(|(road, s, dir, _)| OnCourse { road, s, dir })
    }

    /// Along the course at `p` without a jump anywhere (`nearest`'s third figure: on a way
    /// in other than the course's own, in proportion to it), for comparing two points
    /// near each other (a reset in place).
    pub fn steady_along(&self, t: &SceneTerrain, p: [f64; 2]) -> Option<f64> {
        self.nearest(t, p).map(|(_, _, m)| m)
    }

    /// One line per point, for the board and the record file's course notes.
    pub fn describe(&self) -> String {
        let mut out = format!(
            "{} to {}, {:.2} km, {} splits",
            self.start.name,
            self.finish.name,
            self.length() / 1000.0,
            self.splits.len()
        );
        for p in &self.splits {
            out += &format!("\n  {:5.2} km  {}", p.m / 1000.0, p.name);
        }
        out
    }
}

/// A spot on the course's own streets (`Resolved::on_course`): the scene road, its
/// station, and the run's way along it (+1: the station growing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnCourse {
    pub road: usize,
    pub s: f64,
    pub dir: f64,
}

/// The streets from the start line to the route (`LeadStart::ways`), as found in the
/// scene: each street is driven from where the one before it left off to where it comes
/// nearest the next (on a one-way street only the way it runs), the last to where it
/// comes nearest the route.
#[derive(Clone, Debug, PartialEq)]
pub struct Lead {
    /// The scene roads, in order; the first is the line's.
    pub roads: Vec<usize>,
    /// The way the run crosses the line: +1 the first road's station growing.
    pub dir: f64,
    /// The path: from the start box's middle over the line along the streets' centre
    /// lines to the route's centre line at `join` (x, z), and the line's distance along it.
    pub path: Vec<[f64; 2]>,
    pub at_line: f64,
    /// The line's station on the first road (`LeadStart::line_at` taken to it).
    pub line_s: f64,
    /// Each street as driven: its road, and its stations where it is entered and left.
    pub legs: Vec<(usize, f64, f64)>,
    /// From the line to the route [m], and the route's station there.
    pub len: f64,
    pub join: f64,
}

impl Lead {
    /// Along the lead from the line [m] and the distance off its path, for the point
    /// nearest `p` on the path.
    pub fn nearest(&self, p: [f64; 2]) -> Option<(f64, f64)> {
        nearest_on_path(&self.path, p).map(|(u, d)| (u - self.at_line, d))
    }
}

/// The scene roads holding these OpenStreetMap ways, one each, in order.
pub(crate) fn roads_of(scene: &Scene, ids: &[u64]) -> Result<Vec<usize>, String> {
    ids.iter()
        .map(|id| {
            scene
                .roads
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, r)| r.osm.contains(id))
                .map(|(k, _)| k)
                .ok_or_else(|| format!("no street of OpenStreetMap way {id} in the scene"))
        })
        .collect()
}

/// A path's length [m].
pub(crate) fn path_length(pts: &[[f64; 2]]) -> f64 {
    pts.windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// The point of a path nearest `p`: its distance along the path from its first point
/// [m] and from `p` [m].
pub(crate) fn nearest_on_path(path: &[[f64; 2]], p: [f64; 2]) -> Option<(f64, f64)> {
    let mut u = 0.0;
    let mut best: Option<(f64, f64)> = None;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dz);
        let f = if l > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (l * l)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (a[0] + f * dx - p[0]).hypot(a[1] + f * dz - p[1]);
        if best.is_none_or(|b| d < b.1) {
            best = Some((u + f * l, d));
        }
        u += l;
    }
    best
}

/// A way from the route to the finish line, as found in the scene (`WayIn`'s streets
/// driven by `drive_streets`): from the route's centre line where its first street
/// leaves it to the line's middle.
#[derive(Clone, Debug, PartialEq)]
pub struct InPath {
    pub name: String,
    /// The scene roads, in order, and each as driven (`Lead::legs`).
    pub roads: Vec<usize>,
    pub legs: Vec<(usize, f64, f64)>,
    /// The route's station where the way leaves it, and the path from there to the
    /// line's middle (x, z) and its length [m].
    pub leave: f64,
    pub path: Vec<[f64; 2]>,
    pub len: f64,
}

/// FNV-1a, 64 bits (a fingerprint, not a checksum against tampering).
#[derive(Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= x as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
        self.bytes(&[0]);
    }
    /// A length rounded to `q` metres.
    pub fn metres(&mut self, v: f64, q: f64) {
        self.bytes(&((v / q).round() as i64).to_le_bytes());
    }
    pub fn hex(self) -> String {
        format!("{:08x}", (self.0 ^ (self.0 >> 32)) as u32)
    }
}

/// The scene's identity: its name and a fingerprint of what it holds (every road's
/// samples to the centimetre, the places, and how many buildings, walls, trees and
/// props). The same bake gives the same identity on every platform (the web build has
/// no file to hash: this is read from the scene itself).
pub fn scene_id(scene: &Scene) -> String {
    let mut h = Fnv::default();
    h.str(&scene.name);
    for r in &scene.roads {
        h.str(&r.name);
        for smp in &r.samples {
            h.metres(smp.p[0], 0.01);
            h.metres(smp.p[1], 0.01);
            h.metres(smp.y, 0.01);
        }
    }
    for p in &scene.places {
        h.str(&p.name);
        h.metres(p.s, 0.01);
    }
    for n in [
        scene.buildings.len(),
        scene.walls.len(),
        scene.trees.len(),
        scene.props.len(),
    ] {
        h.bytes(&(n as u64).to_le_bytes());
    }
    format!("{} {}", scene.name, h.hex())
}

/// The run's course for the timer (`courses::Course`): the start line, a line per split
/// and the finish line, one way (the finish either way).
pub fn course(r: &Resolved, t: &SceneTerrain) -> crate::courses::Course {
    use crate::courses::{Course, Lie, Place, Start, Step};
    use crate::test_yard::Check;
    let mut steps = Vec::new();
    let mut stations = vec![r.start.name.clone()];
    for (p, &[a, b]) in r.splits.iter().zip(&r.split_lines) {
        stations.push(p.name.clone());
        steps.push(Step {
            check: Check::Gate { a, b },
            entry: None,
            near: None,
            alt: None,
            alt_near: None,
            station: stations.len() - 1,
        });
    }
    // The finish: crossed either way (the ways in reach it from both ends of its
    // street): its line, and the same line the other way round as its `alt`.
    stations.push(r.finish.name.clone());
    let [a, b] = r.finish_line;
    steps.push(Step {
        check: Check::Gate { a, b },
        entry: None,
        near: None,
        alt: r.finish_either_way.then_some([b, a]),
        alt_near: None,
        station: stations.len() - 1,
    });
    let (hp, yaw, _) = home(t, r);
    let (bc, box_yaw) = box_middle(t, r);
    let h = 0.5 * BOX_SIDE;
    Course {
        place: Place::Coast,
        bounds: [f64::MIN, f64::MAX, f64::MIN, f64::MAX],
        start: Start::Line(r.start_line),
        steps,
        stations,
        laps: false,
        one_way: true,
        cones: Vec::new(),
        cone_offset: 0,
        home: (hp, yaw),
        // (The box turned with the road, `box_yaw`.)
        start_box: [bc[0] - h, bc[0] + h, bc[1] - h, bc[1] + h],
        box_yaw,
        // (No R spots on the road: the reset key resets in place there.)
        spots: Vec::new(),
        obstacles: Vec::new(),
        ways: Vec::new(),
        lie: Lie::Level,
    }
}

/// `--at lampare`, the restart key and the scene's own start: the car in the start box's
/// middle, facing the start line's middle: (x, z), yaw, the ground's level there
/// (`Sim::teleport_level`).
pub fn home(t: &SceneTerrain, r: &Resolved) -> ([f64; 2], f64, f64) {
    let (p, yaw) = box_middle(t, r);
    (p, yaw, t.height_at_bare(p[0], p[1]))
}

/// The sample of road `road` nearest station `s`.
pub fn sample_on(t: &SceneTerrain, road: usize, s: f64) -> &m7_scene::format::RoadSample {
    let ss = t.samples(road);
    let k = ss.partition_point(|q| q.s < s).min(ss.len() - 1);
    if k > 0 && (ss[k - 1].s - s).abs() < (ss[k].s - s).abs() {
        &ss[k - 1]
    } else {
        &ss[k]
    }
}

/// The start box's middle (x, z) and its turn, facing the start line's middle (a yaw as
/// the road's: `[cos, -sin]` is forward).
pub fn box_middle(_t: &SceneTerrain, r: &Resolved) -> ([f64; 2], f64) {
    r.box_at
}

/// Whether `q` lies within `clear` of the line through `pts` (`closed`: a footprint, `q`
/// inside it too).
#[cfg(test)]
pub fn near_line(pts: &[[f64; 2]], closed: bool, q: [f64; 2], clear: f64) -> bool {
    let n = pts.len();
    // (Far off: not near. A footprint or a wall is a few hundred metres at most.)
    if n == 0
        || pts
            .iter()
            .all(|p| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) > 500.0)
    {
        return false;
    }
    let segs = if closed { n } else { n - 1 };
    let mut inside = false;
    for i in 0..segs.max(1) {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dz * dz;
        let f = if l2 > 0.0 {
            (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (a[0] + f * dx - q[0]).hypot(a[1] + f * dz - q[1]) < clear {
            return true;
        }
        if closed && (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / dz * dx {
            inside = !inside;
        }
    }
    inside
}

/// The start names `--at` knows on this scene (the course's start, as its file names it).
pub fn start_names(scene_key: &str) -> Vec<String> {
    if scene_key != SCENE_KEY {
        return Vec::new();
    }
    crate::challenge_file::load(PLACE.key)
        .and_then(|(_, text)| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|v| v["start"]["name"].as_str().map(str::to_string))
        .into_iter()
        .collect()
}

/// The coast run in this scene, put on its roads once per scene (its file read and
/// parsed once) and handed to every part that needs it: the run (`course_run`), the marks
/// on the road (`course_view`), the scene's first spawn (`layout`) and `--at`. A file that
/// does not fit is reported here, once, and then no part has the run: none can show a run
/// another has not got. (Kept while the scene's terrain lives; a rebuilt scene, as
/// `--watch-scene` makes, is put on its roads again, and so is the file read again by
/// `--watch-challenges`.)
pub fn for_scene(road: &crate::scene::RoadScene) -> Option<Arc<Resolved>> {
    type Done = Vec<(Weak<SceneTerrain>, u64, Option<Arc<Resolved>>)>;
    static DONE: Mutex<Done> = Mutex::new(Vec::new());
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    // (Placed again after the file was read again, `challenge_list::file_generation`.)
    let generation = crate::challenge_list::file_generation();
    done.retain(|(w, g, _)| w.strong_count() > 0 && *g == generation);
    let this = Arc::as_ptr(&road.terrain);
    if let Some((_, _, r)) = done.iter().find(|(w, _, _)| std::ptr::eq(w.as_ptr(), this)) {
        return r.clone();
    }
    let r = match from_file(&road.scene, &road.terrain) {
        Ok(r) => {
            bevy::log::info!("timed run: {}", r.describe());
            Some(Arc::new(r))
        }
        // (The coast road without its run: its file does not fit; other scenes have none.)
        Err(e) if road.scene.name == SCENE_KEY => {
            bevy::log::warn!("no timed run on this scene: {e}");
            None
        }
        Err(e) => {
            bevy::log::debug!("no timed run on this scene: {e}");
            None
        }
    };
    done.push((Arc::downgrade(&road.terrain), generation, r.clone()));
    r
}

/// The coast run's course in this scene, from its file (`challenge_file::load`: the user's
/// copy if there is one, else the game's own). `Err` names the file, the line and the
/// field of what does not fit the scene (`FileError`), or says the scene is another.
pub fn from_file(scene: &Scene, t: &SceneTerrain) -> Result<Resolved, String> {
    if scene.name != SCENE_KEY {
        return Err(format!(
            "the timed run is on {SCENE_KEY}, not {}",
            scene.name
        ));
    }
    let (file, text) = crate::challenge_file::load(PLACE.key).ok_or("no coast.json")?;
    place(scene, t, &file, &text).map_err(|e| e.to_string())
}

/// The station where the line `l` crosses road `road`'s centre line; `Err` how far its
/// middle lies from it [m] when it does not cross it (its ends on one side, or the
/// crossing found not on the road: past its end, or between two of its strands).
fn crossing(t: &SceneTerrain, road: usize, l: [[f64; 2]; 2]) -> Result<f64, f64> {
    let at = |f: f64| {
        let p = [
            l[0][0] + f * (l[1][0] - l[0][0]),
            l[0][1] + f * (l[1][1] - l[0][1]),
        ];
        t.nearest_on(road, p[0], p[1]).map(|(s, d, _)| (s, d))
    };
    let off = || at(0.5).map_or(f64::INFINITY, |(_, d)| d.abs());
    let (Some((_, d0)), Some((_, d1))) = (at(0.0), at(1.0)) else {
        return Err(off());
    };
    if d0.signum() == d1.signum() {
        return Err(off());
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let m = 0.5 * (lo + hi);
        match at(m) {
            Some((_, d)) if d.signum() == d0.signum() => lo = m,
            _ => hi = m,
        }
    }
    match at(0.5 * (lo + hi)) {
        Some((s, d)) if d.abs() <= ON_LINE => Ok(s),
        _ => Err(off()),
    }
}

/// A file's point on a street's centre line is this near it [m] (a choice: the file's
/// points are written to the millimetre from the same centre line; a metre takes in a
/// rebake's small moves and nothing of a neighbouring street).
const ON_LINE: f64 = 1.0;

/// A leg's streets as driven (`Lead::legs`): each scene road found by its way, and its
/// stations at the file's points where it is entered and left.
fn streets_of(
    scene: &Scene,
    t: &SceneTerrain,
    leg: &crate::challenge_file::Leg,
    at: &crate::data_file::Reader,
    field: &str,
) -> Result<Vec<(usize, f64, f64)>, FileError> {
    leg.streets
        .iter()
        .enumerate()
        .map(|(k, st)| {
            let f = format!("{field}.streets[{k}]");
            let road = roads_of(scene, &[st.way]).map_err(|e| at.at(&f, e))?[0];
            let Some((a, da, _)) = t.nearest_on(road, st.enter[0], st.enter[1]) else {
                return Err(at.at(&f, "its street has no centre line".into()));
            };
            if da.abs() > ON_LINE {
                return Err(at.at(
                    &format!("{f}.enter"),
                    format!("{:.0} m off its street: not this scene's", da.abs()),
                ));
            }
            // (The leave: `length` from the entry, either way along the street, whichever
            // lies at the file's point.)
            let end = t.samples(road).last().map_or(0.0, |q| q.s);
            let b = [a + st.length, a - st.length]
                .into_iter()
                .filter(|s| (-0.5..=end + 0.5).contains(s))
                .map(|s| {
                    let p = t.road_point(road, s.clamp(0.0, end), 0.0).0;
                    (
                        s.clamp(0.0, end),
                        (p[0] - st.leave[0]).hypot(p[1] - st.leave[1]),
                    )
                })
                .min_by(|x, y| x.1.total_cmp(&y.1));
            match b {
                Some((b, d)) if d <= ON_LINE => Ok((road, a, b)),
                _ => Err(at.at(
                    &format!("{f}.leave"),
                    "not its street's centre line `length_m` from its entry".into(),
                )),
            }
        })
        .collect()
}

fn mid(l: [[f64; 2]; 2]) -> [f64; 2] {
    [0.5 * (l[0][0] + l[1][0]), 0.5 * (l[0][1] + l[1][1])]
}

/// The file's course put on this scene's roads (`from_file`).
pub fn place(
    scene: &Scene,
    t: &SceneTerrain,
    file: &str,
    text: &str,
) -> Result<Resolved, FileError> {
    let g = m7_scene::world::georef(scene);
    let to = |lat: f64, lon: f64| g.latlon_to_local(lat, lon);
    let c = crate::challenge_file::read(file, text, Some(&to))?;
    let at = crate::data_file::Reader { file, text };
    let off = |f: &str, d: f64, of: &str| {
        at.at(
            f,
            format!("does not cross {of} (its middle {d:.0} m from it): not this scene's"),
        )
    };
    let (Some(finish), [climb, route], false) = (&c.finish, &c.legs[..], c.ways_in.is_empty())
    else {
        return Err(at.at(
            "legs",
            "the coast run has two legs (the climb, the route), ways in and a finish".into(),
        ));
    };
    if route
        .osm_ways
        .iter()
        .any(|w| !scene.roads[0].osm.contains(w))
    {
        return Err(at.at(
            "legs[1].osm_ways",
            "not all on this scene's main road".into(),
        ));
    }
    // The start and the streets climbed from it to the route.
    let legs = streets_of(scene, t, climb, &at, "legs[0]")?;
    let roads: Vec<usize> = legs.iter().map(|l| l.0).collect();
    let Some(&(first, _, first_out)) = legs.first() else {
        return Err(at.at("legs[0].streets", "the climb has no streets".into()));
    };
    let line_s =
        crossing(t, first, c.start.line).map_err(|d| off("start.line", d, "its street"))?;
    let path = climb.line.clone();
    let at_line = nearest_on_path(&path, mid(c.start.line)).map_or(0.0, |(u, _)| u);
    let ldir = if first_out < line_s { -1.0 } else { 1.0 };
    let end = *path.last().unwrap();
    let (join, _, _) = t
        .nearest_on(0, end[0], end[1])
        .ok_or_else(|| at.at("legs[0].line", "not near the route".into()))?;
    let lead = Lead {
        roads,
        dir: ldir,
        len: path_length(&path) - at_line,
        path,
        at_line,
        line_s,
        legs,
        join,
    };
    // The ways in to the finish.
    let ins: Vec<InPath> = c
        .ways_in
        .iter()
        .enumerate()
        .map(|(k, w)| {
            let legs = streets_of(scene, t, w, &at, &format!("ways_in[{k}]"))?;
            let roads: Vec<usize> = legs.iter().map(|l| l.0).collect();
            if roads.is_empty() {
                return Err(at.at(
                    &format!("ways_in[{k}].streets"),
                    "a way in has no streets".into(),
                ));
            }
            let p0 = w.line[0];
            let (leave, _, _) = t
                .nearest_on(0, p0[0], p0[1])
                .ok_or_else(|| at.at(&format!("ways_in[{k}].line"), "not near the route".into()))?;
            Ok(InPath {
                name: w.name.clone(),
                legs,
                roads,
                leave,
                len: path_length(&w.line),
                path: w.line.clone(),
            })
        })
        .collect::<Result<_, FileError>>()?;
    let dir = if ins[0].leave < lead.join { -1.0 } else { 1.0 };
    let along = |s: f64| lead.len + (s - lead.join) * dir;
    // The finish: on the street of the course's own way in nearest its line.
    let fm = mid(finish.line);
    let finish_road = ins[0]
        .roads
        .iter()
        .copied()
        .filter_map(|r| t.nearest_on(r, fm[0], fm[1]).map(|(_, d, _)| (r, d.abs())))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(ins[0].roads[0], |(r, _)| r);
    let fs =
        crossing(t, finish_road, finish.line).map_err(|d| off("finish.line", d, "its street"))?;
    let finish_pt = Point {
        name: finish.name.clone(),
        s: fs,
        m: along(ins[0].leave) + ins[0].len,
        from: finish.from.clone(),
    };
    // The splits, in order along the route between the climb's end and the first way in
    // to leave it (a split past it is not on every way in).
    let fork = ins
        .iter()
        .map(|w| along(w.leave))
        .fold(f64::INFINITY, f64::min);
    let mut splits = Vec::new();
    let mut split_lines = Vec::new();
    for (k, cp) in c.checkpoints.iter().enumerate() {
        let f = format!("checkpoints[{k}].line");
        let crate::test_yard::Check::Gate { a, b } = cp.check else {
            return Err(at.at(
                &format!("checkpoints[{k}].kind"),
                "a split on the road is a gate".into(),
            ));
        };
        let s = crossing(t, 0, [a, b]).map_err(|d| off(&f, d, "the route"))?;
        let m = along(s);
        let before = splits.last().map_or(lead.len, |p: &Point| p.m);
        if m <= before || m >= fork {
            return Err(at.at(
                &f,
                format!(
                    "{:.2} km along the course: out of order, or not on the route between \
                     the climb's end and the first way in ({:.2} to {:.2} km)",
                    m / 1000.0,
                    lead.len / 1000.0,
                    fork / 1000.0
                ),
            ));
        }
        splits.push(Point {
            name: cp.name.clone(),
            s,
            m,
            from: cp.from.clone(),
        });
        split_lines.push([a, b]);
    }
    let towns = c
        .towns
        .iter()
        .map(|tw| {
            let end = |p: Option<[f64; 2]>, open: f64| {
                p.and_then(|p| t.nearest_on(0, p[0], p[1]))
                    .map_or(open, |(s, _, _)| along(s))
            };
            (
                tw.name.clone(),
                [end(tw.from, f64::NEG_INFINITY), end(tw.to, f64::INFINITY)],
                tw.reach,
            )
        })
        .collect();
    if c.box_size != [BOX_SIDE, BOX_SIDE] {
        return Err(at.at(
            "start.box.size_m",
            format!("a start box on the road is {BOX_SIDE} m by {BOX_SIDE} m"),
        ));
    }
    let posts = |g: &crate::challenge_file::Gate, f: &str| {
        g.posts
            .ok_or_else(|| at.at(f, "a gate's posts are missing".into()))
    };
    Ok(Resolved {
        start: Point {
            name: c.start.name.clone(),
            s: line_s,
            m: 0.0,
            from: c.start.from.clone(),
        },
        lead,
        splits,
        finish: finish_pt,
        finish_road,
        ins,
        towns,
        dir,
        version: c.same_as.first().cloned().unwrap_or(c.version),
        scene: scene_id(scene),
        start_line: c.start.line,
        split_lines,
        finish_line: finish.line,
        box_at: (c.box_at, c.box_yaw),
        board: c.board.map(|b| b.0),
        posts: [posts(&c.start, "start")?, posts(finish, "finish")?],
        hints: c.cones,
        off_route: c.off_route.unwrap_or(OFF_ROUTE),
        finish_either_way: c.finish_either_way,
        split_shown: c.checkpoints.iter().map(|cp| cp.visible).collect(),
    })
}
