//! A car from its file, `car.ron`: what it is and how it drives, in RON. The figures in it are
//! those the physics uses, so [`CarFile::params`] gives a [`CarParams`] with every figure of
//! the file to the bit. A comment beside a figure says what it is based on.
//!
//! The chassis is written for the right-hand side and mirrored, as [`crate::frame`] says: a
//! node off the centreline stands for a pair, `NAME_r` and `NAME_l`. The order of the nodes,
//! members and masses is the order they are added up in, so it is part of the car's last
//! digits.
//!
//! What a fitted part's figures follow when a player changes them is a law named in the file
//! (`tyre::Inflation`, `params::CoilOver::lever`, `axle::InnerBar`).

use crate::driveline::{BrakeParams, DiffMount, DriveLayout, DrivelineParams};
use crate::engine::EngineParams;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::occupants::{node_on, seat_passenger, NoPassengerSeat, Occupants, Seat};
use crate::params::{Aero, Axle, Body, BodyContact, CarParams, CoilOver, Rim, Steering, Suspension};
use crate::tyre::TyreParams;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The form of the files this build reads.
pub const FORMAT: u32 = 1;

/// The name of a car's file in its folder.
pub const NAME: &str = "car.ron";

/// Pairs of contact points the physics takes (`BodyContact`).
const MAX_CONTACT_PAIRS: usize = 24;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarFile {
    pub format: u32,
    pub physics: Physics,
}

/// Everything the physics is told of a car, with the engines and tyres it can have: the
/// first of each is what it comes with.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Physics {
    pub wheelbase: f64,
    pub track_front: f64,
    pub track_rear: f64,
    pub chassis: Chassis,
    pub front: AxleEnd,
    pub rear: AxleEnd,
    pub tyres: Vec<TyreSet>,
    pub engines: Vec<EngineParams>,
    pub gearbox: DrivelineParams,
    pub drive: DriveLayout,
    pub brakes: BrakeParams,
    pub aero: Aero,
    pub steering: Steering,
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub cross_weight: f64,
    #[serde(default, skip_serializing_if = "Numerics::is_usual")]
    pub numerics: Numerics,
}

/// An axle with its springs, dampers and bar.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxleEnd {
    pub suspension: Suspension,
    pub static_camber_deg: f64,
    pub static_toe_in_deg: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub caster_adjust_deg: f64,
    pub springs: CoilOver,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub anti_roll_bar: f64,
}

/// A set of tyres on their rims: front, rear.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TyreSet {
    /// Its key in saved setups and on the command line.
    pub key: String,
    pub name: String,
    /// Fitted at the pressures the car has at the time; if not, at its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keeps_pressures: bool,
    pub front: TyreParams,
    pub rear: TyreParams,
    pub rim: Rim,
}

/// The body structure, what it is made of and what it carries.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chassis {
    /// Name and place [m]; off the centreline (z above 0) it stands for the pair.
    pub nodes: Vec<(String, (f64, f64, f64))>,
    pub members: Vec<Member>,
    pub panels: Vec<[String; 4]>,
    pub sections: FrameParams,
    pub masses: Vec<Mass>,
    pub driver: Driver,
    /// The front seats there are, the driver's among them.
    pub seats: Vec<Seat>,
    /// `FrameDef::torsion_nodes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torsion_nodes: Option<(String, [String; 2])>,
    pub twist_nodes: [String; 2],
    pub contact: BodyContact,
}

/// A tube of the frame, between nodes named without their side.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Member {
    /// One on each side.
    Pair(String, String, TubeKind),
    /// One, from the first's right-hand node to the second's left-hand one.
    Cross(String, String, TubeKind),
}

/// A mass on the frame [kg].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Mass {
    /// Halved over a node's two sides, the node named without its side.
    Both(String, f64, String),
    /// On one node, by its full name.
    At(String, f64, String),
    /// On one node, by its full name, on the driver's side: it changes sides with the driver.
    WithDriver(String, f64, String),
    /// The driver, here in the order of the masses.
    Driver,
}

/// The driver, shared over the nodes round the seat.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Driver {
    pub seat: Seat,
    pub label: String,
    pub on: Vec<Load>,
}

/// A share of an occupant [kg], as [`Mass`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Load {
    Both(String, f64),
    At(String, f64),
}

/// How finely the car is worked out: usually left to the defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Numerics {
    pub max_step: f64,
    pub n_flex: usize,
    pub flex_cap_hz: f64,
    pub modal_damping: f64,
    pub gravity: f64,
    pub start_gear: i32,
    pub settle_time: f64,
}

impl Default for Numerics {
    fn default() -> Numerics {
        Numerics { max_step: 0.001, n_flex: 6, flex_cap_hz: 150.0, modal_damping: 0.03, gravity: 9.81, start_gear: 1, settle_time: 3.0 }
    }
}

impl Numerics {
    fn is_usual(&self) -> bool {
        *self == Numerics::default()
    }
}

fn half() -> f64 {
    0.5
}

fn is_half(v: &f64) -> bool {
    *v == 0.5
}

/// (Minus zero is written out: it is another number to the bit.)
fn is_zero(v: &f64) -> bool {
    v.to_bits() == 0
}

/// RON as the files have it: a kind's fields in its own brackets, an optional field without
/// `Some`.
pub fn notation() -> ron::Options {
    use ron::extensions::Extensions;
    ron::Options::default().with_default_extension(Extensions::UNWRAP_VARIANT_NEWTYPES | Extensions::IMPLICIT_SOME)
}

/// Everything wrong with a file, one fault a line, each with the file and, where it is
/// known, the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarFileError(pub String);

impl std::fmt::Display for CarFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for CarFileError {}

impl CarFile {
    /// The car of a file's text; `file` is its name in what is said of it.
    pub fn read(file: &str, text: &str) -> Result<CarFile, CarFileError> {
        let car: CarFile = notation()
            .from_str(text)
            .map_err(|e| CarFileError(format!("{file}, line {}: {}", e.span.start.line, e.code)))?;
        if car.format != FORMAT {
            return Err(CarFileError(format!("{file}: format {}, and this build reads format {FORMAT}", car.format)));
        }
        let faults = car.faults();
        if faults.is_empty() {
            return Ok(car);
        }
        let lines: Vec<String> = faults
            .into_iter()
            .map(|f| {
                let quoted = f.word.as_ref().map(|w| format!("\"{w}\""));
                let line = quoted.and_then(|q| text.lines().position(|l| l.split("//").next().unwrap_or(l).contains(&q)));
                match line {
                    Some(n) => format!("{file}, line {}: {}", n + 1, f.what),
                    None => format!("{file}: {}", f.what),
                }
            })
            .collect();
        Err(CarFileError(lines.join("\n")))
    }

    /// The car of the folder `folder`.
    pub fn load(folder: &Path) -> Result<CarFile, CarFileError> {
        let path = folder.join(NAME);
        let file = path.display().to_string();
        let text = std::fs::read_to_string(&path).map_err(|e| CarFileError(format!("{file}: {e}")))?;
        CarFile::read(&file, &text)
    }

    /// The car of this key among the repository's (`assets/cars`): for tests, examples and
    /// tools run from a checkout.
    pub fn of_the_repository(key: &str) -> CarFile {
        let cars = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cars"));
        CarFile::load(&cars.join(key)).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The car as it comes: its first engine and tyres, its driver alone.
    pub fn params(&self) -> CarParams {
        self.build(&self.physics.tyres[0], self.default_occupants())
    }

    /// The car with these front-seat occupants.
    pub fn params_for(&self, occupants: Occupants) -> Result<CarParams, NoPassengerSeat> {
        let seats = &self.physics.chassis.seats;
        if occupants.passenger && !(seats.contains(&Seat::Left) && seats.contains(&Seat::Right)) {
            return Err(NoPassengerSeat);
        }
        Ok(self.build(&self.physics.tyres[0], occupants))
    }

    /// The car with its driver alone on the tyre set of this key.
    pub fn params_on(&self, tyres: &str) -> Option<CarParams> {
        Some(self.build(self.tyre_set(tyres)?, self.default_occupants()))
    }

    /// Who sits in front when nothing is said.
    pub fn default_occupants(&self) -> Occupants {
        Occupants::driver_only(self.physics.chassis.driver.seat)
    }

    pub fn engine(&self, id: &str) -> Option<&EngineParams> {
        self.physics.engines.iter().find(|e| e.id == id)
    }

    pub fn tyre_set(&self, key: &str) -> Option<&TyreSet> {
        self.physics.tyres.iter().find(|t| t.key == key)
    }

    /// Which of the car's tyre sets is fitted: the one with this carcass (nothing a player
    /// sets changes it); the first if none is.
    pub fn fitted_tyres(&self, p: &CarParams) -> usize {
        let has = |t: &TyreSet| (p.tyre_front.carcass_kx - t.front.carcass_kx).abs() < 1e-6 * t.front.carcass_kx;
        self.physics.tyres.iter().position(has).unwrap_or(0)
    }

    /// Fit tyre set `i` on both axles, every tyre setting at the set's own values: at the
    /// car's present pressures if the set keeps them, else at its own, which leaves a car
    /// that has the set on as it is.
    pub fn fit_tyres(&self, p: &mut CarParams, i: usize) {
        let set = &self.physics.tyres[i];
        let present = (p.tyre_front.pressure(), p.tyre_rear.pressure());
        if let (true, (Some(front), Some(rear))) = (set.keeps_pressures, present) {
            p.tyre_front = set.front.at_pressure(front);
            p.tyre_rear = set.rear.at_pressure(rear);
        } else if self.fitted_tyres(p) != i {
            p.tyre_front = set.front.clone();
            p.tyre_rear = set.rear.clone();
            p.rim = set.rim.clone();
        }
    }

    fn build(&self, tyres: &TyreSet, occupants: Occupants) -> CarParams {
        let p = &self.physics;
        let n = &p.numerics;
        let axle = |a: &AxleEnd| Axle {
            suspension: a.suspension.clone(),
            static_camber_deg: a.static_camber_deg,
            static_toe_in_deg: a.static_toe_in_deg,
            caster_adjust_deg: a.caster_adjust_deg,
        };
        CarParams {
            max_step: n.max_step,
            n_flex: n.n_flex,
            flex_cap_hz: n.flex_cap_hz,
            modal_damping: n.modal_damping,
            gravity: n.gravity,
            body: Body {
                frame: p.chassis.frame(occupants),
                twist_nodes: p.chassis.twist_nodes.clone(),
                contact: p.chassis.contact.clone(),
            },
            frame_params: p.chassis.sections.clone(),
            wheelbase: p.wheelbase,
            track_front: p.track_front,
            track_rear: p.track_rear,
            front: axle(&p.front),
            rear: axle(&p.rear),
            front_coilover: p.front.springs.clone(),
            rear_coilover: p.rear.springs.clone(),
            front_arb: p.front.anti_roll_bar,
            rear_arb: p.rear.anti_roll_bar,
            tyre_front: tyres.front.clone(),
            tyre_rear: tyres.rear.clone(),
            rim: tyres.rim.clone(),
            engine: p.engines[0].clone(),
            drive: p.drive.clone(),
            driveline: p.gearbox.clone(),
            brakes: p.brakes.clone(),
            aero: p.aero.clone(),
            steering: p.steering.clone(),
            cross_weight: p.cross_weight,
            start_gear: n.start_gear,
            settle_time: n.settle_time,
        }
    }

    /// What is wrong with the car, as far as it can be told without building it.
    fn faults(&self) -> Vec<Fault> {
        let p = &self.physics;
        let mut bad = Vec::new();
        let mut say = |word: Option<&str>, what: String| bad.push(Fault { word: word.map(String::from), what });
        if p.engines.is_empty() {
            say(None, "engines: a car needs one".into());
        }
        if p.tyres.is_empty() {
            say(None, "tyres: a car needs a set".into());
        }
        for (what, v) in [("wheelbase", p.wheelbase), ("track_front", p.track_front), ("track_rear", p.track_rear)] {
            if !(v > 0.0 && v.is_finite()) {
                say(None, format!("{what}: {v} is no length"));
            }
        }
        for (i, e) in p.engines.iter().enumerate() {
            if p.engines[..i].iter().any(|o| o.id == e.id) {
                say(Some(&e.id), format!("engines: \"{}\" is there twice", e.id));
            }
            if e.wot.len() < 2 || e.wot.windows(2).any(|w| w[1].0.partial_cmp(&w[0].0) != Some(std::cmp::Ordering::Greater)) {
                say(Some(&e.id), format!("engine \"{}\": wot needs two points or more, by rising rpm", e.id));
            }
        }
        for (i, t) in p.tyres.iter().enumerate() {
            if p.tyres[..i].iter().any(|o| o.key == t.key) {
                say(Some(&t.key), format!("tyres: \"{}\" is there twice", t.key));
            }
            if ![&t.front, &t.rear].iter().all(|t| t.radius > 0.0 && t.k_radial > 0.0) {
                say(Some(&t.key), format!("tyres \"{}\": radius and k_radial are above 0", t.key));
            }
        }
        if p.gearbox.ratios.is_empty() {
            say(None, "gearbox: ratios: a car needs a gear".into());
        }
        if p.gearbox.direct_gear.is_some_and(|g| g < 1 || g as usize > p.gearbox.ratios.len()) {
            say(None, "gearbox: direct_gear is none of its gears".into());
        }
        let c = &p.chassis;
        if !c.seats.contains(&c.driver.seat) {
            say(None, "chassis: the driver's seat is none of its seats".into());
        }
        if c.masses.iter().filter(|m| matches!(m, Mass::Driver)).count() != 1 {
            say(None, "chassis: masses: Driver stands once among them".into());
        }
        if c.contact.points.len() + c.contact.skin.len() > MAX_CONTACT_PAIRS {
            say(None, format!("chassis: contact: more than {MAX_CONTACT_PAIRS} points and skin points together"));
        }
        for (i, (name, (_, _, z))) in c.nodes.iter().enumerate() {
            if c.nodes[..i].iter().any(|o| o.0 == *name) {
                say(Some(name), format!("chassis: node \"{name}\" is there twice"));
            }
            if *z < 0.0 {
                say(Some(name), format!("chassis: node \"{name}\" is on the left: nodes are given for the right (z above 0)"));
            }
        }
        for (place, name) in self.node_names() {
            if !c.has(name) {
                say(Some(name), format!("{place} \"{name}\" is no node of the chassis"));
            }
        }
        bad
    }

    /// Every node named somewhere, and where.
    fn node_names<'a>(&'a self) -> Vec<(String, &'a str)> {
        let p = &self.physics;
        let c = &p.chassis;
        let mut all: Vec<(String, &'a str)> = Vec::new();
        let mut add = |place: &str, names: Vec<&'a str>| all.extend(names.into_iter().map(|n| (place.to_string(), n)));
        for m in &c.members {
            let (Member::Pair(a, b, _) | Member::Cross(a, b, _)) = m;
            add("chassis: members:", vec![a, b]);
        }
        for q in &c.panels {
            add("chassis: panels:", q.iter().map(String::as_str).collect());
        }
        for m in &c.masses {
            if let Mass::Both(n, ..) | Mass::At(n, ..) | Mass::WithDriver(n, ..) = m {
                add("chassis: masses:", vec![n]);
            }
        }
        for l in &c.driver.on {
            let (Load::Both(n, _) | Load::At(n, _)) = l;
            add("chassis: driver:", vec![n]);
        }
        add("chassis: twist_nodes:", c.twist_nodes.iter().map(String::as_str).collect());
        if let Some((a, b)) = &c.torsion_nodes {
            add("chassis: torsion_nodes:", vec![a, &b[0], &b[1]]);
        }
        add("chassis: contact:", c.contact.points.iter().map(|q| q.0.as_str()).chain(c.contact.skin.iter().map(|q| q.0.as_str())).collect());
        for (end, axle) in [("front", &p.front), ("rear", &p.rear)] {
            for (field, n) in axle.suspension.node_names() {
                add(&format!("{end} suspension: {field}"), vec![n]);
            }
        }
        add("drive: engine_mounts:", p.drive.engine_mounts.iter().map(String::as_str).collect());
        for d in std::iter::once(&p.drive.drive).chain(p.drive.transfer.as_ref().map(|t| &t.drive)) {
            if let DiffMount::Body(on) = &d.mount {
                add("drive: mount:", on.iter().map(String::as_str).collect());
            }
        }
        all
    }
}

struct Fault {
    /// A word of the file, by which its line is found.
    word: Option<String>,
    what: String,
}

impl Chassis {
    /// Whether a name, with its side or without, is a node's.
    fn has(&self, name: &str) -> bool {
        let base = name.strip_suffix("_r").or_else(|| name.strip_suffix("_l"));
        self.nodes.iter().any(|(n, (_, _, z))| n == name || (*z != 0.0 && Some(n.as_str()) == base))
    }

    /// The frame with these occupants in it.
    pub fn frame(&self, occupants: Occupants) -> FrameDef {
        let mut f = FrameDef { torsion_nodes: self.torsion_nodes.clone(), ..FrameDef::default() };
        for (name, (x, y, z)) in &self.nodes {
            f.node(name, *x, *y, *z);
        }
        for m in &self.members {
            match m {
                Member::Pair(a, b, kind) => f.tube(a, b, *kind),
                Member::Cross(a, b, kind) => f.cross(a, b, *kind),
            }
        }
        for [a, b, c, d] in &self.panels {
            f.panel([a, b, c, d]);
        }
        let other_side = occupants.driver != self.driver.seat;
        for m in &self.masses {
            match m {
                Mass::Both(n, kg, label) => f.mass_sym(n, *kg, label),
                Mass::At(n, kg, label) => f.mass_at(n, *kg, label),
                Mass::WithDriver(n, kg, label) => f.mass_at(&node_on(n, other_side), *kg, label),
                Mass::Driver => {
                    for l in &self.driver.on {
                        match l {
                            Load::Both(n, kg) => f.mass_sym(n, *kg, &self.driver.label),
                            Load::At(n, kg) => f.mass_at(&node_on(n, other_side), *kg, &self.driver.label),
                        }
                    }
                }
            }
        }
        seat_passenger(&mut f, occupants, self.driver.seat, self.driver.on.iter().map(Load::parts));
        f
    }
}

impl Load {
    fn parts(&self) -> (&str, f64) {
        let (Load::Both(n, kg) | Load::At(n, kg)) = self;
        (n, *kg)
    }
}
