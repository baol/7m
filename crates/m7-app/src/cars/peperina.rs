//! The cup hatchback: the five-door front-drive supermini of about 2000 prepared for club
//! circuit racing (`m7_physics::cars::peperina`), drawn from its file
//! (`car_view::Body::File`), its bare cabin with it (a race seat, a cage, a rev counter with
//! shift lights). Its options: its tyres and engine, which it keeps from one choice of it to
//! the next (`Holder::Kept`), and its livery.

use super::options::{self, CarOption, Choices, Flag, FlagHelp, Holder, Role, Saved};
use super::{Axle, CarCamera, CarDef, CarKind, EngineVoice, TyreSets, LookBack};
use crate::vehicles::VehicleKind;
use m7_physics::cars::peperina::{self as ch, TyreSet};
use m7_physics::tyre::TyreParams;
use m7_physics::CarParams;

mod selftest;

pub static DEF: CarDef = CarDef {
    kind: CarKind::Peperina,
    key: "peperina",
    label: "la Peperina",
    params: CarParams::peperina,
    engines: &[("1.6c", "1.6 cup / 130 bhp"), ("1.6f", "1.6 free intake / 168 bhp")],
    engine: |code| match code {
        "1.6c" => Some(m7_physics::cars::peperina::cup_engine()),
        "1.6f" => Some(m7_physics::cars::peperina::cup_engine_free_intake()),
        _ => None,
    },
    engine_hint: "\"1.6c\" (cup, 130 bhp) or \"1.6f\" (free intake, 168 bhp)",
    tyre_sets: Some(TyreSets {
        keys: TYRE_KEYS,
        name: |i| TyreSet::ALL[i].name(),
        on: |p| set_index(set_of(&p.tyre_front)),
        fit: fit_tyres,
    }),
    // A low car: the chase camera a little lower than the hatchback's. The driver sits on
    // the left in a race seat, low and back: the eyes about 1.05 m off the ground under
    // the 1.34 m roof (helmet clear of the cage's roof bars), about 0.5 m behind the
    // steering wheel's centre: the file's `camera_forward`, [-0.21, 1.08, -0.36] in the
    // model's frame, on the car at rest on its slicks (the file's `m7_chassis_origin`).
    camera: || CarCamera {
        chase_back: 6.3,
        chase_up: 2.1,
        chase_look: 0.8,
        chase_ahead: 2.0,
        eye: [-0.131043, 1.073646, -0.36],
        // (The seated driver's figures, more than a harnessed driver in a bucket seat
        // could turn: a liberty, so that the view back is of use; an assumption.)
        look_back: LookBack::SEATED,
    },
    // Top speed about 213 km/h on the cup engine (power-limited; fifth reaches about 226
    // at the limiter).
    speedo: (240.0, 40.0),
    // The race four on a free tubular exhaust: the roadster's open-pipe hardness and more
    // (a rasp on load), louder, more induction noise through the single throttle; firing
    // evenly (no half order).
    voice: EngineVoice {
        orders: [0.55, 0.36, 0.24, 0.0],
        edge: 3.6,
        hiss: 0.30,
        volume: 0.21,
        pulse: 0.0,
    },
    wheel_turn: super::wheel_turn_from_rack,
    autodrive_full_lock: None,
    setups_subdir: Some("peperina"),
    builtin_setups: &[],
    body: crate::car_view::Body::File(Some(VehicleKind::Peperina)),
    // (Its livery option's.)
    paint: None,
    drawn_tyre: Some(drawn_tyre),
    // (The front wheels it drives.)
    traction_axle: Axle::Front,
    tunables,
    // (Its radial rates are its pressures', `tuning::pressure_tunables`.)
    hidden_tunables: &[],
    // (The race car's rear-line valve puts over 90 % of the braking in front:
    // `m7_physics::cars::peperina::CUP_REAR_VALVE`.)
    tunable_ranges: &[("brakes.bias", 0.70, 0.98)],
    options: &[
        CarOption {
            label: "Tyres",
            role: Role::Tyres,
            choices: Choices::TyreSets,
            hover: Some("fit this set to all four wheels at its usual pressures (saved for the next run, kept in a saved setup)"),
            wrap: false,
            default: 0,
            holder: Holder::Kept,
            saved: Some(Saved {
                key: "peperina_tyres",
                write: |v| serde_json::json!(TYRE_KEYS[v % TYRE_KEYS.len()]),
                read: |v| v.as_str().and_then(tyres_by_key),
            }),
            flag: Some(Flag::Value {
                name: "--tyres",
                value: "SET",
                parse: tyres_by_key,
                names: options::tyre_set_keys,
                help: FlagHelp {
                    about: "La Peperina's tyres this run.",
                    default: "as last fitted (slick)",
                    example: "--car peperina --tyres road",
                },
            }),
        },
        CarOption {
            label: "Engine",
            role: Role::Engine,
            choices: Choices::Engines,
            hover: Some("swap the engine (the engine key does the same; saved for the next run)"),
            wrap: false,
            default: 0,
            holder: Holder::Kept,
            saved: Some(Saved {
                key: "peperina_engine",
                write: |v| serde_json::json!(DEF.engines[v % DEF.engines.len()].0),
                read: |v| v.as_str().and_then(engine_index),
            }),
            flag: Some(Flag::Value {
                name: "--engine",
                value: "CODE",
                parse: engine_index,
                names: options::engine_codes,
                help: FlagHelp {
                    about: "La Peperina's engine this run: the cup engine or the free intake.",
                    default: "as last fitted (1.6c)",
                    example: "--car peperina --engine 1.6f",
                },
            }),
        },
        CarOption {
            label: "Livery",
            role: Role::Paint,
            choices: Choices::Palette(crate::vehicles::PALETTE.len()),
            hover: None,
            wrap: true,
            default: PEPERINA_LIVERY,
            holder: Holder::Store,
            saved: Some(Saved {
                key: "peperina_livery",
                write: options::write_palette_name,
                read: |v| {
                    v.as_str()
                        .and_then(|n| crate::vehicles::PALETTE.iter().position(|(p, _)| *p == n))
                },
            }),
            flag: Some(Flag::Value {
                name: "--livery",
                value: "COLOUR",
                parse: livery_by_name,
                names: |_| options::palette_names(crate::vehicles::PALETTE.len()),
                help: FlagHelp {
                    about: "La Peperina's livery this run: a palette colour by name or number\n\
                            (0 to 15; a larger number goes round again), the colour of the body.",
                    default: "the livery last chosen in the drawer (red)",
                    example: "--car peperina --livery sea-blue",
                },
            }),
        },
    ],
    selftest: Some(selftest::cases),
};

/// The cup hatchback's livery unless another is chosen: red and white.
const PEPERINA_LIVERY: usize = 2;

/// One of its tyre sets by key, by index.
fn tyres_by_key(key: &str) -> Option<usize> {
    crate::tuning::tyres_by_key(CarKind::Peperina, key).map(|s| s.index)
}

/// One of its engines by code (`1.6c`, `1.6f`), by index.
fn engine_index(code: &str) -> Option<usize> {
    DEF.engines.iter().position(|(c, _)| *c == code.trim())
}

/// A livery by palette index or name (`vehicles::palette_index`; `-` reads as `_`).
pub fn livery_by_name(name: &str) -> Option<usize> {
    crate::vehicles::palette_index(&name.trim().replace('-', "_"))
}

/// The tyre its wheels are drawn as: (radius, section width) [m] of the set on its front
/// axle (slick or road).
fn drawn_tyre(p: &CarParams) -> (f64, f64) {
    let width = match set_of(&p.tyre_front) {
        TyreSet::Road => ch::ROAD_WIDTH,
        TyreSet::Slick => ch::SLICK_WIDTH,
    };
    (p.tyre_front.radius, width)
}

// Its tyres: two sets (`m7_physics::cars::peperina::TyreSet`), each with its own
// pressure law.

/// The sets' keys, in `TyreSet::ALL`'s order.
const TYRE_KEYS: &[&str] = &["slick", "road"];

fn set_index(set: TyreSet) -> usize {
    TyreSet::ALL.iter().position(|s| *s == set).unwrap_or(0)
}

/// Which set a tyre is of (their radii differ; no tunable changes it).
fn set_of(t: &TyreParams) -> TyreSet {
    if (t.radius - ch::ROAD_RADIUS).abs() < 1e-6 {
        TyreSet::Road
    } else {
        TyreSet::Slick
    }
}

/// Fit set `i`: every tyre setting of both axles goes to that set's own values at its
/// usual pressures (a slick and a road tyre run at different ones), the rims' bottoming
/// with the tyre's section. Nothing when the set is already on.
fn fit_tyres(p: &mut CarParams, i: usize) {
    let set = TyreSet::ALL[i];
    if set_of(&p.tyre_front) == set {
        return;
    }
    let (f, r) = set.tyres();
    let rim = ch::params_with(ch::Trim::Cup, set, ch::SLICK_PRESSURE, ch::SLICK_PRESSURE).rim;
    p.tyre_front = f;
    p.tyre_rear = r;
    p.rim = rim;
}

/// Its tyres' pressure law (`tuning::pressure_tunables`).
struct Pressure;

impl crate::tuning::PressureLaw for Pressure {
    /// The pressure [bar], from the radial rate (`slick_k_radial`, `k_radial`: the inverse
    /// of each set's law).
    fn pressure(t: &TyreParams) -> f64 {
        match set_of(t) {
            // (Both laws are straight lines in the pressure: read back from two points.)
            TyreSet::Slick => {
                let k0 = ch::slick_k_radial(0.0);
                (t.k_radial - k0) / (ch::slick_k_radial(1.0) - k0)
            }
            TyreSet::Road => t.k_radial / ch::k_radial(1.0, ch::ROAD_WIDTH, ch::ROAD_RADIUS),
        }
    }

    /// What the pressure sets in its model (radial rate, cornering stiffness and the
    /// carcass' side rate, rolling resistance) follows by the set's own laws
    /// (`m7_physics::cars::peperina::slick_tyre`, `road_tyre`).
    fn inflate(t: &mut TyreParams, bar: f64) {
        let old = Self::pressure(t);
        if old <= 0.0 || bar <= 0.0 {
            return;
        }
        let (k, exponent) = match set_of(t) {
            TyreSet::Slick => (ch::slick_k_radial(bar), 0.3),
            TyreSet::Road => (ch::k_radial(bar, ch::ROAD_WIDTH, ch::ROAD_RADIUS), 0.4),
        };
        let f = ch::pressure_factor(bar, old, exponent);
        t.k_radial = k;
        t.ky1 *= f;
        t.carcass_ky *= f;
        t.rolling_resistance *= ch::pressure_factor(bar, old, -0.4);
    }
}

/// Its own tunables: its tyre pressures and the bar inside its twist beam.
fn tunables() -> Vec<crate::tuning::Tunable> {
    use crate::tuning::{Group, Tunable};
    let mut v = crate::tuning::pressure_tunables::<Pressure>();
    v.push(Tunable {
        name: "rear.beam_bar_mm",
        label: "Rear bar in the beam",
        group: Group::RollAlignment,
        rebuild: true,
        unit: "mm",
        min: 0.0,
        max: 32.0,
        desc: "Diameter of the solid anti-roll bar welded inside the rear twist beam (0: the plain beam). The beam's own torsion is already a rear anti-roll bar; the bar adds to it as the fourth power of its diameter (the default bar about quadruples it). More: less rear grip, more turn-in and lift-off rotation, the inside rear wheel goes light sooner. Geometry change: brief hitch.",
        get: bar_mm,
        set: set_bar_mm,
    });
    v
}

/// The diameter [mm] of the twist beam's welded-in anti-roll bar, read back from the
/// beam's torsion rate (`m7_physics::cars::peperina::bar_rate`: a solid bar the
/// beam's length; 0: none, the plain beam).
fn bar_mm(p: &CarParams) -> f64 {
    use m7_physics::params::Suspension;
    match &p.rear.suspension {
        Suspension::TwistBeam(t) => {
            let extra = (t.torsion_rate - ch::beam_torsion_rate()).max(0.0);
            1000.0 * (extra / ch::bar_rate(1.0, ch::BEAM_LENGTH)).powf(0.25)
        }
        _ => 0.0,
    }
}

fn set_bar_mm(p: &mut CarParams, mm: f64) {
    use m7_physics::params::Suspension;
    if let Suspension::TwistBeam(t) = &mut p.rear.suspension {
        t.torsion_rate =
            ch::beam_torsion_rate() + ch::bar_rate(mm.max(0.0) / 1000.0, ch::BEAM_LENGTH);
    }
}
