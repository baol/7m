//! The coast road's timed run on `tusa-cefalu`: from the restaurant on the Lampare (the
//! fishing beach below the castle at Castel di Tusa), up the village's streets to the
//! SS113, west along it to Cefalù and through the town to its finish line, with splits
//! at named places on the way (plain data, no Bevy; timed by `courses::Run`, kept by
//! `road_records`).
//!
//! The start stands off the route: its box, its line and the streets climbed from there
//! to the route are one block of plain data (`RESTAURANT_START`). It is partly given by
//! coordinates measured on the bake of 21 December 2026: the box's middle and a point
//! of the line, taken to the first street's centre line when the scene loads. The
//! streets are named by their OpenStreetMap ways and joined into one path then (`Lead`).
//! The finish stands off the route in the same way (`CEFALU_FINISH`): a point of its line,
//! measured on that bake, and the ways in to it from the route (`WayIn`, `InPath`), any of
//! which the run may take; the course is measured along the first. In the towns it passes
//! through (`TOWNS`) any street will do.
//!
//! Every other point of the course is named and found in the scene when it loads, never
//! written down as coordinates of the road: a place of the scene by its name, a
//! structure of the scene by its name, the mouth of a side road by its name, a level
//! crossing of the scene near a named map feature, or a named map feature's position
//! (OpenStreetMap, as in `data/tusa-cefalu/`: the same map the scene was baked from),
//! each taken to the nearest point of the route (road 0) and so to its chainage. A rebake
//! that moves the road, a place or a junction moves the point with it. A split that ends
//! up past the finish (or too near it or the start), past the fork where the first way in
//! leaves the route, or in a town is left out and said so (`Resolved::dropped`).
//!
//! What the course is (its points' names and chainages and the route between start and
//! finish) gives its version (`Resolved::version`): records keep it, and times are
//! compared only within one version (`road_records`).
//!
//! The splits were chosen for even spacing, about every 1.5 to 3 km, from the named
//! places along the road (the owner's list: the tonnara, the campsite, the tower,
//! Milianni, the Castelbuono junction, the level crossings by name, the holiday
//! village, the contrade, Rais Gerbi, the beaches); places that crowd one another were
//! dropped, and the choice is listed in `docs/manual.md`. The level crossings carry no
//! name in the data: each is called after the named place beside it.

use m7_scene::format::{RoadKind, Scene};
use m7_scene::SceneTerrain;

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

/// How a course point is found in the scene.
#[derive(Clone, Copy, Debug)]
pub enum Find {
    /// A place of the scene (`Scene::places`) by its exact name: its station.
    Place(&'static str),
    /// A structure of the scene (`Scene::structures`) by its name: the route's point
    /// nearest its middle.
    Structure(&'static str),
    /// Where a side road of this name meets the route (its end nearest the route).
    SideRoad(&'static str),
    /// The scene's level crossing on the route nearest this map point (lat, lon), within
    /// `XING_NEAR`.
    LevelCrossing(f64, f64),
    /// A map feature's position (lat, lon): the route's point nearest it, within
    /// `MAP_NEAR`.
    Map(f64, f64),
}

/// A named point of the course: what is shown, how it is found, where the name comes
/// from.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub name: &'static str,
    pub find: Find,
    pub from: &'static str,
}

/// A start off the route: its box, its line across the street that leaves the box, the
/// streets driven from the line to the route, and the gates' posts. Plain data, all of
/// the start in one place (it moves into a challenge's own file as it is).
#[derive(Clone, Copy, Debug)]
pub struct LeadStart {
    /// The start's name (the readout, `--at`, the records) and where it comes from.
    pub name: &'static str,
    pub from: &'static str,
    /// The start box's middle, local (x, z) [m]; the box turned to face the line's middle,
    /// `BOX_SIDE` square.
    pub box_mid: [f64; 2],
    /// The start line: across the first of `ways` where its centre line comes nearest
    /// this point, local (x, z) [m] (so a piece joined at the street's start, which moves
    /// its stations, does not move the line).
    pub line_at: [f64; 2],
    /// The line reaches this far past the street's formation on either side [m].
    pub line_past: f64,
    /// The streets driven from the line to the route, in order: each a scene road found
    /// by one of its OpenStreetMap ways, the first the line's (`Lead`).
    pub ways: &'static [u64],
}

/// Every gate's posts (start and finish): their half side [m]. (Estimate: a light
/// banner's gantry stands on 100 to 150 mm square steel posts; 120 mm here.)
pub const POST_HALF: f64 = 0.06;
/// How far beyond the asphalt and its verge a gate post's middle stands [m]. (A choice:
/// on the pavement just behind the kerb's face, or just past the verge where there is no
/// pavement: the post's half side and 0.24 m clear of the asphalt's edge and its verge.)
pub const POST_OUT: f64 = 0.3;

/// The start: the restaurant on the Lampare beach, the climb up Via Cesare Battisti, the
/// service street and Via Turrisi to the SS113.
pub const RESTAURANT_START: LeadStart = LeadStart {
    name: "Lampare",
    from: "the restaurant on the beach \"Lampare\" (OpenStreetMap way 391590559): its forecourt",
    // (Measured on the bake of 21 December 2026: on the plain asphalt forecourt east of
    // the restaurant, about 14 m by 29 m, which no street's ribbon
    // covers; the 6 m square keeps 0.5 m or more off the loop's formation. The scene's
    // frame is its level-5 cell's, so a rebake keeps the point.)
    box_mid: [-68626.4, -36571.0],
    // (Measured likewise, at the loop's station 74 on that bake: where the loop, turned
    // inland off the forecourt, runs between two houses, the one between the loop's two
    // legs on its left and one on its right, so the line spans the way out of the
    // forecourt from wall to wall and no car gets round its ends
    // (`road_course_tests::the_line_spans_the_way_out_of_the_box`). The box's middle is
    // 15.1 m before it, its far side 12.1 m, as the Scrub Loop's box ends 12 m before its
    // line: a standing start rolling over the line a few metres after setting off. The
    // car's home, `--at lampare` and the scene's own start are the box's middle.)
    line_at: [-68625.6, -36556.1],
    // (A choice: the line reaches 2 m past the street's verges on either side, into the
    // houses' walls there.)
    line_past: 2.0,
    ways: &[
        // Via Cesare Battisti's one-way loop by the beach, driven the way it runs.
        221362638,
        // Via Cesare Battisti, up from the loop's head to the junction under the railway.
        391662091,
        // The service street west, to where Via Turrisi's upper piece leaves it.
        1088506693, // Via Turrisi's upper piece, one-way the way it is climbed.
        1088506696,
        // Via Turrisi, one-way down to the SS113 (the street this scene's baker builds to
        // the road's edge).
        199397414,
    ],
};

/// A finish off the route: its line across a street in town, and the ways in to it from
/// the route. Plain data, all of the finish in one place (it moves into a challenge's own
/// file as it is, as `LeadStart`).
#[derive(Clone, Copy, Debug)]
pub struct TownFinish {
    /// The finish's name (the readout, the records) and where it comes from.
    pub name: &'static str,
    pub from: &'static str,
    /// The line: across the street of OpenStreetMap way `line_way` where its centre line
    /// comes nearest this point, local (x, z) [m]; it counts crossed either way.
    pub line_at: [f64; 2],
    pub line_way: u64,
    /// The line reaches this far past the street's formation on either side [m].
    pub line_past: f64,
    /// The ways in from the route, the course's own first: the run is measured along it
    /// and the route's hint cones point along it; the others are driven too, never off
    /// the course (`Resolved::locate`), and no cones close them.
    pub ways: &'static [WayIn],
}

/// A way from the route to the finish line: the streets driven, in order, each a scene
/// road found by one of its OpenStreetMap ways, the first leaving the route; from the
/// last, straight on to the line's middle.
#[derive(Clone, Copy, Debug)]
pub struct WayIn {
    pub name: &'static str,
    pub ways: &'static [u64],
}

/// The finish: Via Vittorio Emanuele in Cefalù, by the club on the shore; in by the main
/// road (Via Gibilmanna, Viale Mazzini, Piazza Garibaldi) or by Via Giovanni Meli and
/// the old town's streets.
pub const CEFALU_FINISH: TownFinish = TownFinish {
    name: "Cefalù",
    from: "the street \"Via Vittorio Emanuele\" in Cefalù (OpenStreetMap way 1419142552), by the club on the shore",
    // (Measured on the bake of 21 December 2026, the owner's pin: 45 m along the street
    // from Piazza Garibaldi's corner, the houses close on either side. The scene's
    // frame is its level-5 cell's, so a rebake keeps the point.)
    line_at: [-88864.1, -39856.9],
    line_way: 1419142552,
    // (A choice, as the start's: 2 m past the verges, into the houses' walls.)
    line_past: 2.0,
    ways: &[
        WayIn {
            name: "the main road",
            ways: &[
                // Off the SS113 by the one-way link to Via Gibilmanna, then down it.
                71745244, 955364337, 955364338, 526488164,
                // The one-way street to Viale Mazzini, and Viale Mazzini.
                526488118, 526488114, 1558320500, 1558320499,
                // Piazza A. Diaz and Piazza Garibaldi, one-way, the way they run.
                1421801118, 1421809447,
                // Via Vittorio Emanuele, one-way north, to the line.
                1419142552,
            ],
        },
        WayIn {
            name: "Via Giovanni Meli",
            ways: &[
                // Off the SS113 down Via Giovanni Meli, one-way at its mouth.
                71745197, 1329645148, 411090706,
                // Via Prof. Domenico Portera, Via Giudecca, Via Candeloro.
                246908949, 294867371, 71747859,
                // Via Veterani and Via Vittorio Emanuele, one-way, the way they run, to
                // the corner 17 m north of the line (then against the last street's way,
                // as the map draws it: one-way north).
                71747846, 24787811,
            ],
        },
    ],
};

/// Where a town's stretch of the course begins or ends (`Town`).
#[derive(Clone, Copy, Debug)]
pub enum Bound {
    /// The start (its box and everything before the line).
    Start,
    /// Where the first way in to the finish leaves the route (`Resolved::fork`).
    Fork,
    /// The finish line.
    Finish,
    /// This far along the course past the route's point nearest the scene's place of
    /// this name [m].
    PastPlace(&'static str, f64),
}

/// A town the run passes through: a stretch of the course where the driver may take any
/// of the town's streets. Anywhere within `reach` of the course's centre line (the
/// route, the climb, the ways in) between `from` and `to`, the car is not off the route;
/// no split stands in it, and no hint cones close a street that stays in it (a side road
/// with both ends in the town). Plain data, as the start and the finish.
#[derive(Clone, Copy, Debug)]
pub struct Town {
    pub name: &'static str,
    pub from: Bound,
    pub to: Bound,
    pub reach: f64,
}

/// The towns: Castel di Tusa from the start to where the route leaves the village,
/// Cefalù from the fork at Via Giovanni Meli to the finish.
pub const TOWNS: &[Town] = &[
    Town {
        name: "Castel di Tusa",
        from: Bound::Start,
        // (Measured on the bake of 21 December 2026: buildings within 200 m of the route,
        // counted per 100 m of it, fall from 10 to 20 a stretch to 2 or fewer 800 m west
        // of the route's point nearest the village's place, station 26543: its houses
        // end there.)
        to: Bound::PastPlace("Castel di Tusa", 800.0),
        reach: TOWN_REACH,
    },
    Town {
        name: "Cefalù",
        from: Bound::Fork,
        to: Bound::Finish,
        reach: TOWN_REACH,
    },
];

/// A town's streets lie within this of the course's centre line [m] (a choice: the
/// village's streets climb some 300 m inland of the SS113 at Castel di Tusa, and Cefalù's
/// old town lies between the two ways in, at most 300 m from either).
pub const TOWN_REACH: f64 = 400.0;

/// The splits, in the order they are met from the start (the order is checked when the
/// course is resolved).
pub const SPLITS: &[Mark] = &[
    Mark {
        name: "Camping Lo Scoglio",
        find: Find::Place("Camping Lo Scoglio"),
        from: "scene: the place \"Camping Lo Scoglio\" (digitised landmark)",
    },
    Mark {
        name: "Galleria Tonnara",
        find: Find::Structure("Galleria Tonnara"),
        from: "scene: the tunnel \"Galleria Tonnara\" on the motorway's slip road (OpenStreetMap way 60168013)",
    },
    Mark {
        name: "Milianni",
        find: Find::Place("Milianni"),
        from: "scene: the hamlet place \"Milianni\" (OpenStreetMap node 2700604323)",
    },
    Mark {
        name: "Ponte Pollina",
        find: Find::Structure("Ponte Pollina"),
        from: "scene: the bridge \"Ponte Pollina\" on the route",
    },
    Mark {
        name: "Spiaggia Rais Gerbi",
        find: Find::Map(38.0255688, 14.1526599),
        from: "map: the beach \"Spiaggia Rais Gerbi\" (OpenStreetMap way 217284335), its centre",
    },
    Mark {
        name: "Passaggio a livello Santa Maria",
        find: Find::LevelCrossing(38.0170396, 14.1270980),
        from: "scene: the level crossing on the route by the beach \"Spiaggia di Santa Maria\" (OpenStreetMap way 217284338)",
    },
    Mark {
        name: "Bivio Castelbuono",
        find: Find::SideRoad("Strada statale di Castelbuono"),
        from: "scene: where the side road \"Strada statale di Castelbuono\" meets the route (a level crossing is beside it)",
    },
    Mark {
        name: "Passaggio a livello Sant'Ambrogio",
        find: Find::LevelCrossing(38.0186529, 14.0867733),
        from: "scene: the level crossing on the route below the village \"Sant'Ambrogio\" (OpenStreetMap node 5660967114)",
    },
    Mark {
        name: "Fiume Carbone",
        find: Find::Map(38.0208954, 14.0587771),
        from: "map: the street \"Via Fiume Carbone\" (OpenStreetMap way 135903615), its end at the SS113",
    },
    Mark {
        name: "Contrada San Cosimo",
        find: Find::Place("Contrada San Cosimo"),
        from: "scene: the hamlet place \"Contrada San Cosimo\" (OpenStreetMap node 13041093535)",
    },
];

/// A map feature farther from the route than this is not on the course [m] (a choice:
/// the beaches here lie up to about 300 m below the road).
pub const MAP_NEAR: f64 = 700.0;
/// A level crossing farther than this from its named map feature is not the one [m] (a
/// choice: Sant'Ambrogio's crossing lies about 550 m below the village's map point).
pub const XING_NEAR: f64 = 800.0;
/// A side road's end farther than this from the route does not meet it [m] (a choice:
/// the mapped end of a junction lies on the route's centre line or within a lane or two
/// of it).
pub const MOUTH_NEAR: f64 = 30.0;
/// A split nearer than this to the start, the finish or the split before it is left out
/// [m] (a choice: a split every 1.5 to 3 km is the aim; this only guards a moved finish).
pub const MIN_GAP: f64 = 1000.0;
/// Each line reaches this far past the asphalt, its verge and pavement on either side
/// [m] (a choice: a car run wide onto the shoulder still crosses it; a parallel street is
/// farther out, and a run that misses a line has left the route).
pub const LINE_PAST: f64 = 8.0;
/// The start box's side [m] (as the lot's challenges': 6 m by 6 m).
pub const BOX_SIDE: f64 = 6.0;
/// The START board stands at least this far beyond the start box's side, level with its
/// far side, on the right-hand side for the run's way, else on the left [m] (a choice),
/// moved out by up to `BOARD_SEARCH` until it is off every road and `BOARD_CLEAR` from
/// every building and wall (`board_spot`).
pub const BOARD_OUT: f64 = 1.0;
pub const BOARD_SEARCH: f64 = 6.0;
/// ... its foot's distance from a building's or a wall's line [m] (a choice: half the
/// board's 2.5 m width and a little).
pub const BOARD_CLEAR: f64 = 1.5;
/// A gate's post is moved out by up to this in 0.5 m steps when its spot lies on another
/// road (a side road's mouth) [m] (a choice).
pub const POST_SEARCH: f64 = 6.0;
/// A gate post's face against a house: this far off the asphalt and off the wall [m] (a
/// choice).
pub const POST_GAP: f64 = 0.05;
/// The car is on the route while within this distance of the course's centre line [m]
/// (a choice: the road's width, its verges and a lay-by or a forecourt beside it);
/// farther, the readout says it is off the route (the run goes on).
pub const OFF_ROUTE: f64 = 60.0;
/// Before a start the HUD shows the run's panel only this near the start box [m] (a
/// choice: the box and a few car lengths around it, as the loop's panel shows on the
/// loop's own ground).
pub const SHOW_NEAR: f64 = 40.0;

/// Route hints: a side road's end within this of the route's formation edge meets the
/// route [m] (a choice: a junction's mapped end lies on the route's centre line or in its
/// mouth, a lane or two off).
pub const MOUTH_MEET: f64 = 12.0;
/// ... and within this height of the route there (else it passes over or under it) [m] (a
/// choice: a junction's mouth is graded to the road; an overpass clears it by 5 m).
pub const MOUTH_LEVEL: f64 = 3.0;
/// The row of cones across a side road stands where its centre line is this far beyond
/// the route's formation edge [m] (a choice: past the mouth's flare, clear of a car on
/// the route running wide onto the verge).
pub const MOUTH_IN: f64 = 4.0;
/// A side road that does not get that far from the route within this length of its end
/// runs beside the route (a lay-by, a frontage lane): no row [m] (a choice).
pub const MOUTH_WALK: f64 = 80.0;
/// Cone centres across a side road are at most this far apart [m] (a choice: 1.6 m less
/// a cone's 0.34 m base leaves a gap narrower than any car), the outer ones
/// `CONE_EDGE` inside the edges of its formation (asphalt, verges, pavements).
pub const CONE_GAP: f64 = 1.6;
pub const CONE_EDGE: f64 = 0.3;
/// A cone nearer than this to one already placed is left out (a side road mapped as two
/// ribbons over each other, a chain of short ones) [m] (a choice: half the gap).
pub const CONE_APART: f64 = 0.8;

/// A side road meeting the route on the course, and the row of cones across it (the
/// route hint shown while a run's clock is going).
#[derive(Clone, Debug, PartialEq)]
pub struct Mouth {
    /// The side road (index in the scene's roads) and its name.
    pub road: usize,
    pub name: String,
    /// Where it meets the route: from the start along the route [m].
    pub m: f64,
    /// The cones' spots (x, z).
    pub cones: Vec<[f64; 2]>,
}

/// A course point found in the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    /// Station on the route [m] (the start's and the finish's: on their own streets,
    /// `Lead::roads`, `Resolved::finish_road`).
    pub s: f64,
    /// From the start along the route [m].
    pub m: f64,
    pub from: &'static str,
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
    pub towns: Vec<(&'static str, [f64; 2], f64)>,
    /// Splits left out: name and why.
    pub dropped: Vec<(String, String)>,
    /// The side roads meeting the route between the start and the finish, with their
    /// rows of cones (`mouths`), and how many ends near the route got none because the
    /// road runs beside the route there.
    pub mouths: Vec<Mouth>,
    pub beside: usize,
    /// +1 when the run goes the way the station grows, -1 when against it.
    pub dir: f64,
    /// The course's version: its points and the route between start and finish
    /// (`version_of`).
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
    pub fn town_at(&self, t: &SceneTerrain, p: [f64; 2]) -> Option<&'static str> {
        let (_, d, m) = self.nearest(t, p)?;
        self.towns
            .iter()
            .find(|(_, r, reach)| d <= *reach && (r[0]..=r[1]).contains(&m))
            .map(|(n, _, _)| *n)
    }

    /// Where the first way in to the finish leaves the route, along the course [m]: no
    /// split past it.
    #[cfg(test)]
    pub fn fork(&self) -> f64 {
        fork_of(&self.lead, self.dir, &self.ins)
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
fn roads_of(scene: &Scene, ids: &[u64]) -> Result<Vec<usize>, String> {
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

/// Streets driven in order (`Lead`, `WayIn`): the first from its station `entry`, each
/// to where it comes nearest the next (on a one-way street only the way it runs), the
/// last to where `end` (the distance of a point to where the streets lead) is least.
/// Returns each street's road and its stations where it is entered and left, and the
/// path along their centre lines (x, z).
type Legs = (Vec<(usize, f64, f64)>, Vec<[f64; 2]>);
fn drive_streets(
    scene: &Scene,
    t: &SceneTerrain,
    roads: &[usize],
    mut entry: f64,
    end: &dyn Fn([f64; 2]) -> Option<f64>,
) -> Result<Legs, String> {
    let mut legs = Vec::new();
    let mut path: Vec<[f64; 2]> = Vec::new();
    for (k, &ri) in roads.iter().enumerate() {
        let road = &scene.roads[ri];
        let ss = &road.samples;
        let open = |q: &&m7_scene::format::RoadSample| !road.oneway || q.s >= entry - 0.5;
        // Where the street is left: nearest the next street, or the end for the last.
        let exit = if let Some(&next) = roads.get(k + 1) {
            let other = &scene.roads[next].samples;
            ss.iter()
                .filter(open)
                .map(|q| {
                    let d = other
                        .iter()
                        .map(|o| (o.p[0] - q.p[0]).hypot(o.p[1] - q.p[1]))
                        .fold(f64::MAX, f64::min);
                    (q.s, d)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
        } else {
            ss.iter()
                .filter(open)
                .filter_map(|q| end(q.p).map(|d| (q.s, d)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        };
        let Some((exit, _)) = exit else {
            return Err(format!("{} leads nowhere", road.name));
        };
        legs.push((ri, entry, exit));
        let n = ((exit - entry).abs().ceil() as usize).max(1);
        for i in 0..=n {
            let (p, _, _) = t.road_point(ri, entry + (exit - entry) * i as f64 / n as f64, 0.0);
            path.push(p);
        }
        if let Some(&next) = roads.get(k + 1) {
            let p = *path.last().unwrap();
            entry = t
                .nearest_on(next, p[0], p[1])
                .map(|(s, _, _)| s)
                .ok_or("no next street")?;
        }
    }
    Ok((legs, path))
}

/// A path's length [m].
fn path_length(pts: &[[f64; 2]]) -> f64 {
    pts.windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// The point of a path nearest `p`: its distance along the path from its first point
/// [m] and from `p` [m].
fn nearest_on_path(path: &[[f64; 2]], p: [f64; 2]) -> Option<(f64, f64)> {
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

/// Where the first of the ways in leaves the route, along the course [m]
/// (`Resolved::fork`).
fn fork_of(lead: &Lead, dir: f64, ins: &[InPath]) -> f64 {
    ins.iter()
        .map(|w| lead.len + (w.leave - lead.join) * dir)
        .fold(f64::MAX, f64::min)
}

/// The course's first street passes within this of its line's middle [m], or the scene file
/// is another version's. (A choice: well over a street's width, well under a scene's size.)
const LINE_NEAR: f64 = 50.0;

/// The lead of a start in the scene (`Lead`).
pub fn lead(scene: &Scene, t: &SceneTerrain, ls: &LeadStart) -> Result<Lead, String> {
    let roads = roads_of(scene, ls.ways)?;
    let (line_s, _, _) = t
        .nearest_on(roads[0], ls.line_at[0], ls.line_at[1])
        .ok_or("the line's street has no centre line")?;
    // (a scene file from before the scenes lay in their bricks' metres holds its streets some
    // 80 km from the points written here)
    let (q, _, _) = t.road_point(roads[0], line_s, 0.0);
    let off = (q[0] - ls.line_at[0]).hypot(q[1] - ls.line_at[1]);
    if off > LINE_NEAR {
        return Err(format!("its street is {off:.0} m from the line: this scene file is not the one this version of the game was made for (scripts/fetch-scenes.sh fetches the one listed in packaging/scenes.txt; a packaged game brings its own)"));
    }
    let to_route = |p: [f64; 2]| t.nearest_on(0, p[0], p[1]).map(|(_, d, _)| d.abs());
    let (legs, streets) = drive_streets(scene, t, &roads, line_s, &to_route)?;
    let dir = if legs[0].2 < legs[0].1 { -1.0 } else { 1.0 };
    let mut path = vec![ls.box_mid];
    path.extend(streets);
    let end = *path.last().unwrap();
    let (join, _, _) = t
        .nearest_on(0, end[0], end[1])
        .ok_or("not near the route")?;
    let (q, _, _) = t.road_point(0, join, 0.0);
    path.push(q);
    // (The path's second point is the line's.)
    let at_line = path_length(&path[..2]);
    let len = path_length(&path) - at_line;
    Ok(Lead {
        roads,
        dir,
        path,
        at_line,
        line_s,
        legs,
        len,
        join,
    })
}

/// A way from the route to the finish line, as found in the scene (`WayIn`'s streets
/// driven by `drive_streets`): from the route's centre line where its first street
/// leaves it to the line's middle.
#[derive(Clone, Debug, PartialEq)]
pub struct InPath {
    pub name: &'static str,
    /// The scene roads, in order, and each as driven (`Lead::legs`).
    pub roads: Vec<usize>,
    pub legs: Vec<(usize, f64, f64)>,
    /// The route's station where the way leaves it, and the path from there to the
    /// line's middle (x, z) and its length [m].
    pub leave: f64,
    pub path: Vec<[f64; 2]>,
    pub len: f64,
}

/// A way in to the finish (`TownFinish::ways`) in the scene.
pub fn way_in(
    scene: &Scene,
    t: &SceneTerrain,
    w: &WayIn,
    line: [f64; 2],
) -> Result<InPath, String> {
    let roads = roads_of(scene, w.ways)?;
    // The first street from where it comes nearest the route.
    let (entry, at) = scene.roads[roads[0]]
        .samples
        .iter()
        .filter_map(|q| {
            t.nearest_on(0, q.p[0], q.p[1])
                .map(|(s, d, _)| ((q.s, s), d.abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
        .ok_or("does not meet the route")?;
    let to_line = |p: [f64; 2]| Some((p[0] - line[0]).hypot(p[1] - line[1]));
    let (legs, streets) = drive_streets(scene, t, &roads, entry, &to_line)?;
    let (q, _, _) = t.road_point(0, at, 0.0);
    let mut path = vec![q];
    path.extend(streets);
    // (The last street's points within a metre of the line's middle, or just past it,
    // give way to the middle itself.)
    while path.len() > 1 && {
        let e = path[path.len() - 1];
        (e[0] - line[0]).hypot(e[1] - line[1]) < 1.0
    } {
        path.pop();
    }
    path.push(line);
    let len = path_length(&path);
    Ok(InPath {
        name: w.name,
        roads,
        legs,
        leave: at,
        path,
        len,
    })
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

/// The course's version: the scene's name, each point's name and station to the metre,
/// the paths of the lead and of the ways in to the finish (to 0.1 m), the towns'
/// stretches and reaches (to the metre) and the route between the lead's join and where
/// the course's way in leaves it (its centre line and height to 0.1 m).
pub fn version_of(
    scene: &Scene,
    start: &Point,
    lead: &Lead,
    splits: &[Point],
    finish: &Point,
    ins: &[InPath],
    towns: &[(&str, [f64; 2], f64)],
) -> String {
    let mut h = Fnv::default();
    h.str(&scene.name);
    for (n, m, reach) in towns {
        h.str(n);
        // (An open end as a large figure.)
        h.metres(m[0].max(-1e7), 1.0);
        h.metres(m[1].min(1e7), 1.0);
        h.metres(*reach, 1.0);
    }
    for p in std::iter::once(start).chain(splits).chain([finish]) {
        h.str(&p.name);
        h.metres(p.s, 1.0);
    }
    for q in lead.path.iter().chain(ins.iter().flat_map(|w| &w.path)) {
        h.metres(q[0], 0.1);
        h.metres(q[1], 0.1);
    }
    let turn = ins.first().map_or(lead.join, |w| w.leave);
    let (lo, hi) = (lead.join.min(turn), lead.join.max(turn));
    for smp in scene.roads[0]
        .samples
        .iter()
        .filter(|q| q.s >= lo && q.s <= hi)
    {
        h.metres(smp.p[0], 0.1);
        h.metres(smp.p[1], 0.1);
        h.metres(smp.y, 0.1);
    }
    h.hex()
}

/// Station on the route of a mark, if found: (station, how far off the route the thing
/// itself is [m]).
pub fn find(scene: &Scene, t: &SceneTerrain, f: Find) -> Result<f64, String> {
    let frame = m7_scene::world::georef(scene);
    let on_route = |p: [f64; 2]| t.nearest_on(0, p[0], p[1]).map(|(s, d, _)| (s, d.abs()));
    match f {
        Find::Place(name) => scene
            .places
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.s)
            .ok_or_else(|| format!("no place \"{name}\" in the scene")),
        Find::Structure(name) => {
            let st = scene
                .structures
                .iter()
                .find(|st| st.name == name)
                .ok_or_else(|| format!("no structure \"{name}\" in the scene"))?;
            let mid = 0.5 * (st.s[0] + st.s[1]);
            if st.road == 0 {
                return Ok(mid);
            }
            let (p, _, _) = t.road_point(st.road as usize, mid, 0.0);
            match on_route(p) {
                Some((s, d)) if d <= MAP_NEAR => Ok(s),
                _ => Err(format!("\"{name}\" lies too far from the route")),
            }
        }
        Find::SideRoad(name) => scene
            .roads
            .iter()
            .filter(|r| r.kind != RoadKind::Main && r.name == name)
            .flat_map(|r| [r.samples.first(), r.samples.last()])
            .flatten()
            .filter_map(|smp| on_route(smp.p))
            .filter(|&(_, d)| d <= MOUTH_NEAR)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| s)
            .ok_or_else(|| format!("no road \"{name}\" meets the route")),
        Find::LevelCrossing(lat, lon) => {
            let q = frame.latlon_to_local(lat, lon);
            t.crossings()
                .iter()
                .filter(|c| c.road == 0)
                .map(|c| (c, (c.centre[0] - q[0]).hypot(c.centre[1] - q[1])))
                .filter(|&(_, d)| d <= XING_NEAR)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .and_then(|(c, _)| on_route(c.centre))
                .map(|(s, _)| s)
                .ok_or_else(|| "no level crossing on the route near it".to_string())
        }
        Find::Map(lat, lon) => match on_route(frame.latlon_to_local(lat, lon)) {
            Some((s, d)) if d <= MAP_NEAR => Ok(s),
            Some((_, d)) => Err(format!("{d:.0} m from the route")),
            None => Err("not near the route".into()),
        },
    }
}

/// Finds the course in a scene. `Err` when the scene is not the course's, or its start or
/// finish cannot be found.
pub fn resolve(scene: &Scene, t: &SceneTerrain) -> Result<Resolved, String> {
    if scene.name != SCENE_KEY {
        return Err(format!(
            "the timed run is on {SCENE_KEY}, not {}",
            scene.name
        ));
    }
    let ls = &RESTAURANT_START;
    let lead = lead(scene, t, ls).map_err(|e| format!("start {}: {e}", ls.name))?;
    let s0 = lead.join;
    let tf = &CEFALU_FINISH;
    let at_finish = |e: String| format!("finish {}: {e}", tf.name);
    let finish_road = roads_of(scene, &[tf.line_way]).map_err(at_finish)?[0];
    let (line_s, _, _) = t
        .nearest_on(finish_road, tf.line_at[0], tf.line_at[1])
        .ok_or_else(|| at_finish("the line's street has no centre line".into()))?;
    let (line_mid, _, _) = t.road_point(finish_road, line_s, 0.0);
    let ins: Vec<InPath> = tf
        .ways
        .iter()
        .map(|w| way_in(scene, t, w, line_mid).map_err(|e| at_finish(format!("{}: {e}", w.name))))
        .collect::<Result<_, _>>()?;
    let s1 = ins[0].leave;
    let dir = if s1 < s0 { -1.0 } else { 1.0 };
    let point = |m: &Mark, s: f64| Point {
        name: m.name.to_string(),
        s,
        m: lead.len + (s - s0) * dir,
        from: m.from,
    };
    let start = Point {
        name: ls.name.to_string(),
        s: lead.line_s,
        m: 0.0,
        from: ls.from,
    };
    let finish = Point {
        name: tf.name.to_string(),
        s: line_s,
        m: lead.len + (s1 - s0) * dir + ins[0].len,
        from: tf.from,
    };
    // (No split past where a way in leaves the route: a run by another way never
    // crosses it.)
    let fork = fork_of(&lead, dir, &ins);
    let towns: Vec<(&'static str, [f64; 2], f64)> = TOWNS
        .iter()
        .map(|tw| {
            let at = |b: Bound| -> Result<f64, String> {
                Ok(match b {
                    Bound::Start => f64::NEG_INFINITY,
                    Bound::Fork => fork,
                    Bound::Finish => f64::INFINITY,
                    Bound::PastPlace(name, past) => {
                        lead.len + (find(scene, t, Find::Place(name))? - s0) * dir + past
                    }
                })
            };
            let town = |e: String| format!("town {}: {e}", tw.name);
            Ok((
                tw.name,
                [at(tw.from).map_err(town)?, at(tw.to).map_err(town)?],
                tw.reach,
            ))
        })
        .collect::<Result<_, String>>()?;
    let mut splits: Vec<Point> = Vec::new();
    let mut dropped = Vec::new();
    for m in SPLITS {
        match find(scene, t, m.find) {
            Err(e) => dropped.push((m.name.to_string(), e)),
            Ok(s) => {
                let p = point(m, s);
                let before = splits.last().map_or(0.0, |q| q.m);
                if p.m < before + MIN_GAP {
                    dropped.push((
                        m.name.to_string(),
                        format!(
                            "{:.2} km from the start, too near the point before it",
                            p.m / 1000.0
                        ),
                    ));
                } else if p.m > finish.m - MIN_GAP {
                    dropped.push((
                        m.name.to_string(),
                        format!(
                            "{:.2} km from the start, past or too near the finish ({:.2} km)",
                            p.m / 1000.0,
                            finish.m / 1000.0
                        ),
                    ));
                } else if let Some((n, _, _)) =
                    towns.iter().find(|(_, r, _)| (r[0]..=r[1]).contains(&p.m))
                {
                    dropped.push((
                        m.name.to_string(),
                        format!("{:.2} km from the start, in {n}", p.m / 1000.0),
                    ));
                } else if p.m > fork {
                    dropped.push((
                        m.name.to_string(),
                        format!(
                            "{:.2} km from the start, past the fork to the finish ({:.2} km)",
                            p.m / 1000.0,
                            fork / 1000.0
                        ),
                    ));
                } else {
                    splits.push(p);
                }
            }
        }
    }
    let version = version_of(scene, &start, &lead, &splits, &finish, &ins, &towns);
    // (Hint cones on the route as far as the course's way in leaves it; none across the
    // streets the run drives, the lead's and every way in's.)
    let driven: Vec<usize> = lead
        .roads
        .iter()
        .chain(ins.iter().flat_map(|w| &w.roads))
        .copied()
        .collect();
    let (mut mouths, beside) = mouths(scene, t, s0, dir, (s1 - s0) * dir, &driven);
    for m in &mut mouths {
        m.m += lead.len;
    }
    let mut r = Resolved {
        start,
        lead,
        splits,
        finish,
        finish_road,
        ins,
        towns,
        dropped,
        mouths,
        beside,
        dir,
        version,
        scene: scene_id(scene),
    };
    // (A town's own streets stay open: no row across a side road with both ends in the
    // same town.)
    let town_street = |road: usize| {
        let ss = &scene.roads[road].samples;
        let (a, b) = (ss[0].p, ss[ss.len() - 1].p);
        r.town_at(t, a).is_some() && r.town_at(t, a) == r.town_at(t, b)
    };
    let open: Vec<usize> = r
        .mouths
        .iter()
        .map(|m| m.road)
        .filter(|&k| town_street(k))
        .collect();
    r.mouths.retain(|m| !open.contains(&m.road));
    Ok(r)
}

/// The route's formation half width on the side `d` is on at station `s` [m] (asphalt,
/// verge, kerbed pavement).
fn edge(t: &SceneTerrain, s: f64, d: f64) -> f64 {
    let ss = t.samples(0);
    let smp = &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)];
    let k = (d > 0.0) as usize;
    smp.hw[k] + smp.verge + smp.kerb[k]
}

/// The side roads that meet the route between the start (station `s0`, the run going
/// `dir`) and the finish (`len` along), found from the scene's roads: every end of
/// another road within `MOUTH_MEET` of the route's formation and `MOUTH_LEVEL` of its
/// height. Each gets a row of cones across it where it has left the route by `MOUTH_IN`
/// (a road that does not within `MOUTH_WALK` runs beside the route: counted, no row).
/// A cone within `CONE_APART` of one already placed is left out, and so are the roads
/// in `skip` (the lead's streets, driven by the run itself).
pub fn mouths(
    scene: &Scene,
    t: &SceneTerrain,
    s0: f64,
    dir: f64,
    len: f64,
    skip: &[usize],
) -> (Vec<Mouth>, usize) {
    let mut out: Vec<Mouth> = Vec::new();
    let mut beside = 0;
    for (ri, road) in scene.roads.iter().enumerate().skip(1) {
        if skip.contains(&ri) {
            continue;
        }
        let ss = &road.samples;
        if ss.len() < 2 {
            continue;
        }
        for from_end in [false, true] {
            let at = |k: usize| {
                if from_end {
                    &ss[ss.len() - 1 - k]
                } else {
                    &ss[k]
                }
            };
            let e = at(0);
            let Some((s, d, _)) = t.nearest_on(0, e.p[0], e.p[1]) else {
                continue;
            };
            let m = (s - s0) * dir;
            if !(0.0..=len).contains(&m)
                || d.abs() > edge(t, s, d) + MOUTH_MEET
                || (e.y - t.design_y(0, s, d.clamp(-edge(t, s, -1.0), edge(t, s, 1.0)))).abs()
                    > MOUTH_LEVEL
            {
                continue;
            }
            // Along the side road until it has left the route.
            let mut row = None;
            for k in 0..ss.len() {
                let q = at(k);
                if (q.s - e.s).abs() > MOUTH_WALK {
                    break;
                }
                let Some((sq, dq, _)) = t.nearest_on(0, q.p[0], q.p[1]) else {
                    break;
                };
                // (Nearest another stretch of the route: the side road has left this one.
                // The margin over `MOUTH_WALK` is for a side road at a slant, a choice.)
                if (sq - s).abs() > MOUTH_WALK + 20.0 {
                    break;
                }
                if dq.abs() >= edge(t, sq, dq) + MOUTH_IN {
                    row = Some(q);
                    break;
                }
            }
            let Some(q) = row else {
                beside += 1;
                continue;
            };
            // Across the side road's formation at that sample.
            // (Its verges and pavements too: a car could go round a row on them.)
            let (l, r) = (
                -(q.hw[0] + q.verge + q.kerb[0]) + CONE_EDGE,
                q.hw[1] + q.verge + q.kerb[1] - CONE_EDGE,
            );
            let n = (((r - l) / CONE_GAP).ceil().max(1.0)) as usize;
            let cones: Vec<[f64; 2]> = (0..=n)
                .map(|i| l + (r - l) * i as f64 / n as f64)
                .map(|w| [q.p[0] + q.n[0] * w, q.p[1] + q.n[1] * w])
                // (None on the route's own formation.)
                .filter(|c| {
                    t.nearest_on(0, c[0], c[1])
                        .is_none_or(|(sc, dc, _)| dc.abs() > edge(t, sc, dc))
                })
                // (None on a street the run drives: a row across a side road meeting
                // one of them stops at its edge.)
                .filter(|c| {
                    skip.iter().all(|&k| {
                        let len = t.samples(k).last().map_or(0.0, |q| q.s);
                        t.nearest_on(k, c[0], c[1]).is_none_or(|(sk, dk, _)| {
                            let q = sample_on(t, k, sk);
                            sk < 0.5
                                || sk > len - 0.5
                                || dk.abs() > q.hw[(dk > 0.0) as usize] + q.verge
                        })
                    })
                })
                .filter(|c| {
                    !out.iter()
                        .flat_map(|o| &o.cones)
                        .any(|o| (o[0] - c[0]).hypot(o[1] - c[1]) < CONE_APART)
                })
                .collect();
            if cones.is_empty() {
                continue;
            }
            out.push(Mouth {
                road: ri,
                name: road.name.clone(),
                m,
                cones,
            });
        }
    }
    out.sort_by(|a, b| a.m.total_cmp(&b.m));
    (out, beside)
}

/// The line across road `road` at station `s`, reaching `past` beyond its formation,
/// oriented for a one-way course run `dir` along the road (the side the run comes from
/// first, `courses::Course::one_way`).
pub fn line(t: &SceneTerrain, road: usize, s: f64, dir: f64, past: f64) -> [[f64; 2]; 2] {
    let smp = sample_on(t, road, s);
    let reach = |i: usize| smp.hw[i] + smp.verge + smp.kerb[i] + past;
    let (p, n) = (smp.p, smp.n);
    let a = [p[0] - n[0] * reach(0), p[1] - n[1] * reach(0)];
    let b = [p[0] + n[0] * reach(1), p[1] + n[1] * reach(1)];
    // A point just before the line (the way the run comes from).
    let (q, _, _) = t.road_point(road, s - dir * 2.0, 0.0);
    let side = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    if side > 0.0 {
        [a, b]
    } else {
        [b, a]
    }
}

/// The run's course for the timer (`courses::Course`): the start line, a line per split
/// and the finish line, one way (the finish either way).
pub fn course(r: &Resolved, t: &SceneTerrain) -> crate::courses::Course {
    use crate::courses::{Course, Lie, Place, Start, Step};
    use crate::test_yard::Check;
    let mut steps = Vec::new();
    let mut stations = vec![r.start.name.clone()];
    for p in &r.splits {
        stations.push(p.name.clone());
        let [a, b] = line(t, 0, p.s, r.dir, LINE_PAST);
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
    let [a, b] = finish_line(t, r);
    steps.push(Step {
        check: Check::Gate { a, b },
        entry: None,
        near: None,
        alt: Some([b, a]),
        alt_near: None,
        station: stations.len() - 1,
    });
    let (hp, yaw, _) = home(t, r);
    let (bc, box_yaw) = box_middle(t, r);
    let h = 0.5 * BOX_SIDE;
    Course {
        place: Place::Coast,
        bounds: [f64::MIN, f64::MAX, f64::MIN, f64::MAX],
        start: Start::Line(start_line(t, r)),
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

/// The finish line (`line`): across its street at the finish's station, oriented for a
/// run by the course's own way in.
pub fn finish_line(t: &SceneTerrain, r: &Resolved) -> [[f64; 2]; 2] {
    let leg = r.ins[0].legs.last().expect("a way in has a street");
    let dir = if leg.0 == r.finish_road && leg.2 < leg.1 {
        -1.0
    } else {
        1.0
    };
    line(t, r.finish_road, r.finish.s, dir, CEFALU_FINISH.line_past)
}

/// The start line (`line`): across the lead's first street at the start's station.
pub fn start_line(t: &SceneTerrain, r: &Resolved) -> [[f64; 2]; 2] {
    line(
        t,
        r.lead.roads[0],
        r.start.s,
        r.lead.dir,
        RESTAURANT_START.line_past,
    )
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

/// The start box's middle (x, z) and its turn (`RESTAURANT_START.box_mid`), facing the
/// start line's middle (a yaw as the road's: `[cos, -sin]` is forward).
pub fn box_middle(t: &SceneTerrain, r: &Resolved) -> ([f64; 2], f64) {
    let m = RESTAURANT_START.box_mid;
    let q = sample_on(t, r.lead.roads[0], r.start.s).p;
    (m, (-(q[1] - m[1])).atan2(q[0] - m[0]))
}

/// The START board's foot (x, z): level with the start box's far side, `BOARD_OUT` or more
/// beyond its side, the right-hand one for the run's way first; `None` when neither side
/// has a clear spot (off every road, `BOARD_CLEAR` from every building and wall).
pub fn board_spot(scene: &Scene, t: &SceneTerrain, r: &Resolved) -> Option<[f64; 2]> {
    let (m, yaw) = box_middle(t, r);
    let (sn, cs) = yaw.sin_cos();
    // Forward and to the right of the run's way (x, z).
    let (f, right) = ([cs, -sn], [sn, cs]);
    let h = 0.5 * BOX_SIDE;
    let clear = |q: [f64; 2]| {
        t.owner_road(q[0], q[1]).is_none()
            && !scene
                .buildings
                .iter()
                .any(|b| near_line(&b.pts, true, q, BOARD_CLEAR))
            && !scene
                .walls
                .iter()
                .filter(|w| w.kind != m7_scene::format::wall::KERB)
                .any(|w| near_line(&w.pts, false, q, BOARD_CLEAR))
    };
    [1.0, -1.0].into_iter().find_map(|side| {
        let mut d = h + BOARD_OUT;
        while d <= h + BOARD_OUT + BOARD_SEARCH {
            let q = [
                m[0] + f[0] * h + right[0] * side * d,
                m[1] + f[1] * h + right[1] * side * d,
            ];
            if clear(q) {
                return Some(q);
            }
            d += 0.5;
        }
        None
    })
}

/// Where a gate's posts stand on road `road` at station `s`: lateral offsets from its
/// centre line [m], left (negative) and right. Each stands `POST_OUT` beyond the asphalt
/// and its verge; where a house stands nearer, against the house on the verge (its face
/// `POST_GAP` off the asphalt and off the wall); else moved out until it is off every
/// other road's formation and clear of the houses.
pub fn post_offsets(scene: &Scene, t: &SceneTerrain, road: usize, s: f64) -> [f64; 2] {
    let smp = sample_on(t, road, s);
    let mut out = [0.0; 2];
    for (k, sign) in [(0usize, -1.0), (1, 1.0)] {
        let at = |d: f64| {
            [
                smp.p[0] + smp.n[0] * sign * d,
                smp.p[1] + smp.n[1] * sign * d,
            ]
        };
        let off_roads = |d: f64| {
            let p = at(d);
            t.owner_road(p[0], p[1]).is_none_or(|o| o == road)
        };
        let off_houses = |d: f64| {
            let p = at(d);
            !scene
                .buildings
                .iter()
                .any(|b| near_line(&b.pts, true, p, POST_HALF + POST_GAP))
        };
        let base = smp.hw[k] + smp.verge + POST_OUT;
        let edge = smp.hw[k] + POST_HALF + POST_GAP;
        // (Out from the base, then in to the asphalt's edge, in steps of 5 cm.)
        let inward = (0..)
            .map(|i| base - 0.05 * i as f64)
            .take_while(|&d| d >= edge - 1e-9);
        let d = if off_houses(base) && off_roads(base) {
            base
        } else if let Some(d) = (!off_houses(base))
            .then(|| inward.into_iter().find(|&d| off_houses(d) && off_roads(d)))
            .flatten()
        {
            d
        } else {
            let mut d = base;
            while d < base + POST_SEARCH && !(off_roads(d) && off_houses(d)) {
                d += 0.5;
            }
            d
        };
        out[k] = sign * d;
    }
    out
}

/// A gate's posts' middles (x, z), left and right (`post_offsets`).
#[cfg(test)]
pub fn gate_ends(scene: &Scene, t: &SceneTerrain, road: usize, s: f64) -> [[f64; 2]; 2] {
    let smp = sample_on(t, road, s);
    post_offsets(scene, t, road, s).map(|d| [smp.p[0] + smp.n[0] * d, smp.p[1] + smp.n[1] * d])
}

/// Whether `q` lies within `clear` of the line through `pts` (`closed`: a footprint, `q`
/// inside it too).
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

/// The start names `--at` knows on this scene (the course's start).
pub fn start_names(scene_key: &str) -> Vec<String> {
    if scene_key == SCENE_KEY {
        vec![RESTAURANT_START.name.to_string()]
    } else {
        Vec::new()
    }
}
