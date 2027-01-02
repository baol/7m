//! What a car can do on its tyres, for the driver of a gamepad or a finger (`controls::Grip`): its
//! best cornering, the slide it can hold and the brake pedal at which a second wheel locks, worked out from the car as it is
//! fitted, the ground under its wheels and what they carry. Read from the physics alone.

use crate::controls::{Drive, Grip};
use m7_physics::driveline::{DiffKind, RearValve, TransferPlace};
use m7_physics::soil::RUBBER_ON_LOAM;
use m7_physics::terrain::Ground;
use m7_physics::tyre::{Slide, TyreParams};
use m7_physics::Car;

/// Of the hardest cornering both axles hold, the share that counts as the car's best (assumed: at
/// the peak itself the slip angle has no end).
const OF_THE_PEAK: f64 = 0.98;
/// The slip ratio past which a wheel is on its way to locking (assumed: well past the tyres'
/// peaks, 0.07 to 0.1).
const LOCKING: f64 = -0.25;
/// The least pedal a second wheel is said to lock at (assumed: with two wheels in the air the car
/// still brakes a little).
const LEAST_LOCK: f64 = 0.03;

/// The time in which the foot follows the grip as it grows [s] (assumed, and held by the scripted
/// stops, `pad_drive_tests`). It eases off at once.
const FOLLOWS_S: f64 = 0.06;
/// In a bend, a wheel that carries less than this share of the car's weight does not count for the second lock (a
/// choice, set beside what the inner rear wheel carries as it locks there, 0 to 7 %: `pad_drive_tests`). It hangs as the
/// car leans and dives, locks at next to no pedal, and would keep the other three from braking.
const HANGS: f64 = 0.07;

/// How far past its best a tyre's side force is read for a slide [rad] (a choice: 25 degrees, in the middle of the slides the cars hold).
const FAR_OUT: f64 = 0.436;
/// How much faster the driven wheels turn than the car goes in a steady slide (assumed).
const FASTER: f64 = 1.15;
/// The speed under which the engine's pull is not reckoned higher [m/s] (a choice: that of the slowest slide that is caught).
const SLOWEST: f64 = 3.0;
/// The longest a spin of the wheels counts [s] (a choice: what the tail does later cannot be told from what it does now).
const LONGEST_SPIN_S: f64 = 1.5;

/// The grip of one car, kept from tick to tick.
#[derive(Clone, Debug, Default)]
pub struct CarGrip {
    /// What the car's own figures were worked out from (`fitted`).
    fitted: Option<[f64; 15]>,
    now: Grip,
}

impl CarGrip {
    pub fn now(&self) -> Grip {
        self.now
    }

    /// A tick of `dt` seconds later: the second lock follows a growing grip about two thirds of
    /// the way in `FOLLOWS_S`. The car's own figures are worked out when it is fitted otherwise than
    /// the last time. (`handbrake`: it is pulled. `bend`: the driver steers. A car that brakes straight may pull
    /// aside by itself, il Camoscio with 0.45 g: no force on it tells the two apart.)
    pub fn feel(&mut self, car: &Car, handbrake: bool, bend: bool, dt: f64) {
        let fitted = Some(fitted(car));
        if self.fitted != fitted {
            self.fitted = fitted;
            self.now = own_figures(car);
        }
        (self.now.drive, self.now.slide_g) = steady_slide(car, &self.now);
        self.now.drives_rear = drives(car).0;
        self.now.spins_s = spins_s(car);
        let (was, is) = (self.now.second_lock, second_lock(car, handbrake, bend));
        self.now.second_lock = is.min(was + (is - was) * (dt / FOLLOWS_S).min(1.0));
    }
}

/// The front and the rear axle: its tyre, its load [N], its track [m].
fn axles(car: &Car) -> [(&TyreParams, f64, f64); 2] {
    let (p, l) = (car.params(), car.info().design_loads);
    [
        (&p.tyre_front, l[0] + l[1], p.track_front),
        (&p.tyre_rear, l[2] + l[3], p.track_rear),
    ]
}

/// What a car's own figures hang on, to know when it was fitted otherwise: its loads, its height, its
/// wheelbase and tracks, how hard it is to turn, and its tyres' side force at a few loads and angles.
fn fitted(car: &Car) -> [f64; 15] {
    let (p, i) = (car.params(), car.info());
    let [a, b, c, d] = i.design_loads;
    let [[f, g, h], [r, s, t]] = axles(car).map(|(t, w, _)| {
        [(0.5 * w, 0.03), (0.5 * w, 0.2), (w, 0.1)].map(|(fz, a)| t.steady(fz, 0.0, a, 0.0).fy)
    });
    let (front, rear) = (p.track_front, p.track_rear);
    let (long, turn) = (p.wheelbase, yaw_inertia(car));
    [
        a, b, c, d, i.cg.y, long, turn, front, rear, f, g, h, r, s, t,
    ]
}

/// The cornering [g] of an axle at the slip angle `a` [rad], its outer wheel carrying `dz` [N]
/// more than its half of the load.
fn axle_g(t: &TyreParams, load: f64, dz: f64, a: f64) -> f64 {
    let wheels = [0.5 * load + dz, (0.5 * load - dz).max(1.0)];
    let side = wheels.map(|fz| t.steady(fz, 0.0, a, 0.0).fy.abs());
    side.iter().sum::<f64>() / load
}

/// How hard the car is to turn about its mass centre [kg m²]: the body's own figure, and the wheels and axles as points at the
/// wheels' places. (Assumed: each of the four carries the same share of them, and they have no inertia of their own.)
fn yaw_inertia(car: &Car) -> f64 {
    let (p, i) = (car.params(), car.info());
    let off = i.sprung_cg - i.cg;
    let body = i.sprung_inertia[(1, 1)] + i.sprung_mass * (off.x * off.x + off.z * off.z);
    let half = 0.5 * p.wheelbase;
    let wheels = [(half, p.track_front), (-half, p.track_rear)]
        .map(|(x, track)| 0.5 * i.unsprung_mass * ((x - i.cg.x).powi(2) + 0.25 * track * track));
    body + wheels[0] + wheels[1]
}

/// The figures that are the car's own: its best cornering, that of the axle that gives up first.
fn own_figures(car: &Car) -> Grip {
    let height = car.info().cg.y;
    // The slip angle [rad] at which an axle holds this cornering, if it can. (All of an axle's load
    // goes over by its own roll moment: the anti-roll bars are left out.)
    let need = |(t, load, track): (&TyreParams, f64, f64), g: f64| {
        let dz = load * g * height / track;
        let mut angles = (1..600).map(|n| f64::from(n) * 0.0005);
        angles.find(|a| axle_g(t, load, dz, *a) >= g)
    };
    let axles = axles(car);
    let (mut lo, mut hi) = (0.05, 3.0);
    for _ in 0..12 {
        let g = 0.5 * (lo + hi);
        if axles.iter().all(|x| need(*x, g).is_some()) {
            lo = g;
        } else {
            hi = g;
        }
    }
    let best_g = OF_THE_PEAK * lo;
    let [front, rear] = axles.map(|x| need(x, best_g).unwrap_or(0.0).to_degrees());
    let (i, wheelbase) = (car.info(), car.params().wheelbase);
    let [front_n, rear_n] = axles.map(|(_, load, _)| load);
    let front_m = wheelbase * rear_n / (front_n + rear_n);
    // (The force at the best over the angle it takes: the tyres' stiffness over all the slip that countersteering takes off them.
    // At the best itself it has none left.)
    let stiff = front_n * best_g / front.to_radians().max(0.01);
    let side = stiff / i.total_mass;
    let turns = stiff * front_m / yaw_inertia(car);
    Grip {
        best_g,
        slip_deg: front - rear,
        rear_deg: rear,
        front_m,
        side,
        turns,
        slide_g: 0.0,
        drive: Drive::default(),
        drives_rear: false,
        spins_s: 0.0,
        // (Eased off to what holds in the same tick.)
        second_lock: 1.0,
    }
}

/// What a wheel that turns holds of its load `fz` [N] on this ground.
/// (On soft ground its shear strength, tread on soil and rubber on soil by their shares, as the physics takes it:
/// `m7_physics::soil`. On loose gravel a wheel that turns holds less than a locked one, and it is to turn.)
fn mu_turning(under: &Ground, tyre: &TyreParams, fz: f64) -> f64 {
    let scale = under.mu_for(tyre.mux);
    match under.soil {
        Some(s) => {
            let rubber = RUBBER_ON_LOAM * (1.0 - tyre.tread_soil);
            (tyre.tread_soil + rubber) * s.phi.tan()
        }
        None if under.slide == Slide::Ploughs && fz > 0.0 => {
            let turning = tyre.steady_on(fz, LOCKING, 0.0, 0.0, scale, under.slide, -LOCKING);
            turning.fx.abs() / fz
        }
        None => tyre.mu_x(fz) * scale,
    }
}

/// Whether the engine drives the rear wheels now, and whether it drives all four.
fn drives(car: &Car) -> (bool, bool) {
    let d = &car.params().drive;
    let all = car.transfer_engaged() || d.centre.is_some();
    (all || d.driven_axle == 1, all)
}

/// How long the driven wheels go on spinning once the throttle is shut [s]: what they turn faster than the car goes, over what the
/// ground's pull slows them by, the engine in gear turning with them. At most `LONGEST_SPIN_S`. (The engine's own braking is left out: straight on a
/// wet road la Scheggia's wheels stop in half of it.)
fn spins_s(car: &Car) -> f64 {
    let (p, t, (_, all)) = (car.params(), car.telemetry(), drives(car));
    let axle = p.drive.driven_axle;
    let wheels = if all { 0..4 } else { 2 * axle..2 * axle + 2 };
    let n = wheels.len() as f64;
    let (radius, wheel) = match axle {
        0 => (p.tyre_front.radius, p.driveline.wheel_inertia_front),
        _ => (p.tyre_rear.radius, p.driveline.wheel_inertia_rear),
    };
    let rolling = t.speed.abs() / radius;
    let (mut faster, mut pull) = (-rolling, 0.0);
    for w in &t.wheels[wheels] {
        // (Their mean: in a bend the outer ones roll faster and the inner ones slower.)
        faster += w.spin_speed.abs() / n;
        pull += w.fx.max(0.0);
    }
    let gear = car.gearbox().gear;
    let low = match car.transfer_place() {
        TransferPlace::Low4 => p.drive.transfer.as_ref().and_then(|t| t.low_range),
        _ => None,
    };
    let ratio = p.driveline.overall_ratio(gear).unwrap_or(0.0) * low.map_or(1.0, |l| l.ratio);
    let inertia = p.engine.inertia * ratio * ratio + n * wheel;
    if pull > 0.0 {
        (faster.max(0.0) * inertia / (pull * radius)).min(LONGEST_SPIN_S)
    } else {
        0.0
    }
}

/// What the rear wheels pull in a steady slide (`Drive`), and the cornering left in it [g].
///
/// The engine turns at the speed the wheels have as they begin to spin (`FASTER`), in the gear the car is in. (Assumed: all four driven wheels pull
/// alike; the load goes over to the outer wheels by the rear axle's own roll moment.)
fn steady_slide(car: &Car, own: &Grip) -> (Drive, f64) {
    let (t, p) = (car.telemetry(), car.params());
    let [(_, front_n, _), (tyre, rear_n, track)] = axles(car);
    let half = 0.5 * rear_n;
    // (The ground under the rear wheel that holds less.)
    let [(a, mu_a), (b, mu_b)] = [2, 3].map(|i: usize| {
        let at = &t.wheels[i].contact;
        let under = car.terrain().ground_near(at.x, at.z, at.y);
        (under, mu_turning(&under, tyre, half))
    });
    let (under, mu) = if mu_b < mu_a { (b, mu_b) } else { (a, mu_a) };
    let best = own.rear_deg.to_radians();
    let side = |a| axle_g(tyre, rear_n, 0.0, a);
    // (On rigid ground a tyre's force falls off past its best; on loose ground it stays.)
    let kept = match under.slide {
        Slide::Falls if under.soil.is_none() => side(best + FAR_OUT).min(side(best)) / side(best),
        _ => 1.0,
    };
    let g = own.best_g * kept * mu / tyre.mu_x(half);
    let (rear, all) = drives(car);
    if !rear {
        return (Drive::default(), g);
    }
    // What the inner wheel holds, and what the differential lets the two pull with it.
    let inner = (half - rear_n * g * car.info().cg.y / track).max(0.0);
    let inner = inner * mu_turning(&under, tyre, inner.max(1.0));
    let (d, l) = (&p.drive, &p.driveline);
    let of_rear = match (&d.centre, &d.transfer) {
        (Some(c), _) if d.driven_axle == 0 => &c.drive,
        (_, Some(t)) if d.driven_axle == 0 => &t.drive,
        _ => &d.drive,
    };
    let pair = match of_rear.diff {
        DiffKind::Open => 2.0 * inner,
        DiffKind::ClutchLsd => (inner + l.lsd_preload / tyre.radius) / (0.5 - l.lsd_ramp).max(0.05),
        DiffKind::TorqueSensing { bias, .. } => (1.0 + bias) * inner,
    };
    let pull = pair.min(mu * rear_n) * if all { 2.0 } else { 1.0 };
    let v = t.speed.abs().max(SLOWEST);
    // (The front tyres' drag in the bend, and the air's.)
    let front = front_n * g * (own.rear_deg + own.slip_deg).to_radians().tan();
    let needs = front + 0.5 * p.aero.rho * p.aero.cda * v * v;
    let of = rear_n * g;
    let ratio = l
        .overall_ratio(car.gearbox().gear.max(1))
        .unwrap_or(0.0)
        .abs();
    let turns = v * FASTER / tyre.radius * ratio;
    let gives = std::array::from_fn(|tenth| {
        let filled = p.engine.pedal_to_manifold(0.1 * tenth as f64, turns);
        (p.engine.torque(turns, filled, 1.0) * ratio * l.efficiency_indirect / tyre.radius / of)
            .max(0.0)
    });
    let drive = Drive {
        holds: pull / of,
        gives,
        needs: needs / of,
    };
    (drive, g)
}

/// The pedal at which a second wheel would lock now: by what each wheel carries, what its
/// cornering takes of its grip, and the ground under it. A wheel that is locking counts as locked.
/// The wheels a pulled handbrake holds are the hand's: the foot goes by the others. In a bend it goes by those that do
/// not hang, as long as there are two: over a crest every wheel hangs, and then all of them count.
fn second_lock(car: &Car, handbrake: bool, bend: bool) -> f64 {
    let (t, p, ground) = (car.telemetry(), car.params(), car.terrain());
    let weight: f64 = car.info().design_loads.iter().sum();
    let foots = |i: &usize| !(handbrake && i / 2 == p.brakes.handbrake_axle);
    let carries = |i: &usize| foots(i) && t.wheels[*i].fz >= HANGS * weight;
    let bend = bend && (0..4).filter(carries).count() > 1;
    let mut pedals: [f64; 4] = std::array::from_fn(|i| {
        if !foots(&i) || (bend && !carries(&i)) {
            return 1.0;
        }
        let w = &t.wheels[i];
        let (tyre, max) = if i < 2 {
            (&p.tyre_front, p.brakes.front_max)
        } else {
            (&p.tyre_rear, p.brakes.rear_max)
        };
        if t.speed.abs() > 3.0 && w.kappa * t.speed.signum() < LOCKING {
            return 0.0;
        }
        let under = ground.ground_near(w.contact.x, w.contact.z, w.contact.y);
        let mu = mu_turning(&under, tyre, w.fz);
        let left = ((mu * w.fz).powi(2) - w.fy * w.fy).max(0.0).sqrt();
        let full = left * tyre.radius / max.max(1.0);
        match &p.brakes.rear_valve {
            Some(v) if i > 1 => {
                pedal_before(v, full, 0.5 * (t.wheels[2].travel + t.wheels[3].travel))
            }
            _ => full,
        }
    });
    pedals.sort_by(f64::total_cmp);
    pedals[1].clamp(LEAST_LOCK, 1.0)
}

/// The pedal at which the valve in the rear line lets this part `passed` of its full pressure on, the rear wheels at their mean
/// `travel` [m]: `RearValve::passed` the other way round.
fn pedal_before(v: &RearValve, passed: f64, travel: f64) -> f64 {
    let cut_in = (v.cut_in + v.cut_in_per_travel * travel).max(0.0) / v.line;
    if passed <= cut_in {
        passed
    } else {
        // (A limiter lets nothing more on: no pedal is enough.)
        cut_in + (passed - cut_in) / v.share.max(1e-6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_physics::standing::Standing;

    /// The valve's own law gives back what was asked for, below its cut-in and above it, for a fixed one and one that
    /// feels the load.
    #[test]
    fn the_pedal_before_a_rear_valve() {
        for (share, per_travel) in [(0.4, 0.0), (0.4, 20e6), (1.0, 0.0)] {
            let v = RearValve {
                line: 10e6,
                cut_in: 2e6,
                share,
                cut_in_per_travel: per_travel,
            };
            for travel in [-0.5, -0.05, 0.0, 0.03] {
                for passed in [0.0, 0.1, 0.2, 0.32, 0.5] {
                    let pedal = pedal_before(&v, passed, travel);
                    let back = v.passed(pedal, travel);
                    assert!(
                        (back - passed).abs() < 1e-12,
                        "{passed} at {travel}: {back}"
                    );
                }
            }
        }
        let limiter = RearValve {
            line: 10e6,
            cut_in: 2e6,
            share: 0.0,
            cut_in_per_travel: 0.0,
        };
        assert!(pedal_before(&limiter, 0.3, 0.0) > 1.0);
    }

    /// The slide a car can hold: none without driven rear wheels, more on a wet road than on a dry one and less the faster, and
    /// far more for la Scheggia, with her power and her locking differential, than for la Paciosa.
    #[test]
    fn the_slide_a_car_can_hold() {
        use crate::cars::CarKind;
        let holds = |key: &str, kmh: f64, mu: f64| {
            let kind = CarKind::parse(key).unwrap();
            let mut car = crate::road_eval::flat_car(&kind.params(), kmh);
            let ground = m7_physics::Flat {
                height: 0.0,
                mu_scale: mu,
            };
            car.set_terrain(std::sync::Arc::new(ground));
            let own = own_figures(&car);
            let d = steady_slide(&car, &own).0;
            let out = (d.holds.min(d.gives[10]) - d.needs).clamp(0.0, 1.0).asin();
            (out.to_degrees() - own.rear_deg).max(0.0)
        };
        for key in ["lepre", "codamozza", "camoscio"] {
            assert_eq!(holds(key, 50.0, 1.0), 0.0, "{key}");
        }
        let [slow, fast, wet] = [(50.0, 1.0), (120.0, 1.0), (50.0, 0.7)];
        let [slow, fast, wet] = [slow, fast, wet].map(|(v, mu)| holds("scheggia", v, mu));
        let weak = holds("paciosa", 50.0, 1.0);
        println!(
            "HOLDS {slow:.0} at 50, {fast:.0} at 120 km/h, {wet:.0} wet; la Paciosa {weak:.0} deg"
        );
        assert!(fast < slow - 3.0 && slow < wet - 10.0 && weak < 0.5 * slow);
        assert!(slow > 25.0 && slow < 40.0, "{slow:.0}");
    }

    /// The time the wheels go on spinning, against a start at full throttle with the throttle then shut: no less than they take, and no more than two and
    /// a half times as long. Without the engine's own inertia it falls short.
    #[test]
    fn the_wheels_spin_on_as_long_as_reckoned() {
        let kind = crate::cars::CarKind::Scheggia;
        let mut car = crate::road_eval::flat_car(&kind.params(), 15.0);
        car.set_terrain(std::sync::Arc::new(m7_physics::Flat {
            height: 0.0,
            mu_scale: 0.5,
        }));
        let press = |car: &mut Car, throttle: f64| {
            let c = m7_physics::Controls {
                throttle,
                ..Default::default()
            };
            car.step(0.001, &c);
        };
        (0..800).for_each(|_| press(&mut car, 1.0));
        let (said, spun) = (spins_s(&car), car.telemetry().wheels[2].kappa);
        let mut took = 0.0;
        while car.telemetry().wheels[2].kappa > 0.1 && took < 5.0 {
            press(&mut car, 0.0);
            took += 0.001;
        }
        println!("SPINS slip {spun:.2}: {said:.2} s reckoned, {took:.2} s");
        assert!(spun > 0.5, "{spun:.2}");
        assert!(
            said > took && said < 2.5 * took,
            "{said:.2} and {took:.2} s"
        );
    }

    /// How hard each car is to turn, against the one worked out part by part for it standing without its driver, who sits near
    /// the middle and adds little. (Printed: the figures that catch a slide.)
    #[test]
    fn the_cars_turn_as_hard_as_their_parts_say() {
        let files = crate::car_files::read();
        let mut wrong = Vec::new();
        for kind in crate::cars::CarKind::all() {
            let car = crate::road_eval::flat_car(&kind.params(), 80.0);
            let (own, of) = (own_figures(&car), yaw_inertia(&car));
            let info = car.info();
            let front = (info.design_loads[0] + info.design_loads[1])
                / info.design_loads.iter().sum::<f64>();
            println!(
                "TURNS {}: {:.0} kg, {front:.3} in front, {of:.0} kg m2, rear {:.1} deg, front axle {:.3} m, side {:.1}, turns {:.1}",
                kind.key(),
                info.total_mass,
                own.rear_deg,
                own.front_m,
                own.side,
                own.turns
            );
            let parts = Standing::of(&files.iter().find(|c| c.key == kind.key()).unwrap().file);
            if (of / parts.yaw_inertia - 1.0).abs() > 0.1 {
                wrong.push(format!(
                    "{}: {of:.0}, by its parts {:.0}",
                    kind.key(),
                    parts.yaw_inertia
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The valve is in the limit: with the front brakes out of the way, a slippery road and a valve that cuts in early, the
    /// second lock is the pedal at which the physics' own rear torque uses up the second rear wheel's grip, and a car
    /// without the valve comes to it sooner.
    #[test]
    fn the_second_lock_reckons_with_the_rear_valve() {
        const SLIPPERY: f64 = 0.3;
        for kind in crate::cars::CarKind::all() {
            let lock = |valve: Option<RearValve>| {
                let mut p = kind.params();
                (p.brakes.front_max, p.brakes.rear_max) = (1.0, 3000.0);
                p.brakes.rear_valve = valve;
                let mut car = crate::road_eval::flat_car(&p, 80.0);
                car.set_terrain(std::sync::Arc::new(m7_physics::Flat {
                    height: 0.0,
                    mu_scale: SLIPPERY,
                }));
                let lock = second_lock(&car, false, false);
                let [.., l, r] = &car.telemetry().wheels;
                let tyre = &p.tyre_rear;
                let grip = |w: &m7_physics::WheelTelemetry| {
                    tyre.mu_x(w.fz) * SLIPPERY * w.fz * tyre.radius
                };
                let torque = p.brakes.rear_torque(lock, 0.5 * (l.travel + r.travel));
                let holds = grip(l).max(grip(r));
                assert!(
                    lock < 1.0 && (torque / holds - 1.0).abs() < 0.01,
                    "{}: {torque:.0} Nm at {lock:.2} of the pedal, the wheel holds {holds:.0}",
                    kind.key()
                );
                lock
            };
            let valve = RearValve {
                line: 1.0,
                cut_in: 0.02,
                share: 0.5,
                cut_in_per_travel: 0.5,
            };
            let (with, without) = (lock(Some(valve)), lock(None));
            assert!(
                with > 1.2 * without,
                "{}: {with:.2}, {without:.2}",
                kind.key()
            );
        }
    }
}
