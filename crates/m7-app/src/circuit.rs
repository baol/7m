//! The Scrub Loop: an off-road circuit outside the parking lot's east wall, through a gate
//! in it (plain data, no Bevy). A closed dirt lap of about 1.4 km over rolling land, in
//! the manner of a club motocross or rallycross track: sweeping bends of changing radius,
//! esses, two hairpins, a ford, a banked sandy bowl, a row of whoops, a climb to a
//! hilltop and a drop from it, a short rutted stretch, and one harder way for those who
//! want it (the Trial: through a bog and straight over the knoll the lap goes round).
//!
//! Here: its course, the ways round (the lap and the Trial, smooth curves through
//! hand-set points: position, height, half width), its stations and its start points.
//! Its ground (a height field) is deleted in the one-world trial; the
//! ways keep the shape data the ground was built from (`Side`).
//!
//! Coordinates: world X east, Z south, as the lot. The lap runs south down the home
//! straight past the gate, east along the south side, back west and east again through
//! the infield, north up the hill in the east, and west down it and round the knoll.
//!
//! Figures and their basis (the place is designed here: these are course-design choices
//! unless said; nothing is a sourced measurement of a real track):
//! - Track widths: 9 m on the home straight and in the bowl, 7 to 8 m elsewhere, 4.8 m
//!   on the Trial (choices).
//! - The ground's figures (surfaces, windrows, berms, ford, soft layers) went with the
//!   ground.

/// x of the lot's east wall, inner face.
pub const WALL_X: f64 = 100.0;
/// The place: x0, x1, z0, z1 (x0 the wall's outer face).
pub const BOUNDS: [f64; 4] = [WALL_X + 0.6, 520.0, -165.0, 150.0];
/// The start/finish line: on the home straight, south of the gate's way in.
pub const START: [f64; 2] = [128.0, 10.0];
/// Half width of the home straight [m].
pub const WIDE: f64 = 4.5;
/// The loop's start box (x0, x1, z0, z1) [m]: 6 m x 6 m like the yard's, on the home
/// straight's track (9 m wide) where the gate's way meets it, level with the gate,
/// centred on the "circuit" start point (128, −5), 12 m before the line (z 10): within
/// the place's bounds, on the way's own ground (no windrow, verge or land under it).
/// DESIGN CHOICE.
pub const START_BOX: [f64; 4] = [START[0] - 3.0, START[0] + 3.0, -8.0, -2.0];

/// The Scrub Loop in the table of timed places (`challenges`): laps from the start box,
/// stations along the lap.
pub const PLACE: crate::challenges::PlaceDef = crate::challenges::PlaceDef {
    place: crate::challenges::Place::Circuit,
    key: "circuit",
    label: "SCRUB LOOP",
    record_word: "LOOP",
    missed: ["STATION", "STATIONS"],
    armed: "cross the line to start",
    lot: Some(crate::challenges::Challenge {
        bounds: BOUNDS,
        course: |at| crate::courses::Course::circuit(Circuit::shared(), at),
        starts: || {
            let c = Circuit::shared();
            let named = c.start_names().into_iter();
            named
                .filter_map(|n| c.start(&n).map(|(p, yaw)| (n, p, yaw)))
                .collect()
        },
        // (On the land beyond the home straight's east windrow (its verge and base, and
        // a metre more), turned half way towards the gate the cars come in by, on the
        // box's other side.)
        board: |_| {
            (
                START[0] + WIDE + ROW_VERGE + ROW_W + 1.0,
                std::f32::consts::FRAC_PI_4,
            )
        },
    }),
};

/// Windrows: the low rounded banks of loose graded dirt along both edges of every way
/// (the spoil a grader pushes to the sides of a dirt track): mean height and width at
/// the base [m]. ESTIMATE: club motocross and grass-track practice puts them a few tens
/// of centimetres high and 1 to 2 m wide; 0.4 m on 2.5 m was measured on the lap before
/// this one as the size a car running wide is not trapped by, and the owner accepted it.
/// Here the height varies along the way by `ROW_VARY` of it (a choice, for the look).
// (As the field has them, on 1 m cells: a crest stands at 71 to 100 % of its height,
// by where the cells' nodes fall across its 2.5 m base; with `ROW_VARY`, about 0.15 to
// 0.39 m.)
pub const ROW_H: f64 = 0.30;
pub const ROW_W: f64 = 2.5;
const ROW_VARY: f64 = 0.30;
/// The verge between a way's edge and its windrow's foot [m], and how much it varies
/// (choices; the spoil lies a little off the running line's edge).
pub const ROW_VERGE: f64 = 1.0;
const VERGE_VARY: f64 = 0.35;
/// How far a track edge wanders either way [m] (a choice, for the look).
const EDGE_VARY: f64 = 0.30;
/// Berms, on the outside of bends tighter than `BERM_R[0]` (full from `BERM_R[1]`) [m]:
/// the windrow grown to this height on this base, its foot `BERM_VERGE` from the edge.
/// ESTIMATE of a worn-in motocross berm; choices.
pub const BERM_H: f64 = 0.6;
const BERM_W: f64 = 6.0;
const BERM_VERGE: f64 = 0.2;
const BERM_R: [f64; 2] = [45.0, 24.0];
/// The track leans into a bend by its curvature times this, at most `BANK_MAX` (rise
/// over run across; choices: a graded dirt bend is laid a little in).
const BANK_GAIN: f64 = 1.6;
const BANK_MAX: f64 = 0.05;
/// The ways' points are this far apart [m].
const STEP: f64 = 0.5;

/// One station of the lap: where its line crosses the track (from `a` on the left of
/// the way round to `b` on the right) and the lap distance there.
#[derive(Clone, Debug)]
pub struct Station {
    pub key: &'static str,
    pub label: &'static str,
    /// Along the lap from the start line [m] (for the tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub s: f64,
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Heading of the way round at its start point (yaw, radians about Y; 0 = +X).
    pub yaw: f64,
    /// The start point before it: on the centre line, facing along.
    pub start: [f64; 2],
    /// Its line across the Trial (left to right of the way along it), where the Trial
    /// passes the station by: crossing it counts as crossing the station's line.
    pub alt: Option<[[f64; 2]; 2]>,
    /// How far past `a` and past `b` crossing counts as coming to the station [m]
    /// (`courses::NEAR`, a wide line).
    pub reach: [f64; 2],
    /// The same for `alt`.
    pub alt_reach: [f64; 2],
}

/// The circuit: its ground, its stations in lap order, its marks.
#[derive(Clone, Debug)]
pub struct Circuit {
    pub stations: Vec<Station>,
    /// The lap's length along the centre line [m] (checked by the tests only).
    #[cfg(test)]
    pub length: f64,
    /// The ways round, each a centre line with a point every metre in the way of travel:
    /// the lap's (first, from the start line) and the Trial's (`Route`).
    pub routes: Vec<Route>,
    /// The ways and the shape of the ground along them (the view colours by it).
    pub geo: Geo,
}

/// A way round: its centre line, a point every metre in the way of travel (the R key's
/// safe spots lie on these: `courses::Course::safe_spot`).
#[derive(Clone, Debug)]
pub struct Route {
    #[cfg_attr(not(test), allow(dead_code))]
    pub key: &'static str,
    pub pts: Vec<[f64; 2]>,
}

// ---- Small tools ----------------------------------------------------------------------

/// 0 below 0, 1 above 1, smooth between.
#[inline]
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A hash of two integers and a seed, 0 to 1 (integer arithmetic only: the same on
/// every machine).
fn hash(i: i64, k: i64, seed: u64) -> f64 {
    let mut x = (i as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((k as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(seed.wrapping_mul(0x1656_67B1_9E37_79F9));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth noise along a way, −1 to 1, of about `len` m a swing; `period`: the way's
/// length when it closes on itself (the noise then closes too).
fn noise1(s: f64, len: f64, period: Option<f64>, seed: u64) -> f64 {
    let (n, cell) = match period {
        Some(p) => {
            let n = (p / len).round().max(1.0);
            (Some(n as i64), p / n)
        }
        None => (None, len),
    };
    let u = s / cell;
    let i = u.floor();
    let f = smooth(u - i);
    let at = |j: i64| {
        let j = n.map_or(j, |n| j.rem_euclid(n));
        2.0 * hash(j, 0, seed) - 1.0
    };
    let i = i as i64;
    at(i) + f * (at(i + 1) - at(i))
}

// ---- The ways --------------------------------------------------------------------------

/// A point a way is drawn through: x, z, height, half width [m].
type Ctrl = [f64; 4];

/// The lap, from the home straight (north of the gate) round: the points its B-spline is
/// drawn by (the curve passes near them, not through). Course-design choices throughout.
const LAP: [Ctrl; 59] = [
    // The home straight, south.
    [128.0, -95.0, 0.0, 4.5],
    [128.0, -50.0, 0.0, 4.5],
    [128.0, -10.0, 0.0, 4.5],
    [128.0, 10.0, 0.0, 4.5],
    [128.0, 32.0, 0.0, 4.5],
    // The first sweep, left, onto the south side.
    [133.3, 75.5, 0.0, 4.0],
    [150.5, 92.7, 0.0, 4.0],
    [174.0, 99.0, 0.0, 4.0],
    // Down to the ford and up again.
    [200.0, 102.0, -0.3, 3.5],
    [218.0, 104.0, -1.3, 3.5],
    [236.0, 102.0, -0.2, 3.5],
    // The esses.
    [262.0, 90.0, 0.8, 3.5],
    [292.0, 116.0, 0.3, 3.5],
    [322.0, 90.0, 1.2, 3.5],
    [352.0, 114.0, 0.6, 3.5],
    [382.0, 104.0, 1.0, 3.5],
    // The bowl: left, half way round.
    [410.0, 106.0, 1.0, 4.5],
    [431.2, 97.2, 1.12, 4.5],
    [440.0, 76.0, 1.25, 4.5],
    [431.2, 54.8, 1.38, 4.5],
    [410.0, 46.0, 1.5, 4.5],
    // West through the infield: the whoops.
    [385.0, 46.0, 1.5, 4.0],
    [355.0, 50.0, 1.2, 4.0],
    [325.0, 47.0, 1.0, 4.0],
    // The hairpin, right.
    [300.0, 48.0, 0.8, 4.0],
    [288.0, 43.0, 0.8, 4.0],
    [283.0, 31.0, 0.8, 4.0],
    [288.0, 19.0, 0.8, 4.0],
    [300.0, 14.0, 0.8, 4.0],
    // East again and up the hill.
    [328.0, 13.0, 1.2, 3.5],
    [358.0, 15.0, 2.0, 3.5],
    [388.0, 11.0, 4.0, 3.5],
    [418.0, 2.0, 7.0, 3.5],
    [442.0, -16.0, 9.8, 3.5],
    [456.0, -42.0, 11.5, 3.5],
    [459.0, -68.0, 12.3, 3.5],
    // The hilltop bend, left.
    [458.0, -88.0, 12.5, 4.0],
    [452.1, -102.1, 12.43, 4.0],
    [438.0, -108.0, 12.37, 4.0],
    [423.9, -102.1, 12.3, 4.0],
    // The drop: off-camber, then the ruts.
    [398.0, -88.0, 10.6, 3.5],
    [374.0, -68.0, 8.6, 3.5],
    [345.0, -62.0, 6.4, 3.5],
    [328.0, -62.0, 5.2, 3.5],
    [311.0, -62.0, 4.0, 3.5],
    // Round the knoll: the carousel, right. (Its way in is eased and widened: the bus
    // ran wide of a tighter one at the careful pace.)
    [293.0, -61.0, 3.0, 4.0],
    [279.0, -51.0, 2.4, 4.2],
    [272.5, -33.0, 2.0, 4.0],
    [257.6, -9.8, 1.73, 3.5],
    [234.0, 0.6, 1.5, 3.5],
    [208.6, -3.3, 1.27, 3.5],
    [189.2, -20.3, 1.03, 3.5],
    [182.0, -45.0, 0.8, 3.5],
    // North to the last hairpin, left, onto the home straight.
    [178.0, -85.0, 0.5, 3.5],
    [172.0, -112.0, 0.2, 3.5],
    [165.6, -133.6, 0.0, 4.5],
    [150.0, -140.0, 0.0, 4.5],
    [134.4, -133.6, 0.0, 4.5],
    [128.0, -118.0, 0.0, 4.5],
];

/// The Trial: off the lap before the knoll, through the bog, straight up the knoll's
/// east face, over its top and down its north-west side back onto the lap. Its ends are
/// set on the lap's own line (`Geo::new`).
const TRIAL: [Ctrl; 10] = [
    // (Rising all the way from the fork: no hollow at the climb's foot, so the firm
    // landing between the bog and the climb is a place R can put a car.)
    [286.0, -63.5, 3.25, 2.4],
    [272.0, -63.0, 3.3, 2.4],
    [262.0, -62.5, 3.45, 2.4],
    [254.0, -62.0, 4.2, 2.4],
    [246.0, -62.0, 6.2, 2.4],
    [238.0, -62.0, 8.0, 2.4],
    [230.0, -62.0, 8.6, 2.4],
    [218.0, -66.0, 7.6, 2.4],
    [204.0, -74.0, 4.4, 2.4],
    [190.0, -88.0, 1.6, 2.4],
];
/// Where the Trial leaves the lap and comes back onto it (the nearest points of the
/// lap's line).
pub const TRIAL_ENDS: [[f64; 2]; 2] = [[300.0, -64.0], [174.0, -106.0]];

/// One point of a way.
#[derive(Clone, Copy, Debug)]
pub struct Pt {
    pub p: [f64; 2],
    pub y: f64,
    /// Unit, along the way.
    pub t: [f64; 2],
    /// Curvature [1/m], + to the right, smoothed over the bends' run.
    pub k: f64,
    /// Rise to the right across the track (rise over run).
    pub fall: f64,
    /// The left and the right side.
    pub side: [Side; 2],
}

/// One side of a way at a point: the edge's offset from the centre line, the verge,
/// the windrow's base and height [m], and how much of a berm it is (0 to 1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Side {
    pub half: f64,
    pub verge: f64,
    pub row_w: f64,
    pub row_h: f64,
    pub berm: f64,
}

#[derive(Clone, Debug)]
pub struct Way {
    pub closed: bool,
    pub pts: Vec<Pt>,
    pub len: f64,
}

/// The ways round: the lap's and the Trial's centre lines.
#[derive(Clone, Debug)]
pub struct Geo {
    pub ways: Vec<Way>,
}

/// A uniform cubic B-spline through `c`, 32 points a span.
fn spline(c: &[Ctrl], closed: bool) -> Vec<Ctrl> {
    let n = c.len();
    let spans = if closed { n } else { n - 3 };
    let per = 32;
    let mut out = Vec::with_capacity(spans * per + 1);
    for i in 0..spans {
        let q: [Ctrl; 4] = std::array::from_fn(|k| c[(i + k) % n]);
        let last = !closed && i + 1 == spans;
        for j in 0..per + usize::from(last) {
            let t = j as f64 / per as f64;
            let (t2, t3) = (t * t, t * t * t);
            let b = [
                (1.0 - t) * (1.0 - t) * (1.0 - t) / 6.0,
                (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
                (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
                t3 / 6.0,
            ];
            out.push(std::array::from_fn(|m| {
                b[0] * q[0][m] + b[1] * q[1][m] + b[2] * q[2][m] + b[3] * q[3][m]
            }));
        }
    }
    out
}

/// `dense` at even steps of about `STEP` along it (on the ground plane): the points and
/// the length. A closed way's points start at the one nearest `first`.
fn resample(dense: &[Ctrl], closed: bool, first: Option<[f64; 2]>) -> (Vec<Ctrl>, f64) {
    let mut d = dense.to_vec();
    if closed {
        d.push(dense[0]);
    }
    let mut s = vec![0.0];
    for w in d.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        s.push(s.last().unwrap() + l);
    }
    let len = *s.last().unwrap();
    let n = (len / STEP).round() as usize;
    let count = if closed { n } else { n + 1 };
    let mut out = Vec::with_capacity(count);
    let mut j = 0;
    for i in 0..count {
        let t = len * i as f64 / n as f64;
        while j + 2 < s.len() && s[j + 1] < t {
            j += 1;
        }
        let f = ((t - s[j]) / (s[j + 1] - s[j]).max(1e-12)).clamp(0.0, 1.0);
        out.push(std::array::from_fn(|m| {
            d[j][m] + f * (d[j + 1][m] - d[j][m])
        }));
    }
    if let (true, Some(q)) = (closed, first) {
        let dist = |p: &Ctrl| (p[0] - q[0]).hypot(p[1] - q[1]);
        let k = (0..out.len())
            .min_by(|&a, &b| dist(&out[a]).total_cmp(&dist(&out[b])))
            .unwrap();
        out.rotate_left(k);
    }
    (out, len)
}

impl Way {
    /// (`key` seeds the wander of its edges, verges and windrows.)
    fn new(key: &'static str, ctrl: &[Ctrl], closed: bool, first: Option<[f64; 2]>) -> Way {
        let (c, len) = resample(&spline(ctrl, closed), closed, first);
        let n = c.len();
        let ds = if closed {
            len / n as f64
        } else {
            len / (n - 1) as f64
        };
        let at = |i: isize| -> usize {
            if closed {
                i.rem_euclid(n as isize) as usize
            } else {
                i.clamp(0, n as isize - 1) as usize
            }
        };
        let tan = |i: usize| {
            let (a, b) = (c[at(i as isize - 1)], c[at(i as isize + 1)]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dz).max(1e-12);
            [dx / l, dz / l]
        };
        let t: Vec<[f64; 2]> = (0..n).map(tan).collect();
        // Curvature, + to the right (the heading turning from +X towards +Z), then
        // smoothed over 8 m either way.
        let raw: Vec<f64> = (0..n)
            .map(|i| {
                let (a, b) = (t[at(i as isize - 1)], t[at(i as isize + 1)]);
                (a[0] * b[1] - a[1] * b[0]) / (2.0 * ds)
            })
            .collect();
        let m = (8.0 / ds).round() as isize;
        let k: Vec<f64> = (0..n as isize)
            .map(|i| (-m..=m).map(|j| raw[at(i + j)]).sum::<f64>() / (2 * m + 1) as f64)
            .collect();
        let period = closed.then_some(len);
        let seed = key.len() as u64 * 101;
        let pts = (0..n)
            .map(|i| {
                let s = i as f64 * ds;
                let side = |right: bool| {
                    let sd = seed + u64::from(right) * 7;
                    // (A berm stands on the outside: the left of a right-hand bend.)
                    let out = if right { -k[i] } else { k[i] };
                    let b = smooth((out - 1.0 / BERM_R[0]) / (1.0 / BERM_R[1] - 1.0 / BERM_R[0]));
                    let verge = ROW_VERGE + VERGE_VARY * noise1(s, 11.0, period, sd + 1);
                    let row_h = ROW_H * (1.0 + ROW_VARY * noise1(s, 7.0, period, sd + 2));
                    Side {
                        half: c[i][3] + EDGE_VARY * noise1(s, 17.0, period, sd + 3),
                        verge: verge + b * (BERM_VERGE - verge),
                        row_w: ROW_W + b * (BERM_W - ROW_W),
                        row_h: row_h + b * (BERM_H - row_h),
                        berm: b,
                    }
                };
                Pt {
                    p: [c[i][0], c[i][1]],
                    y: c[i][2],
                    t: t[i],
                    k: k[i],
                    fall: -(k[i] * BANK_GAIN).clamp(-BANK_MAX, BANK_MAX),
                    side: [side(false), side(true)],
                }
            })
            .collect();
        Way { closed, pts, len }
    }

    /// The step between its points [m].
    pub fn ds(&self) -> f64 {
        if self.closed {
            self.len / self.pts.len() as f64
        } else {
            self.len / (self.pts.len() - 1) as f64
        }
    }

    /// Along the way, of its point nearest `q` [m].
    pub fn along(&self, q: [f64; 2]) -> f64 {
        let d = |p: &Pt| (p.p[0] - q[0]).hypot(p.p[1] - q[1]);
        let i = (0..self.pts.len())
            .min_by(|&a, &b| d(&self.pts[a]).total_cmp(&d(&self.pts[b])))
            .unwrap();
        i as f64 * self.ds()
    }

    /// How far `q` is past the nearer edge of the way [m] (negative: within its width).
    pub fn past_edge(&self, q: [f64; 2]) -> f64 {
        let s = self.along(q);
        let near = self.at(s);
        // (On from the nearest of its points to the foot of `q` on the way.)
        let on = (q[0] - near.p[0]) * near.t[0] + (q[1] - near.p[1]) * near.t[1];
        let c = self.at(s + on.clamp(-self.ds(), self.ds()));
        let (dx, dz) = (q[0] - c.p[0], q[1] - c.p[1]);
        let right = dz * c.t[0] - dx * c.t[1] >= 0.0;
        dx.hypot(dz) - c.side[usize::from(right)].half
    }

    /// The point at `s` along (between its points): place, heading, the point's figures.
    pub fn at(&self, s: f64) -> Pt {
        let n = self.pts.len();
        let u = s / self.ds();
        let (i, f) = if self.closed {
            let u = u.rem_euclid(n as f64);
            ((u.floor() as usize).min(n - 1), u - u.floor())
        } else {
            let u = u.clamp(0.0, (n - 1) as f64);
            let i = (u.floor() as usize).min(n - 2);
            (i, u - i as f64)
        };
        let (a, b) = (&self.pts[i], &self.pts[(i + 1) % n]);
        let l = |x: f64, y: f64| x + f * (y - x);
        let t = [l(a.t[0], b.t[0]), l(a.t[1], b.t[1])];
        let tl = t[0].hypot(t[1]).max(1e-12);
        let side = |j: usize| Side {
            half: l(a.side[j].half, b.side[j].half),
            verge: l(a.side[j].verge, b.side[j].verge),
            row_w: l(a.side[j].row_w, b.side[j].row_w),
            row_h: l(a.side[j].row_h, b.side[j].row_h),
            berm: l(a.side[j].berm, b.side[j].berm),
        };
        Pt {
            p: [l(a.p[0], b.p[0]), l(a.p[1], b.p[1])],
            y: l(a.y, b.y),
            t: [t[0] / tl, t[1] / tl],
            k: l(a.k, b.k),
            fall: l(a.fall, b.fall),
            side: [side(0), side(1)],
        }
    }

    /// The line across the way at `s`, from `out` past its left edge to `out` past its
    /// right.
    pub fn across(&self, s: f64, out: f64) -> [[f64; 2]; 2] {
        let q = self.at(s);
        let r = [-q.t[1], q.t[0]];
        let (l, rt) = (q.side[0].half + out, q.side[1].half + out);
        [
            [q.p[0] - l * r[0], q.p[1] - l * r[1]],
            [q.p[0] + rt * r[0], q.p[1] + rt * r[1]],
        ]
    }
}

impl Geo {
    pub fn new() -> Geo {
        let lap = Way::new("main", &LAP, true, Some(START));
        // The Trial from the lap's line and back onto it: its ends three times over, so
        // the curve starts and stops on them.
        let end = |q: [f64; 2]| -> Ctrl {
            let p = lap.at(lap.along(q));
            [p.p[0], p.p[1], p.y, TRIAL[0][3]]
        };
        let (e0, e1) = (end(TRIAL_ENDS[0]), end(TRIAL_ENDS[1]));
        let mut c = vec![e0; 3];
        c.extend(TRIAL);
        c.extend([e1; 3]);
        let trial = Way::new("trial", &c, false, None);
        Geo {
            ways: vec![lap, trial],
        }
    }
}

impl Default for Geo {
    fn default() -> Self {
        Geo::new()
    }
}

impl Circuit {
    /// The circuit, built once (it never changes while the game runs).
    pub fn shared() -> &'static Circuit {
        static C: std::sync::OnceLock<Circuit> = std::sync::OnceLock::new();
        C.get_or_init(Circuit::new)
    }

    pub fn new() -> Circuit {
        let geo = Geo::new();
        let lap = &geo.ways[0];
        let trial = &geo.ways[1];
        // Stations: (key, label, a point of the lap by it, the start point this far
        // before its line).
        let list: [(&str, &str, [f64; 2], f64); 11] = [
            ("start", "START", START, 15.0),
            ("ford", "FORD", [210.0, 103.0], 14.0),
            ("esses", "ESSES", [277.0, 103.0], 12.0),
            ("bowl", "BOWL", [440.0, 76.0], 40.0),
            ("whoops", "WHOOPS", [381.0, 47.0], 12.0),
            ("hairpin", "HAIRPIN", [284.0, 31.0], 22.0),
            ("climb", "CLIMB", [385.0, 11.0], 15.0),
            ("hilltop", "HILLTOP", [440.0, -106.0], 30.0),
            ("ruts", "RUTS", [343.0, -62.0], 12.0),
            ("knoll", "KNOLL", [228.0, -1.0], 40.0),
            ("last", "LAST TURN", [150.0, -138.0], 26.0),
        ];
        let near = [crate::courses::NEAR; 2];
        let stations: Vec<Station> = list
            .iter()
            .map(|&(key, label, q, back)| {
                let s = if key == "start" { 0.0 } else { lap.along(q) };
                let [a, b] = lap.across(s, 1.0);
                // (The start point's own heading: on a bend it is not the line's.)
                let p = lap.at(s - back);
                Station {
                    key,
                    label,
                    s,
                    a,
                    b,
                    // (Yaw turns +X towards −Z.)
                    yaw: -p.t[1].atan2(p.t[0]),
                    start: p.p,
                    // The knoll's line runs on across the Trial at the knoll's top.
                    alt: (key == "knoll").then(|| trial.across(trial.along([230.0, -62.0]), 1.0)),
                    reach: near,
                    alt_reach: if key == "knoll" { near } else { [0.0; 2] },
                }
            })
            .collect();
        let every = (1.0 / lap.ds()).round() as usize;
        let route = |w: &Way| w.pts.iter().step_by(every).map(|p| p.p).collect();
        let routes = vec![
            Route {
                key: "main",
                pts: route(lap),
            },
            Route {
                key: "trial",
                pts: route(trial),
            },
        ];
        Circuit {
            stations,
            #[cfg(test)]
            length: lap.len,
            routes,
            geo,
        }
    }

    /// Named start points: "circuit" (on the home straight before the line, facing
    /// south) and "circuit-KEY" before each station after the start line (one name for
    /// each place: the line's own is "circuit").
    pub fn start(&self, name: &str) -> Option<([f64; 2], f64)> {
        let name = name.trim().to_ascii_lowercase();
        let key = if name == "circuit" {
            self.stations[0].key
        } else {
            name.strip_prefix("circuit-")
                .filter(|k| *k != self.stations[0].key)?
        };
        self.stations
            .iter()
            .find(|s| s.key == key)
            .map(|s| (s.start, s.yaw))
    }

    pub fn start_names(&self) -> Vec<String> {
        std::iter::once("circuit".to_string())
            .chain(
                self.stations[1..]
                    .iter()
                    .map(|s| format!("circuit-{}", s.key)),
            )
            .collect()
    }
}

impl Default for Circuit {
    fn default() -> Self {
        Circuit::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lap closes, starts on the line, and is the length the notes say; its grades,
    /// radii and the room between its legs printed and held.
    #[test]
    fn the_lap_measures() {
        let c = Circuit::new();
        let lap = &c.geo.ways[0];
        let ds = lap.ds();
        let p0 = lap.pts[0].p;
        assert!((p0[0] - START[0]).hypot(p0[1] - START[1]) < 0.3, "{p0:?}");
        let n = lap.pts.len();
        let mut grade = (0.0f64, 0.0);
        let mut tight = (f64::MAX, 0.0);
        for i in 0..n {
            let (a, b) = (&lap.pts[i], &lap.pts[(i + 1) % n]);
            let g = (b.y - a.y) / ds;
            if g.abs() > grade.0.abs() {
                grade = (g, i as f64 * ds);
            }
            let r = 1.0 / a.k.abs().max(1e-9);
            if r < tight.0 {
                tight = (r, i as f64 * ds);
            }
        }
        // Legs: points more than 60 m apart along the lap, how near across the land.
        let mut legs = (f64::MAX, 0.0, 0.0);
        for i in (0..n).step_by(4) {
            for j in (i..n).step_by(4) {
                let along = ((j - i) as f64 * ds).min(lap.len - (j - i) as f64 * ds);
                if along > 60.0 {
                    let (p, q) = (lap.pts[i].p, lap.pts[j].p);
                    let d = (p[0] - q[0]).hypot(p[1] - q[1]);
                    if d < legs.0 {
                        legs = (d, i as f64 * ds, j as f64 * ds);
                    }
                }
            }
        }
        let trial = &c.geo.ways[1];
        let mut tg = (0.0f64, 0.0f64);
        for w in trial.pts.windows(2) {
            let g = (w[1].y - w[0].y) / trial.ds();
            tg = (tg.0.max(g), tg.1.min(g));
        }
        println!(
            "lap {:.1} m; steepest {:+.1} % at {:.0} m; tightest bend {:.1} m at {:.0} m \
             (smoothed over 16 m); nearest legs {:.1} m (at {:.0} and {:.0} m); heights \
             {:.2} to {:.2} m. Trial {:.1} m, {:+.1} % up, {:+.1} % down",
            lap.len,
            100.0 * grade.0,
            grade.1,
            tight.0,
            tight.1,
            legs.0,
            legs.1,
            legs.2,
            lap.pts.iter().map(|p| p.y).fold(f64::MAX, f64::min),
            lap.pts.iter().map(|p| p.y).fold(f64::MIN, f64::max),
            trial.len,
            100.0 * tg.0,
            100.0 * tg.1,
        );
        for s in &c.stations {
            println!("  {:10} at {:6.1} m", s.key, s.s);
        }
        // (The lap's profile every 10 m: `M7_LAP_PROFILE=1`.)
        if std::env::var("M7_LAP_PROFILE").is_ok() {
            for i in (0..n).step_by((10.0 / ds).round() as usize) {
                let (a, b) = (&lap.pts[i], &lap.pts[(i + 1) % n]);
                println!(
                    "  {:6.0} m  ({:6.1}, {:6.1})  y {:5.2}  {:+5.1} %  R {:6.0}  half {:.1}/{:.1}",
                    i as f64 * ds,
                    a.p[0],
                    a.p[1],
                    a.y,
                    100.0 * (b.y - a.y) / ds,
                    1.0 / a.k,
                    a.side[0].half,
                    a.side[1].half,
                );
            }
        }
        assert!((1300.0..1800.0).contains(&lap.len), "{}", lap.len);
        assert!(tight.0 > 12.0, "{tight:?}");
        assert!(c.stations.windows(2).all(|w| w[0].s < w[1].s));
    }

    /// The start box: on the home straight's track, before the line, level with the gate,
    /// the "circuit" start point at its middle.
    #[test]
    fn the_start_box_is_on_the_home_straight() {
        let c = Circuit::new();
        let [x0, x1, z0, z1] = START_BOX;
        assert_eq!((x1 - x0, z1 - z0), (6.0, 6.0));
        // In the place every half metre over it, edges included.
        let course = crate::courses::Course::circuit(&c, 0);
        for i in 0..=12 {
            for k in 0..=12 {
                let (x, z) = (x0 + 0.5 * i as f64, z0 + 0.5 * k as f64);
                assert!(course.holds([x, z]), "({x}, {z}) in the place");
            }
        }
        for x in [x0, x1] {
            assert!((x - START[0]).abs() < WIDE, "within the straight's width");
        }
        assert!(z1 < START[1], "before the line");
        // The "circuit" start point (where the restart key puts the car) at its middle,
        // facing down the straight: within 0.2 m (it lies 15 m back along the lap's
        // curve from the line, which runs straight here only to within that).
        let (p, yaw) = c.start("circuit").unwrap();
        let centre = [0.5 * (x0 + x1), 0.5 * (z0 + z1)];
        assert!((p[0] - centre[0]).hypot(p[1] - centre[1]) < 0.2, "{p:?}");
        assert!((yaw + std::f64::consts::FRAC_PI_2).abs() < 0.01, "{yaw}");
    }
}
