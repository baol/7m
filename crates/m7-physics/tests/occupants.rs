//! Who sits in front (`m7_physics::occupants`): the default occupants give every car's
//! existing parameters to the bit; a passenger adds 75 kg on the seat beside the driver,
//! which the springs are not set for, so the car sags and leans; a driver on the other seat
//! is the mirror image; the race trim refuses a passenger. Every test prints its numbers
//! (`-- --nocapture`).

use m7_physics::cars::{bus, city_car, cup_hatchback as cup, hatchback_4x4 as hatch, roadster, saloon};
use m7_physics::frame::{FrameDef, FrameModel};
use m7_physics::nalgebra::Vector3;
use m7_physics::occupants::{NoPassengerSeat, OCCUPANT_KG};
use m7_physics::{Car, CarParams, Controls, Occupants, Seat};

struct Case {
    name: &'static str,
    default: Occupants,
    /// The existing constructor and the one that takes occupants.
    old: fn() -> CarParams,
    new: fn(Occupants) -> CarParams,
}

/// Every car that takes a passenger (the cup hatchback in its road trim).
const CASES: [Case; 6] = [
    Case { name: "roadster", default: roadster::DEFAULT_OCCUPANTS, old: roadster::params, new: roadster::params_for },
    Case { name: "city car", default: city_car::DEFAULT_OCCUPANTS, old: city_car::params, new: city_car::params_for },
    Case { name: "hatchback 4x4", default: hatch::DEFAULT_OCCUPANTS, old: hatch::params, new: hatch::params_for },
    Case { name: "saloon", default: saloon::DEFAULT_OCCUPANTS, old: saloon::params, new: saloon::params_for },
    Case { name: "cup hatchback (road)", default: cup::DEFAULT_OCCUPANTS, old: cup::road_trim, new: cup::road_trim_for },
    Case { name: "bus", default: bus::DEFAULT_OCCUPANTS, old: bus::params, new: bus::params_for },
];

/// Equal to the bit: `{:?}` prints an f64 with the digits that give it back exactly (and
/// the sign of a zero).
fn assert_same(a: &impl std::fmt::Debug, b: &impl std::fmt::Debug, what: &str) {
    assert!(format!("{a:?}") == format!("{b:?}"), "{what}: not the same");
}

/// Whether a mass's label is a driver's (not the seat's).
fn is_driver(label: &str) -> bool {
    label.contains("driver") && !label.contains("seat")
}

/// Mass [kg] and mass centre [m] of a list of lumped masses.
fn centre<'a>(f: &FrameDef, list: impl Iterator<Item = &'a (usize, f64, String)>) -> (f64, Vector3<f64>) {
    let (mut m, mut s) = (0.0, Vector3::zeros());
    for (n, kg, _) in list {
        m += kg;
        s += f.nodes[*n] * *kg;
    }
    (m, s / m)
}

/// The driver's mass and mass centre, from the frame's shares.
fn driver(f: &FrameDef) -> (f64, Vector3<f64>) {
    centre(f, f.masses.iter().filter(|m| is_driver(&m.2)))
}

/// +1 for the right seat, -1 for the left (Z is right).
fn side(s: Seat) -> f64 {
    match s {
        Seat::Left => -1.0,
        Seat::Right => 1.0,
    }
}

/// The node's name on the other side.
fn mirrored(name: &str) -> String {
    if let Some(b) = name.strip_suffix("_l") {
        format!("{b}_r")
    } else if let Some(b) = name.strip_suffix("_r") {
        format!("{b}_l")
    } else {
        name.to_string()
    }
}

/// Roll of the body, positive right side down [rad] (as the cars' own rest tests).
fn roll(car: &Car) -> f64 {
    (-(car.chassis_pose().rotation * Vector3::z()).y).asin()
}

#[test]
fn default_occupants_give_the_existing_parameters() {
    for c in &CASES {
        assert!(!c.default.passenger, "{}", c.name);
        let p = (c.new)(c.default);
        assert_same(&p, &(c.old)(), c.name);
        assert!(p.body.frame.aboard.is_empty(), "{}", c.name);
    }
    assert_eq!(roadster::DEFAULT_OCCUPANTS.driver, Seat::Right);
    for d in [city_car::DEFAULT_OCCUPANTS, hatch::DEFAULT_OCCUPANTS, saloon::DEFAULT_OCCUPANTS, cup::DEFAULT_OCCUPANTS, bus::DEFAULT_OCCUPANTS] {
        assert_eq!(d.driver, Seat::Left);
    }
    // `CarParams`' own constructors.
    assert_same(&CarParams::roadster_for(roadster::DEFAULT_OCCUPANTS), &CarParams::roadster(), "roadster");
    assert_same(&CarParams::city_car_for(city_car::DEFAULT_OCCUPANTS), &CarParams::city_car(), "city car");
    assert_same(&CarParams::hatchback_4x4_for(hatch::DEFAULT_OCCUPANTS), &CarParams::hatchback_4x4(), "hatchback 4x4");
    assert_same(&CarParams::saloon_for(saloon::DEFAULT_OCCUPANTS), &CarParams::saloon(), "saloon");
    assert_same(&CarParams::bus_for(bus::DEFAULT_OCCUPANTS), &CarParams::bus(), "bus");
    assert_same(&CarParams::cup_hatchback_for(cup::DEFAULT_OCCUPANTS).unwrap(), &CarParams::cup_hatchback(), "cup hatchback");
    // The builders with tyres and pressures.
    for t in city_car::TyreSet::ALL {
        let d = city_car::DEFAULT_OCCUPANTS;
        assert_same(&city_car::params_with_tyres_for(t, d), &city_car::params_with_tyres(t), t.name());
        assert_same(&city_car::params_with_for(t, 1.3, 1.7, d), &city_car::params_with(t, 1.3, 1.7), t.name());
    }
    for t in hatch::TyreSet::ALL {
        assert_same(&hatch::params_with_tyres_for(t, hatch::DEFAULT_OCCUPANTS), &hatch::params_with_tyres(t), t.name());
    }
    for trim in [cup::Trim::Road, cup::Trim::Cup] {
        let d = cup::DEFAULT_OCCUPANTS;
        for t in cup::TyreSet::ALL {
            assert_same(&cup::params_with_for(trim, t, 1.8, 2.0, d).unwrap(), &cup::params_with(trim, t, 1.8, 2.0), "cup hatchback");
        }
        assert_same(&cup::body_for(trim, d).unwrap(), &cup::body(trim), "cup hatchback body");
        assert_same(&cup::frame_for(trim, d).unwrap(), &cup::frame(trim), "cup hatchback frame");
    }
    // The bodies and frames alone.
    assert_same(&roadster::body_for(roadster::DEFAULT_OCCUPANTS), &roadster::body(), "roadster body");
    assert_same(&roadster::frame_for(roadster::DEFAULT_OCCUPANTS), &FrameDef::roadster(), "roadster frame");
    assert_same(&city_car::body_for(city_car::DEFAULT_OCCUPANTS), &city_car::body(), "city car body");
    assert_same(&city_car::frame_for(city_car::DEFAULT_OCCUPANTS), &city_car::frame(), "city car frame");
    assert_same(&hatch::body_for(hatch::DEFAULT_OCCUPANTS), &hatch::body(), "hatchback 4x4 body");
    assert_same(&hatch::frame_for(hatch::DEFAULT_OCCUPANTS), &hatch::frame(), "hatchback 4x4 frame");
    assert_same(&saloon::body_for(saloon::DEFAULT_OCCUPANTS), &saloon::body(), "saloon body");
    assert_same(&saloon::frame_for(saloon::DEFAULT_OCCUPANTS), &saloon::frame(), "saloon frame");
    assert_same(&bus::body_for(bus::DEFAULT_OCCUPANTS), &bus::body(), "bus body");
    assert_same(&bus::frame_for(bus::DEFAULT_OCCUPANTS), &bus::frame(), "bus frame");
}

/// The drivers' masses at their nodes as they were before occupants were data (written out
/// here a second time): the default path keeps them, in order.
#[test]
fn default_drivers_are_the_written_ones() {
    let shares = [("SB_l", 0.13), ("TM", 0.24), ("TF", 0.03), ("BM_l", 0.47), ("AM_l", 0.13)];
    // A row of `MASS_ITEMS` puts a node without a side in as two halves.
    let rows = |kg: f64| -> Vec<(String, f64)> {
        let mut v = Vec::new();
        for (n, s) in shares {
            if n.ends_with("_l") {
                v.push((n.to_string(), kg * s));
            } else {
                v.push((n.to_string(), kg * s * 0.5));
                v.push((n.to_string(), kg * s * 0.5));
            }
        }
        v
    };
    let own = |l: &[(&str, f64)]| -> Vec<(String, f64)> { l.iter().map(|(n, kg)| (n.to_string(), *kg)).collect() };
    let want = [
        (
            "roadster",
            roadster::frame(),
            own(&[
                ("CB_r", 6.0), ("MB_r", 6.0), ("BB_r", 6.0), ("AB_r", 6.0), ("BM_r", 12.0), ("AT_r", 12.0), ("BT_r", 10.0), ("CU_r", 9.0),
                ("MT_r", 4.0), ("HT_r", 4.0),
            ]),
        ),
        ("city car", city_car::frame(), own(&[("SB_l", 20.0), ("TM", 20.0), ("TF", 3.0), ("BM_l", 25.0), ("AM_l", 7.0)])),
        ("hatchback 4x4", hatch::frame(), own(&[("SB_l", 10.0), ("TM", 18.0), ("TF", 2.0), ("BM_l", 35.0), ("AM_l", 10.0)])),
        ("saloon", saloon::frame(), rows(75.0)),
        ("cup hatchback (road)", cup::frame(cup::Trim::Road), rows(75.0)),
        ("cup hatchback (race)", cup::frame(cup::Trim::Cup), rows(80.0)),
        ("bus", bus::frame(), own(&[("SE_l", 75.0)])),
    ];
    for (name, f, w) in want {
        let got: Vec<(String, f64)> = f.masses.iter().filter(|m| is_driver(&m.2)).map(|m| (f.names[m.0].clone(), m.1)).collect();
        assert_same(&got, &w, name);
    }
}

#[test]
fn a_passenger_is_75_kg_on_the_seat_beside_the_driver() {
    assert_eq!(OCCUPANT_KG, 75.0);
    for c in &CASES {
        for driver_seat in [Seat::Left, Seat::Right] {
            let alone = (c.new)(Occupants::driver_only(driver_seat));
            let two = Occupants::driver_only(driver_seat).with_passenger();
            let p = (c.new)(two);
            let seat = two.passenger_seat().unwrap();
            assert_eq!(seat, driver_seat.other());
            let f = &p.body.frame;
            // The masses before stay as they are: no item, no remainder, no shell share moves.
            assert_same(&f.masses, &alone.body.frame.masses, c.name);
            assert!(f.aboard.iter().all(|m| m.2 == "passenger"), "{}", c.name);
            let (m, at) = centre(f, f.aboard.iter());
            let (md, d) = driver(f);
            println!(
                "{} (driver {driver_seat:?}): driver {md:.1} kg at x {:+.3} y {:.3} z {:+.3} m, passenger {m:.1} kg at x {:+.3} y {:.3} z {:+.3} m",
                c.name, d.x, d.y, d.z, at.x, at.y, at.z
            );
            assert!((m - OCCUPANT_KG).abs() < 1e-9 && (md - OCCUPANT_KG).abs() < 1e-9, "{} {m} {md}", c.name);
            // The driver's place, mirrored.
            assert!((at - Vector3::new(d.x, d.y, -d.z)).norm() < 1e-9, "{}", c.name);
            assert!(at.z * side(seat) > 0.1, "{}", c.name);
        }
    }
    // No passenger in the itemisations.
    assert!(saloon::MASS_ITEMS.iter().chain(bus::MASS_ITEMS).all(|it| it.label != "passenger"));
    assert!(cup::MASS_ITEMS.iter().all(|it| it.label != "passenger"));
    // The remainders are the closing sums they were (each car's published mass less what
    // is itemised), one driver in them.
    let items: f64 = saloon::MASS_ITEMS.iter().map(|it| it.kg).sum();
    assert_eq!(saloon::remainder(), 1130.0 + 75.0 - items - saloon::BODY_IN_WHITE - 2.0 * saloon::FRONT_CORNER_MASS - saloon::REAR_AXLE_MASS);
    let items: f64 = bus::MASS_ITEMS.iter().map(|it| it.kg).sum();
    assert_eq!(bus::remainder(), 1150.0 - items - bus::BODY_IN_WHITE - 2.0 * bus::FRONT_CORNER_MASS - 2.0 * bus::REAR_HALF_AXLE_MASS);
    let items: f64 = cup::MASS_ITEMS.iter().filter(|it| it.road).map(|it| it.kg).sum();
    assert_eq!(cup::remainder(), 1025.0 + 75.0 - items - cup::BODY_IN_WHITE - 2.0 * cup::FRONT_CORNER_MASS - 2.0 * cup::REAR_HALF_MASS);
}

/// A car at rest with a passenger, against the same car without: the springs are set for
/// the driver alone (same loads, same preloads), so the car sinks and leans to the
/// passenger's side.
#[test]
fn a_passenger_sinks_and_leans_the_car_at_rest() {
    let g = 9.81;
    for c in &CASES {
        let base = Car::new((c.new)(c.default));
        // Without a passenger the rest state is the existing car's, to the bit.
        assert!(base.state() == Car::new((c.old)()).state(), "{}: rest state", c.name);
        let two = c.default.with_passenger();
        let car = Car::new((c.new)(two));
        assert_eq!((base.fault(), car.fault()), (None, None), "{}", c.name);
        let (a, b) = (base.info(), car.info());
        let right = side(two.passenger_seat().unwrap());

        // Mass and mass centre.
        assert!((b.total_mass - a.total_mass - OCCUPANT_KG).abs() < 1e-6, "{}: {} kg", c.name, b.total_mass - a.total_mass);
        assert!((b.cg.z - a.cg.z) * right > 0.005, "{}: centre {} -> {}", c.name, a.cg.z, b.cg.z);
        // The springs' setting does not know the passenger; nor does the frame's stiffness.
        for w in 0..4 {
            assert!((b.design_loads[w] / a.design_loads[w] - 1.0).abs() < 1e-9, "{}: design load {w}", c.name);
            assert!((b.spring_preload[w] / a.spring_preload[w] - 1.0).abs() < 1e-9, "{}: preload {w}", c.name);
        }
        assert_eq!(a.torsional_stiffness, b.torsional_stiffness, "{}", c.name);
        // The ground carries the car.
        let fz: f64 = car.telemetry().wheels.iter().map(|w| w.fz).sum();
        assert!((fz / (b.total_mass * g) - 1.0).abs() < 0.01, "{}: {fz} N", c.name);

        // Sag at mid-wheelbase, by hand: the passenger's weight shared between the axles by
        // where they sit, each axle's share over its two wheels' rates in series with their
        // tyres'. Left out: friction, the bars' and the leaf's coupling across the axle, the
        // frame's own flexibility.
        let x = (b.cg.x * b.total_mass - a.cg.x * a.total_mass) / OCCUPANT_KG;
        let p = car.params();
        let front = 0.5 + x / p.wheelbase;
        let k = |axle: usize| 1.0 / (1.0 / a.wheel_rate[axle] + 1.0 / p.tyre(axle).k_radial);
        let hand = 0.5 * OCCUPANT_KG * g * (front / (2.0 * k(0)) + (1.0 - front) / (2.0 * k(1)));
        let sag = base.chassis_pose().translation.vector.y - car.chassis_pose().translation.vector.y;
        let lean = roll(&car) - roll(&base);
        println!(
            "{}: passenger at x {x:+.3} m ({:.0} % front); sag {:.2} mm (by hand {:.2}), lean {:+.3} deg (right side down), alone {:+.3} deg",
            c.name,
            100.0 * front,
            1e3 * sag,
            1e3 * hand,
            lean.to_degrees(),
            roll(&base).to_degrees()
        );
        assert!(sag > 0.001, "{}: sag {sag}", c.name);
        assert!(lean * right > 0.0005, "{}: lean {lean}", c.name);
        // Wide: the hand figure leaves out what is listed above (set before the first run).
        assert!((0.6..1.3).contains(&(sag / hand)), "{}: sag {sag} against {hand}", c.name);
    }
}

/// A set-up change that rebuilds the car does not level the passenger away.
#[test]
fn a_rebuild_keeps_the_passengers_sag_and_lean() {
    let d = saloon::DEFAULT_OCCUPANTS;
    let change = |p: &mut CarParams| p.front.static_camber_deg -= 0.5;
    let base = {
        let mut p = saloon::params_for(d);
        change(&mut p);
        Car::new(p)
    };
    let mut car = Car::new(saloon::params_for(d.with_passenger()));
    let before = roll(&car);
    let mut p = car.params().clone();
    change(&mut p);
    assert!(car.needs_rebuild(&p));
    car.apply_params(p).unwrap();
    let hold = Controls { brake: 1.0, handbrake: 1.0, ..Default::default() };
    for _ in 0..2000 {
        car.step(0.001, &hold);
    }
    assert_eq!(car.fault(), None);
    assert!((car.info().total_mass - base.info().total_mass - OCCUPANT_KG).abs() < 1e-6);
    for w in 0..4 {
        assert!((car.info().design_loads[w] / base.info().design_loads[w] - 1.0).abs() < 1e-9, "wheel {w}");
    }
    let sag = base.chassis_pose().translation.vector.y - car.chassis_pose().translation.vector.y;
    println!("after a camber change: sag {:.2} mm, lean {:+.3} deg (before the change {:+.3})", 1e3 * sag, roll(&car).to_degrees(), before.to_degrees());
    assert!(sag > 0.001, "{sag}");
    assert!(roll(&car) - roll(&base) > 0.0005, "{}", roll(&car));
    // A passenger getting in is itself a rebuild.
    assert!(base.needs_rebuild(&{
        let mut p = saloon::params_for(d.with_passenger());
        change(&mut p);
        p
    }));
}

#[test]
fn a_driver_on_the_other_seat_is_the_mirror_image() {
    let race = Case { name: "cup hatchback (race)", default: cup::DEFAULT_OCCUPANTS, old: cup::params, new: |o| cup::params_for(o).unwrap() };
    for c in CASES.iter().chain([&race]) {
        let p = (c.new)(c.default);
        let q = (c.new)(Occupants::driver_only(c.default.driver.other()));
        let (f, h) = (&p.body.frame, &q.body.frame);
        assert_eq!(f.masses.len(), h.masses.len(), "{}", c.name);
        // Same masses with the same labels in the same order; the driver's nodes (and the
        // race car's one seat's) mirrored, all others where they were.
        let mut moved = 0.0;
        for (a, b) in f.masses.iter().zip(&h.masses) {
            assert_eq!((a.1.to_bits(), &a.2), (b.1.to_bits(), &b.2), "{}", c.name);
            if is_driver(&a.2) || a.2.starts_with("race seat") {
                assert_eq!(mirrored(&f.names[a.0]), h.names[b.0], "{}: {}", c.name, a.2);
                moved += a.1 * f.nodes[a.0].z;
            } else {
                assert_eq!(a.0, b.0, "{}: {}", c.name, a.2);
            }
        }
        let (d, e) = (driver(f).1, driver(h).1);
        assert!((e - Vector3::new(d.x, d.y, -d.z)).norm() < 1e-12, "{}", c.name);
        // The whole sprung mass: its lateral moment changes by twice what moved, the rest
        // of its centre stays.
        let fm = |p: &CarParams| FrameModel::new(p.body.frame.clone(), &p.frame_params, 0, p.flex_cap_hz);
        let (m, n) = (fm(&p), fm(&q));
        println!("{}: sprung centre z {:+.4} m, driver on the other seat {:+.4} m", c.name, m.cg.z, n.cg.z);
        assert!((m.mass - n.mass).abs() < 1e-6, "{}", c.name);
        assert!((n.mass * n.cg.z - m.mass * m.cg.z + 2.0 * moved).abs() < 1e-6, "{}", c.name);
        assert!((m.cg.x - n.cg.x).abs() < 1e-9 && (m.cg.y - n.cg.y).abs() < 1e-9, "{}", c.name);
    }
}

#[test]
fn the_race_trim_refuses_a_passenger() {
    use cup::{Trim, TyreSet, SLICK_PRESSURE};
    assert!(cup::takes_passenger(Trim::Road) && !cup::takes_passenger(Trim::Cup));
    assert_eq!(cup::front_seats(Trim::Cup), &[cup::DEFAULT_OCCUPANTS.driver]);
    assert_eq!(cup::front_seats(Trim::Road).len(), 2);
    for driver in [Seat::Left, Seat::Right] {
        let two = Occupants::driver_only(driver).with_passenger();
        assert_eq!(cup::params_for(two).err(), Some(NoPassengerSeat));
        assert_eq!(CarParams::cup_hatchback_for(two).err(), Some(NoPassengerSeat));
        assert_eq!(cup::params_with_for(Trim::Cup, TyreSet::Slick, SLICK_PRESSURE, SLICK_PRESSURE, two).err(), Some(NoPassengerSeat));
        assert_eq!(cup::body_for(Trim::Cup, two).err(), Some(NoPassengerSeat));
        assert_eq!(cup::frame_for(Trim::Cup, two).err(), Some(NoPassengerSeat));
        assert!(cup::frame_for(Trim::Road, two).is_ok());
        assert!(cup::params_for(Occupants::driver_only(driver)).is_ok());
    }
}

/// The driver's mass centre as the shares give it, for the two cars whose comment states
/// the centre that was intended. By hand from the node coordinates (kg × m over 75 kg; Z is
/// right, the driver on the left):
///
/// City car: SB_l 20 kg at (-0.300, 0.200, -0.640), TM 20 at (-0.300, 0.180, 0), TF 3 at
/// (0.550, 0.180, 0), BM_l 25 at (-0.300, 0.800, -0.630), AM_l 7 at (0.550, 0.550, -0.630).
/// - x: (-0.300 × 65 + 0.550 × 10) / 75 = -14.0 / 75 = -0.187 m;
/// - y: (4.00 + 3.60 + 0.54 + 20.00 + 3.85) / 75 = 31.99 / 75 = 0.427 m;
/// - z: -(12.80 + 15.75 + 4.41) / 75 = -32.96 / 75 = -0.439 m.
///
/// Hatchback 4x4: SB_l 10 kg at (-0.250, 0.220, -0.700), TM 18 at (-0.250, 0.220, 0), TF 2
/// at (0.700, 0.220, 0), BM_l 35 at (-0.250, 0.850, -0.660), AM_l 10 at (0.700, 0.600,
/// -0.670).
/// - x: (-0.250 × 63 + 0.700 × 12) / 75 = -7.35 / 75 = -0.098 m;
/// - y: (2.20 + 3.96 + 0.44 + 29.75 + 6.00) / 75 = 42.35 / 75 = 0.565 m;
/// - z: -(7.00 + 23.10 + 6.70) / 75 = -36.80 / 75 = -0.491 m.
///
/// Band: 10 mm on each axis.
#[test]
fn driver_centre_from_the_shares() {
    for (name, f, hand, intent) in [
        ("city car", city_car::frame(), Vector3::new(-0.187, 0.427, -0.439), Vector3::new(-0.20, 0.50, -0.27)),
        ("hatchback 4x4", hatch::frame(), Vector3::new(-0.098, 0.565, -0.491), Vector3::new(-0.10, 0.57, -0.35)),
    ] {
        let (m, c) = driver(&f);
        println!(
            "{name}: driver {m:.1} kg, centre from the shares x {:+.3} y {:.3} z {:+.3} m (intent x {:+.2} y {:.2} z {:+.2})",
            c.x, c.y, c.z, intent.x, intent.y, intent.z
        );
        assert!((c - hand).amax() < 0.010, "{name}: {c:?}");
        // Further outboard than intended, as the cars' comments say.
        assert!(c.z < intent.z - 0.05, "{name}: {}", c.z);
    }
}
