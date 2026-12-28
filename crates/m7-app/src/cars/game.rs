//! What the game is told of a car beside its physics: the `game:` part of its file
//! (`assets/cars/<key>/car.ron`, read by `car_files`). Its name and place in the list, the
//! cameras, the sound, the steering wheel, the drawer's rows, the options and its drives in the
//! self-test. What a row, an option or a drive does is here, by what it does; its figures and its
//! words are the car's. The file's form is told in `docs/developing.md` ("A car's folder").

use super::{Axle, CarCamera, EngineVoice};
use crate::tuning::{Group, Tunable};
use crate::vehicles::{VehicleKind, PALETTE};
use m7_physics::car_file::CarFile;
use m7_physics::params::Suspension;
use m7_physics::CarParams;
use serde::de::{Deserialize, Deserializer, Error};
use std::collections::BTreeMap;

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    /// The name shown to the player, with its article.
    pub label: String,
    /// Its place among the cars (the car key, the drawer's row, the self-test; `CarKind::default`
    /// is the one driven at the first start). Cars without one come last, by their keys.
    #[serde(default)]
    pub order: Option<u32>,
    /// It is the car of the files that name none, written before there was a choice of car; its
    /// setups lie in the setups folder itself. (Of a car of the game's: a copy's is passed over,
    /// `CarFolder::extra`.)
    #[serde(default)]
    pub files_without_a_car: bool,
    /// What the player reads for an engine, by its id, where that is not the engine's name.
    #[serde(default)]
    pub engine_labels: BTreeMap<String, String>,
    pub camera: CarCamera,
    pub speedometer: Speedometer,
    pub voice: EngineVoice,
    /// The steering wheel's turn, lock to lock [deg] (none: from the steering gear).
    #[serde(default)]
    pub steering_wheel_deg: Option<f64>,
    /// The road wheels' angle at full lock the autodrive steers by (none: the physics' own).
    #[serde(default)]
    pub autodrive_lock: Option<LockAt>,
    /// The axle whose wheel spin the traction aid watches (none: the driven one).
    #[serde(default)]
    pub traction_aid: Option<Axle>,
    /// Its colour of the palette, for a car without a paint option (none: its model's).
    #[serde(default, deserialize_with = "colour")]
    pub paint: Option<usize>,
    /// The kind of parked vehicle it is (none: it is parked nowhere).
    #[serde(default, deserialize_with = "vehicle")]
    pub parked_as: Option<VehicleKind>,
    #[serde(default)]
    pub model: Model,
    /// The setups that come with it, `setups/<name>.json` in its folder, in the list's order.
    #[serde(default)]
    pub setups: Vec<String>,
    /// Common drawer rows it does not have, beyond those its physics leaves out
    /// (`tuning::for_car`).
    #[serde(default)]
    pub hidden_rows: Vec<String>,
    /// Common drawer rows with another range on it: name, min, max.
    #[serde(default)]
    pub ranges: Vec<(String, f64, f64)>,
    /// Drawer rows of its own, after the common ones.
    #[serde(default)]
    pub rows: Vec<Row>,
    /// Its options, the drawer's rows under the Car row.
    #[serde(default)]
    pub options: Vec<CarOption>,
    /// Its drives in the self-test, after the run's own (none: none).
    #[serde(default)]
    pub self_test: Option<SelfTest>,
}

/// The speedometer's full scale and the step of its numbers [km/h]. (The rev counter's come from
/// the engine, `CarKind::dials`.)
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speedometer {
    pub to: f32,
    pub step: f32,
}

/// The road wheels' angle at full lock [deg] with this rack travel [m]; with another it goes with
/// the travel.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockAt {
    pub deg: f64,
    pub rack_travel: f64,
}

impl LockAt {
    /// [rad]
    pub fn on(self, p: &CarParams) -> f64 {
        (self.deg * p.steering.rack_travel / self.rack_travel).to_radians()
    }
}

/// What its model has to have, beyond what every car's has and what its physics and its options
/// ask for (`model_contract::driven`).
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    #[serde(default)]
    pub needs: Vec<String>,
    /// Every link of its suspension is drawn from the physics.
    #[serde(default)]
    pub links_drawn: bool,
}

/// A drawer row of the car's own.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub sets: Law,
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub text: String,
}

/// What a row of a car's own sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Law {
    /// The pressure of an axle's tyres [bar], by the inflation law of their file.
    TyrePressure(Axle),
    /// The rate of an axle's coil springs at the spring itself [N/m].
    CoilRate(Axle),
    /// The rate of an axle's torsion springs, per wheel [Nm/rad].
    TorsionRate(Axle),
    /// The diameter of the bar welded into the rear twist beam [mm] (0: none).
    BeamBar,
}

/// The torsion rate of an axle's springs [Nm/rad per wheel], if it has such springs.
fn torsion_rate(s: &Suspension) -> Option<f64> {
    match s {
        Suspension::TwinTrailingArm(t) => Some(t.torsion_rate),
        Suspension::SwingAxle(a) => Some(a.torsion_rate),
        _ => None,
    }
}

fn set_torsion_rate(s: &mut Suspension, v: f64) {
    match s {
        Suspension::TwinTrailingArm(t) => t.torsion_rate = v,
        Suspension::SwingAxle(a) => a.torsion_rate = v,
        _ => {}
    }
}

/// The diameter [mm] of the bar in the rear twist beam, read back from the beam's torsion rate.
fn beam_bar(p: &CarParams) -> f64 {
    let beam = p.rear.twist_beam();
    1000.0 * beam.and_then(|t| t.bar_diameter()).unwrap_or(0.0)
}

fn set_beam_bar(p: &mut CarParams, mm: f64) {
    if let Suspension::TwistBeam(t) = &mut p.rear.suspension {
        t.set_bar_diameter(mm / 1000.0);
    }
}

impl Row {
    /// The row as the drawer has it.
    pub fn tunable(&'static self) -> Tunable {
        type Get = fn(&CarParams) -> f64;
        type Set = fn(&mut CarParams, f64);
        let (name, group, rebuild, unit, get, set): (_, _, _, _, Get, Set) = match self.sets {
            Law::TyrePressure(Axle::Front) => (
                "tyre.front.pressure",
                Group::TyresFront,
                false,
                "bar",
                |p| p.tyre_front.pressure().unwrap_or(0.0),
                |p, v| p.tyre_front.inflate(v),
            ),
            Law::TyrePressure(Axle::Rear) => (
                "tyre.rear.pressure",
                Group::TyresRear,
                false,
                "bar",
                |p| p.tyre_rear.pressure().unwrap_or(0.0),
                |p, v| p.tyre_rear.inflate(v),
            ),
            Law::CoilRate(Axle::Front) => (
                "front.coil_spring_rate",
                Group::Springs,
                true,
                "N/m",
                |p| p.front_coilover.spring_rate(),
                |p, v| p.front_coilover.set_spring_rate(v),
            ),
            Law::CoilRate(Axle::Rear) => (
                "rear.coil_spring_rate",
                Group::Springs,
                true,
                "N/m",
                |p| p.rear_coilover.spring_rate(),
                |p, v| p.rear_coilover.set_spring_rate(v),
            ),
            Law::TorsionRate(Axle::Front) => (
                "front.torsion_rate",
                Group::Springs,
                true,
                "Nm/rad",
                |p| torsion_rate(&p.front.suspension).unwrap_or(0.0),
                |p, v| set_torsion_rate(&mut p.front.suspension, v),
            ),
            Law::TorsionRate(Axle::Rear) => (
                "rear.torsion_rate",
                Group::Springs,
                true,
                "Nm/rad",
                |p| torsion_rate(&p.rear.suspension).unwrap_or(0.0),
                |p, v| set_torsion_rate(&mut p.rear.suspension, v),
            ),
            Law::BeamBar => (
                "rear.beam_bar_mm",
                Group::RollAlignment,
                true,
                "mm",
                beam_bar,
                set_beam_bar,
            ),
        };
        let Row { label, min, max, text, .. } = self;
        Tunable { name, label, group, rebuild, unit, min: *min, max: *max, desc: text, get, set }
    }

    /// What the car lacks for it.
    fn lacks(&self, car: &CarFile) -> Option<&'static str> {
        let p = car.params();
        let has = match self.sets {
            Law::TyrePressure(Axle::Front) => car.physics.tyres.iter().all(|t| t.front.pressure().is_some()),
            Law::TyrePressure(Axle::Rear) => car.physics.tyres.iter().all(|t| t.rear.pressure().is_some()),
            Law::CoilRate(Axle::Front) => p.front_coilover.spring_rate() > 0.0,
            Law::CoilRate(Axle::Rear) => p.rear_coilover.spring_rate() > 0.0,
            Law::TorsionRate(Axle::Front) => torsion_rate(&p.front.suspension).is_some(),
            Law::TorsionRate(Axle::Rear) => torsion_rate(&p.rear.suspension).is_some(),
            Law::BeamBar => p.rear.twist_beam().is_some(),
        };
        let want = match self.sets {
            Law::TyrePressure(_) => "an inflation law in each of its tyre sets",
            Law::CoilRate(_) => "coil springs there",
            Law::TorsionRate(_) => "torsion springs there",
            Law::BeamBar => "a twist beam at the rear",
        };
        (!has).then_some(want)
    }
}

/// One option of a car (`options`): a choice the driver makes about the car itself.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarOption {
    /// What it does.
    pub does: Role,
    /// The drawer row's name.
    pub label: String,
    /// `ShiftAssist` and `Roof`: their two choices, each with the drawer's hover text. (The
    /// others' are the palette's colours, the car's tyre sets and its engines.)
    #[serde(default)]
    pub choices: Vec<(String, String)>,
    /// The drawer's hover text over every choice of the others.
    #[serde(default)]
    pub hover: Option<String>,
    /// `Paint`: how many of the palette's first colours it can have (none: all).
    #[serde(default)]
    pub colours: Option<usize>,
    /// `Paint`: the colour unless another is chosen (none: the first).
    #[serde(default, deserialize_with = "colour")]
    pub colour: Option<usize>,
    /// `Tyres` and `Engine`: the car keeps the part from one choice of the car to the next; if
    /// not, the part is the setup's.
    #[serde(default)]
    pub kept: bool,
    /// Its key in `car.json` (none: not kept there).
    #[serde(default)]
    pub saved: Option<String>,
    /// The command-line flag that sets it for one run.
    #[serde(default)]
    pub flag: Option<Flag>,
}

/// What an option does (a car has at most one option of each).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Role {
    /// Who changes gear on a gearbox without synchromesh (`SimCar::shift_assist`): choice 0
    /// the car (assisted), 1 the driver.
    ShiftAssist,
    /// The tyre set fitted, of its file's.
    Tyres,
    /// The engine fitted, of its file's.
    Engine,
    /// The body's paint, a `vehicles::PALETTE` index (`CarKind::paint`).
    Paint,
    /// A roof that opens: choice 0 closed, 1 open (`car_view` draws it, the sunroof key
    /// moves it).
    Roof,
}

/// An option's command-line flag. A flag belongs to the car being driven when it has an
/// option with that flag, else to the first car that has one (`options::check_args`): two cars
/// may share a flag. The command line's table (`cli`) lists and checks every flag from here.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flag {
    /// With its two dashes.
    pub name: String,
    /// What `--help` calls its value (`NAME`, `STATE`); none: the flag alone sets the second
    /// choice.
    #[serde(default)]
    pub value: Option<String>,
    /// `Paint`: a colour's number is taken too.
    #[serde(default)]
    pub by_number: bool,
    /// What it does (lines of the help).
    pub about: String,
    /// What holds when the flag is not given.
    pub default: String,
    /// A whole example command line, without the leading `7m`.
    pub example: String,
}

/// The car's drives in the self-test (`cars::selftest`), each with what it is held to.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelfTest {
    pub launch: Launch,
    /// A gearbox without synchromesh: a change up with the assist, and one down refused.
    #[serde(default)]
    pub crash_gearbox: Option<CrashGearbox>,
    /// Up through all the gears.
    #[serde(default)]
    pub gears: Option<Gears>,
    pub slalom: Slalom,
    pub brake: Brake,
    #[serde(default)]
    pub circle: Option<Circle>,
    /// The speed bump at 30 km/h: where it starts (x) [m] and its time [s]. The kerb at walking
    /// pace comes after it.
    pub bump: (f64, f64),
    /// What the kerb's line says after the drive.
    #[serde(default)]
    pub kerb_note: String,
    /// The underbody's clearance is told over the bump and the kerb, and along a kerb strip.
    #[serde(default)]
    pub underbody: bool,
}

/// Three seconds at full throttle.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    /// Run twice, and against what (none: once).
    #[serde(default)]
    pub twice: Option<Twice>,
    /// The least speed at its end [m/s].
    pub least: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Twice {
    /// Without the traction aid, then with it.
    TractionAid,
    /// With the 4x4 lever out, then in.
    Transfer,
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrashGearbox {
    /// The engine's speed at the change up [rpm], and the one in second at the change down.
    pub up_at: f64,
    pub down_at: f64,
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gears {
    /// The engine's speed at each change up [rpm], the throttle, and the speed in top gear that
    /// ends it [km/h].
    pub up_at: f64,
    pub throttle: f64,
    pub top_kmh: f64,
}

/// A weave through the lot's cones.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slalom {
    /// The line's offset at the cones [m] and the speed held [m/s].
    pub offset: f64,
    pub speed: f64,
    /// The way before the first cone [m] and the time it has [s].
    pub run_up: f64,
    pub within: f64,
    /// The most lateral acceleration it may ask [g].
    #[serde(default)]
    pub most_g: Option<f64>,
    /// The rear wheels' camber is told.
    #[serde(default)]
    pub camber: bool,
}

/// A straight stop.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brake {
    /// Where it starts (x) [m], the speed it brakes from [km/h] and the time to reach it [s].
    pub from_x: f64,
    pub kmh: f64,
    pub within: f64,
    /// The shortest and the longest stop [m].
    pub stop: (f64, f64),
    #[serde(default)]
    pub locking: Locking,
}

/// What is told of the wheels that lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub enum Locking {
    #[default]
    Nothing,
    Which,
    /// Which, in what order and when.
    InOrder,
}

/// Round the lot's circle, 16 m out, the speed rising until the car leaves the line.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Circle {
    /// The speed at the start [m/s], its rise [m/s2] and the most.
    pub speed: (f64, f64, f64),
    pub top_gear: i32,
    pub watch: Watch,
    /// The least lateral acceleration it holds [g].
    pub least_g: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Watch {
    /// The inside rear tyre's height off the ground.
    InsideRearLift,
    /// The inside rear wheel's spin.
    InsideRearSpin,
    /// The tail: when it steps out, how far it rises, and the inside rear wheel's spin.
    Tail,
}

/// A palette colour by its name (`-` reads as `_`).
pub fn colour_named(name: &str) -> Option<usize> {
    let name = name.trim().replace('-', "_");
    PALETTE.iter().position(|(n, _)| *n == name)
}

fn colour<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    let name = String::deserialize(d)?;
    let known = || PALETTE.map(|(n, _)| n).join(", ");
    colour_named(&name)
        .map(Some)
        .ok_or_else(|| D::Error::custom(format!("\"{name}\" is no colour of the palette: {}", known())))
}

fn vehicle<'de, D: Deserializer<'de>>(d: D) -> Result<Option<VehicleKind>, D::Error> {
    let name = String::deserialize(d)?;
    let known = || VehicleKind::ALL.map(|k| k.name()).join(", ");
    VehicleKind::parse(&name)
        .map(Some)
        .ok_or_else(|| D::Error::custom(format!("\"{name}\" is no kind of parked vehicle: {}", known())))
}

/// The whole file, for its `game:`.
#[derive(serde::Deserialize)]
struct Whole {
    #[allow(dead_code)]
    format: serde::de::IgnoredAny,
    #[allow(dead_code)]
    physics: serde::de::IgnoredAny,
    game: Option<Game>,
}

impl Game {
    /// The game's part of a car's file, checked against its physics; the error says all that is
    /// wrong, a line for each fault.
    pub fn read(file: &str, text: &str, car: &CarFile) -> Result<Game, String> {
        let whole: Whole = m7_physics::car_file::notation()
            .from_str(text)
            .map_err(|e| format!("{file}, line {}: {}", e.span.start.line, e.code))?;
        let game = whole.game.ok_or_else(|| format!("{file}: no game: part (its name, cameras, sound)"))?;
        let faults: Vec<String> = game
            .faults(car)
            .into_iter()
            .map(|(word, what)| match line_of(text, &word) {
                Some(n) => format!("{file}, line {n}: {what}"),
                None => format!("{file}: {what}"),
            })
            .collect();
        if faults.is_empty() {
            Ok(game)
        } else {
            Err(faults.join("\n"))
        }
    }

    /// What is wrong, each with a word of the file by which its line is found.
    fn faults(&self, car: &CarFile) -> Vec<(String, String)> {
        let mut bad: Vec<(String, String)> = Vec::new();
        let mut say = |word: &str, what: String| bad.push((word.to_string(), what));
        if self.label.trim().is_empty() {
            say("label", "label: a car needs a name".into());
        }
        for id in self.engine_labels.keys().filter(|id| car.engine(id).is_none()) {
            say(id, format!("engine_labels: \"{id}\" is none of its engines"));
        }
        if !(self.speedometer.step > 0.0 && self.speedometer.to >= self.speedometer.step) {
            say("speedometer", "speedometer: step is above 0 and to is no less than it".into());
        }
        for part in self.model.needs.iter().filter(|p| !crate::model_contract::PARTS.contains(&p.as_str())) {
            say(part, format!("model: \"{part}\" is no part the game knows: {}", crate::model_contract::PARTS.join(", ")));
        }
        let common = crate::tuning::common_names();
        for name in self.hidden_rows.iter().chain(self.ranges.iter().map(|(n, ..)| n)) {
            if !common.contains(&name.as_str()) {
                say(name, format!("\"{name}\" is no common row of the drawer"));
            }
        }
        for (name, min, max) in self.ranges.iter().filter(|(_, min, max)| min >= max) {
            say(name, format!("ranges: \"{name}\" goes from {min} to {max}"));
        }
        for (i, r) in self.rows.iter().enumerate() {
            if r.min >= r.max {
                say(&r.label, format!("rows: \"{}\" goes from {} to {}", r.label, r.min, r.max));
            }
            if self.rows[..i].iter().any(|o| o.sets == r.sets) {
                say(&r.label, format!("rows: {:?} is there twice", r.sets));
            }
            if let Some(want) = r.lacks(car) {
                say(&r.label, format!("rows: {:?} needs {want}", r.sets));
            }
        }
        for (i, o) in self.options.iter().enumerate() {
            let before = &self.options[..i];
            for why in o.faults(car) {
                say(&o.label, format!("options: \"{}\": {why}", o.label));
            }
            if before.iter().any(|b| b.does == o.does) {
                say(&o.label, format!("options: {:?} is there twice", o.does));
            }
            if o.saved.is_some() && before.iter().any(|b| b.saved == o.saved) {
                say(&o.label, format!("options: \"{}\" is saved under another's key", o.label));
            }
            if let Some(f) = o.flag.as_ref().filter(|f| before.iter().any(|b| b.flag.as_ref().is_some_and(|g| g.name == f.name))) {
                say(&f.name, format!("options: {} is there twice", f.name));
            }
        }
        if self.self_test.as_ref().is_some_and(|t| t.launch.twice == Some(Twice::Transfer)) && car.params().drive.transfer.is_none() {
            say("self_test", "self_test: it has no 4x4 lever".into());
        }
        if self.self_test.as_ref().is_some_and(|t| t.crash_gearbox.is_some()) && car.params().driveline.crash_box.is_none() {
            say("self_test", "self_test: its gearbox has synchromesh".into());
        }
        bad
    }
}

impl CarOption {
    fn faults(&self, car: &CarFile) -> Vec<String> {
        let mut bad = Vec::new();
        let two = matches!(self.does, Role::ShiftAssist | Role::Roof);
        let part = matches!(self.does, Role::Tyres | Role::Engine);
        if two != (self.choices.len() == 2) || (!two && !self.choices.is_empty()) {
            bad.push("choices: ShiftAssist and Roof have two, the others none of their own".into());
        }
        if self.does != Role::Paint && (self.colours.is_some() || self.colour.is_some()) {
            bad.push("colours and colour are a Paint's".into());
        }
        if self.colours.is_some_and(|n| n == 0 || n > PALETTE.len()) {
            bad.push(format!("colours: 1 to {}", PALETTE.len()));
        } else if self.colour.is_some_and(|c| c >= self.colours.unwrap_or(PALETTE.len())) {
            bad.push("colour: it is none of its colours".into());
        }
        if self.kept && !part {
            bad.push("kept: Tyres' and Engine's".into());
        }
        if self.saved.as_deref() == Some("car") {
            bad.push("saved: \"car\" is the car chosen".into());
        }
        if part && !self.kept && (self.saved.is_some() || self.flag.is_some()) {
            bad.push("a part that is not kept is the setup's: neither saved nor a flag's".into());
        }
        if self.does == Role::ShiftAssist && car.params().driveline.crash_box.is_none() {
            bad.push("its gearbox has synchromesh".into());
        }
        if let Some(f) = &self.flag {
            let word = f.name.strip_prefix("--").unwrap_or("");
            if word.is_empty() || !word.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                bad.push(format!("flag \"{}\": two dashes, then small letters", f.name));
            } else if crate::cli::is_the_games(&f.name) {
                bad.push(format!("flag {} is one of the game's own", f.name));
            }
            if f.value.is_none() && !two {
                bad.push(format!("flag {}: it needs a value", f.name));
            }
        }
        bad
    }
}

/// The line, from 1, on which a word stands first (as a string or a field's name).
fn line_of(text: &str, word: &str) -> Option<usize> {
    let (quoted, field) = (format!("\"{word}\""), format!("{word}:"));
    let lines = || text.lines().map(|l| l.trim_start()).enumerate().filter(|(_, l)| !l.starts_with("//"));
    // (The game's part comes after the physics, which may have the same words.)
    let from = lines().find(|(_, l)| l.starts_with("game:")).map_or(0, |(n, _)| n);
    let mut after = lines().skip_while(|(n, _)| *n < from);
    after.find(|(_, l)| l.contains(&quoted) || l.starts_with(&field)).map(|(n, _)| n + 1)
}
