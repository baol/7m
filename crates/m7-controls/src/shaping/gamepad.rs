//! The gamepad: its stick (and a finger on the screen) as a steering angle, its triggers as pedals.
//! Each is one curve times an end. The stick's end is the angle of the car's best cornering at the speed
//! driven with the aids on, and a share of full lock that falls with the speed with them off; a
//! centred stick is a straight wheel. Countersteering is the player's, and with the aids on and the tick set on
//! the gamepad's page the steering does it too: the stick and the throttle say how far the tail may come out (`wished`), the stick's push down or up takes the nose further in or out (`meant`), the steering holds the car
//! there and catches what is further (`caught`), and with a tick of its own the throttle is eased where the steering alone cannot (`gas_ceiling`). The brake's end is the
//! whole pedal, or with the aids on just under a second locked wheel. The figures on the gamepad's
//! page are data (`ControllerSettings`), the `settings` of the controller's device file
//! (`assets/controls/controller.json`). (The touch layer's finger and its pedals go through
//! the same laws on the same figures; what the finger has of its own is in `touch`.)

use super::rate::{hand_rate_for, towards, RiseFall};
use super::{Aids, RawInput};
use crate::{figures, CarSide, Grip};
use m7_files::data_file::FileError;
use std::sync::OnceLock;

/// Aids on: the least the whole stick adds to the angle of the bend itself for the tyres' slip [deg].
/// For the cars that lose the rear first, whose own difference is near nothing or below it (a choice).
const LEAST_SLIP: f64 = 1.0;
/// The time the hands take for half a turn of the steering wheel [s]: the only delay. It is 780 deg/s, what drivers keep up for a second, about
/// as long as from one slide into the other: four test drivers in a double lane change at the limit reached 608 to 963 deg/s over a whole second, 790 in the mean, and
/// 822 to 1340 over half of one (Forkenbrock and Elsasser, "An Assessment of Human Driver Steering Capability", DOT HS 809 875, 2005, table 5.4).
const HALF_TURN_S: f64 = 0.23;
/// How far up or down the steering stick counts as not meant, of its travel: a thumb that holds it over to one side strays. (Measured in a drive
/// with a real gamepad on 2 January 2027: with the stick over to one side, for 108 s, it was under 0.39 up or down for 99 % of the time.)
const STRAYS: f64 = 0.4;
/// Over how much of the travel past that the stick's place on the circle comes to count (a choice: so that nothing jumps).
const COMES_IN: f64 = 0.1;
/// The slowest the car goes, its nose ahead, for a slide to be caught [m/s]. (A choice: at a walk the tyres creep, and their slip angle
/// says nothing about a slide.)
const SLOWEST: f64 = 3.0;

/// How long before the slide there will be the wheels start against it [s]. (A choice: a driver who knows the car feels the tail go before it is
/// past its best. Without it 71 of 408 short pulls at the handbrake turn a car round, with it 29, and 136 of 1,768 drives with the throttle held open, with it 85. La Peperina,
/// landing across her way, swings 7 degrees to the other side with it, 2 without.)
const EARLY_S: f64 = 0.1;
/// Of full lock, the share kept for catching a slide that is held: the rest may steer against it while it is held. (A choice, the same for every
/// car: with half kept a slide is held 4 to 10 degrees further out, but 44 of 408 short pulls at the handbrake turn a car round and not 29.)
const KEPT_LOCK: f64 = 0.75;
/// How long a pull at the handbrake is a slide of the car's and not the driver's turning round [s]. (A choice, over the longest
/// of the short pulls in a recorded drive, 0.65 s.)
const PULL_S: f64 = 0.7;
/// The throttle that such a pull counts as. (A choice: the tail comes out without the engine, and nothing holds it there.)
const PULL_ASKS: f64 = 0.5;
/// Over how many degrees past the slide asked for the throttle shuts [deg] (a choice).
const EASES_OVER: f64 = 5.0;
/// How a controller moves the controls. The figures are by feel, from trial drives with a real
/// gamepad on 30 December 2026, and named by their table, `figures::CONTROLLER`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControllerSettings {
    pub stick: StickLaw,
    pub throttle: Trigger,
    pub brake: Trigger,
}

/// The stick as a steering angle. Shares are in %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StickLaw {
    /// Aids off: what half the stick gives of the whole stick (50: a straight line).
    pub curve: f64,
    /// Aids off: what the whole stick gives of full lock up to `up_to`, and from `from` on; in
    /// between it falls in a straight line with the speed.
    pub most: f64,
    pub least: f64,
    /// [% of the car's top speed]
    pub up_to: f64,
    /// [% of the car's top speed]
    pub from: f64,
    /// Aids on: what half the stick gives of the whole stick, the car's best cornering.
    pub curve_aids: f64,
    /// Aids on: 1 if the steering catches a slide by itself (`caught`), 0 if not.
    pub catches: f64,
    /// Aids on, and the steering catching: how fast it turns the steering wheel, in every car [deg/s].
    ///
    /// 1.3 times `HALF_TURN_S`'s 783, a driver's over the second from one slide into the other. The factor is a choice, by feel in a drive with a
    /// real gamepad on 2 January 2027. In the same source the quickest driver reached 963 over a whole second: this is 6 % more, and as long as it takes. Over half a second
    /// drivers reached 822 to 1340 there.
    pub turns: f64,
    /// Aids on, and the steering catching: 1 if the throttle is eased too where the steering cannot hold the slide (`gas_ceiling`), 0 if it is all the driver's.
    pub eases: f64,
    /// The stick's travel at the centre that counts as none (the gamepad's alone).
    pub starts_at: f64,
}

impl ControllerSettings {
    /// The settings of a controller's file, `file` its name for the errors, by the gamepad's
    /// table (`figures::CONTROLLER`).
    pub fn from_text(file: &str, text: &str) -> Result<ControllerSettings, FileError> {
        figures::CONTROLLER.from_text(file, text)
    }

    /// The game's own settings.
    pub fn built_in() -> &'static ControllerSettings {
        static CONTROLLER: OnceLock<ControllerSettings> = OnceLock::new();
        CONTROLLER.get_or_init(|| figures::CONTROLLER.read_game())
    }
}

impl StickLaw {
    /// What the gamepad's stick counts for at `x`, -1..1: its travel past the start.
    pub fn travel(&self, x: f64) -> f64 {
        spread(x, self.starts_at / 100.0)
    }

    /// The power of the curve up to the end.
    pub fn power(&self, aids: Aids) -> f64 {
        let half = if aids.traction {
            self.curve_aids
        } else {
            self.curve
        };
        power_for(half / 100.0)
    }

    /// Aids off: what the whole stick gives at `speed`, in % of the car's top speed: in % of full
    /// lock.
    pub fn share_at(&self, speed: f64) -> f64 {
        let fast = (speed.abs() - self.up_to) / (self.from - self.up_to);
        self.most + (self.least - self.most) * fast.clamp(0.0, 1.0)
    }
}

/// The road wheels' angle at full lock [deg] (a rack set to nothing still has some).
fn full_lock(car: &CarSide) -> f64 {
    car.full_lock_deg.max(5.0)
}

/// The road-wheel angle [deg] of the car's best cornering at its speed: the angle of the bend
/// itself and what the front tyres slip more than the rear ones. At most full lock.
pub(super) fn reach(car: &CarSide) -> f64 {
    let v2 = (car.speed * car.speed).max(0.01);
    let bend = (car.wheelbase_m * car.grip.best_g * 9.81 / v2).to_degrees();
    (bend + car.grip.slip_deg.max(LEAST_SLIP)).min(full_lock(car))
}

/// The road-wheel angle [deg] of the whole stick with the aids off, at the car's speed.
pub(super) fn without_aids(car: &CarSide, k: &StickLaw) -> f64 {
    full_lock(car) * k.share_at(100.0 * car.speed / car.top_speed) / 100.0
}

/// `end` [deg] for travel on the side of `x`: against a slide further by the angle the tail is out.
/// At most full lock.
pub(super) fn opened(x: f64, end: f64, car: &CarSide) -> f64 {
    // (Backwards the slip angle has the other sign for the same side of the path.)
    let tail = car.rear_alpha.to_degrees() * car.speed.signum();
    let open = if x * tail < 0.0 { tail.abs() } else { 0.0 };
    (end + open).min(full_lock(car))
}

/// The road-wheel angle [deg] the stick asks for at travel `x`, -1..1. Against a slide its end is
/// further by the angle the tail is out, so that there is always opposite lock left.
pub fn stick_angle(x: f64, aids: Aids, car: &CarSide, k: &StickLaw) -> f64 {
    let end = if aids.traction {
        reach(car)
    } else {
        without_aids(car, k)
    };
    let end = opened(x, end, car);
    (end * x.abs().min(1.0).powf(k.power(aids))).copysign(x)
}

/// How far the front wheels turn against a slide by themselves [deg], past the angle the stick asks for; `side` is the one the tail is out on, or swings
/// to (`side`), `turned` how far the wheels have to turn back, `rate` how fast they turn [deg/s].
///
/// A driver who steadies a slide goes by how far the tail is out and how fast the car turns (the driver model of Edelmann,
/// Plöchl and Pfeffer, "Analysis of steady-state vehicle handling and driver behaviour at extreme driving conditions", 2011). Of all
/// such steering this is the one that takes the least, worked out on a car of two axles whose rear tyres are past their best (`shares`): a little
/// less than twice the slide, and a share of how fast it grows. Once the slide points the wheels along their path, where they stop pushing the
/// nose round; what is more turns it back.
///
/// It is worked out for hands that follow at once. These take time, so it goes by the slide there will be once the wheels can be
/// back: with much to turn back and the tail on its way in they start early, and where there would be none left they stay with the
/// stick. It never turns into a slide.
///
/// `wished` is the slide the driver asks for (`wished`). On the way to it the front tyres stay at their best into the bend, for as long as the tail, were the
/// wheels turned back from now on, would still stop short of it (`furthest`); the wheels turn back by as much as it would go too far. Once out the
/// wheels keep their direction along the path, which is what holds a car in a steady slide.
///
/// `at` is where the wheels are now [deg] and `back_s` how long the hands take to where the front tyres stop pushing the nose round [s].
fn caught(
    car: &CarSide,
    side: f64,
    wished: f64,
    (at, turned, rate, back_s): (f64, f64, f64, f64),
) -> f64 {
    let tail = car.rear_alpha.to_degrees() * side;
    let t = turned / rate + EARLY_S;
    let slide = if tail < 0.0 {
        swings_to(car, side, t)
    } else {
        slide_in(car, side, t)
    };
    if slide <= 0.0 {
        return 0.0;
    }
    let (of_slide, of_rate) = shares(car);
    let against = if wished > 0.0 {
        let held = (tail - car.grip.rear_deg).clamp(0.0, wished);
        held + of_slide * (furthest(car, side, at, rate, back_s) - wished).max(0.0)
    } else {
        of_slide * slide + of_rate * outwards(car, side)
    };
    -against.max(0.0) * side
}

/// How far past the rear tyres' best the tail still goes out on `side` [deg] if the hands now turn the wheels from `at` [deg] back to where the front tyres
/// stop pushing the nose round, as fast as `rate` [deg/s], and `EARLY_S` late; they take `back_s` for it [s].
///
/// Worked out on a car of two axles in steps of 20 ms. Each axle holds its share of the cornering left in a slide on this ground, all of it from its tyres' best
/// slip on and less before (assumed: as a quarter of a sine). The rear tyres slide where their slip points, forwards and sideways together, so the faster
/// the wheels spin the less is left sideways (assumed: as stiff both ways; the spin and the speed stay as they are now).
///
/// What the tyres do to the tail now is measured (`CarSide::tail_push`): by as much as the first step is off it the reckoning is put right, evenly less until the hands are
/// there (assumed).
fn furthest(car: &CarSide, side: f64, at: f64, rate: f64, back_s: f64) -> f64 {
    const STEP: f64 = 0.02;
    let (g, v, l) = (&car.grip, over_ground(car).max(SLOWEST), car.wheelbase_m);
    let (a, b) = (g.front_m, car.wheelbase_m - g.front_m);
    let holds = g.slide_g * 9.81 / l;
    let turns = g.turns / (g.side * a);
    let (best, front) = (
        g.rear_deg.to_radians(),
        (g.rear_deg + g.slip_deg).to_radians(),
    );
    let of = |x: f64| (std::f64::consts::FRAC_PI_2 * x.clamp(-1.0, 1.0)).sin();
    let (mut tail, mut yaw, mut wheel) = (
        car.rear_alpha * side,
        car.yaw_rate * side,
        (at * side).to_radians(),
    );
    let (lock, by) = (full_lock(car).to_radians(), rate.to_radians() * STEP);
    let mut most = tail;
    let (mut off, mut last) = (None, 0.0);
    for i in 0..75 {
        if f64::from(i) * STEP >= EARLY_S {
            let to = (l * yaw / v - tail).clamp(-lock, lock);
            wheel += (to - wheel).clamp(-by, by);
        }
        let pushes = holds * b * of((wheel + tail - l * yaw / v) / front);
        let x = tail.clamp(-1.5, 1.5).tan() / best.tan();
        let held = car.rear_wheels.map(|[spin, load]| {
            let slips = x.hypot(spin / best.tan()).max(1e-6);
            load * of(slips) * x / slips
        });
        let pulls = holds * a * (held[0] + held[1]);
        let turn = turns * (a * pushes - b * pulls);
        let own = yaw - (pushes + pulls) / v + b * turn / v;
        if i == 1 {
            off = Some(car.tail_push * side - (own - last) / STEP);
        }
        last = own;
        let t = f64::from(i) * STEP;
        let put = off.map_or(0.0, |o: f64| {
            o * (t.min(back_s) - 0.5 * t.min(back_s).powi(2) / back_s.max(STEP))
        });
        let out = own + put;
        yaw += turn * STEP;
        tail += out * STEP;
        most = most.max(tail);
        if tail > 1.5 || (out < 0.0 && f64::from(i) * STEP > EARLY_S && turn < 0.0) {
            break;
        }
    }
    most.to_degrees() - g.rear_deg
}

/// How fast the tail goes to `side` [deg/s].
fn outwards(car: &CarSide, side: f64) -> f64 {
    car.tail_rate.to_degrees() * side
}

/// How far past the rear tyres' best the tail will be out on `side` in `t` seconds [deg]. Until then it goes on as fast as now, and faster or slower by
/// what the tyres do to it now (`CarSide::tail_push`). (Assumed: that falls evenly to nothing by then, and so moves the tail
/// by a third of it times the time squared.)
fn slide_in(car: &CarSide, side: f64, t: f64) -> f64 {
    let push = car.tail_push.to_degrees() * side;
    let past = car.rear_alpha.to_degrees() * side - car.grip.rear_deg;
    past + outwards(car, side) * t + push * t * t / 3.0
}

/// How much further out the tail goes that now goes `out` [deg/s], until the grip of the rear tyres has stopped it [deg]: they pull it in with the cornering
/// the car has left in a slide, the front wheels along their path.
fn stops_in(car: &CarSide, out: f64) -> f64 {
    let (g, a) = (&car.grip, car.grip.front_m);
    // (The rear axle carries `a` of the wheelbase's share of the car and pulls `wheelbase - a` behind the mass centre; `turns` over `side` and `a` is
    // the car's mass over how hard it is to turn.)
    let force = g.slide_g * 9.81 * a / car.wheelbase_m;
    let pull = force * (car.wheelbase_m - a) * g.turns / (g.side * a);
    out.max(0.0).powi(2) / (2.0 * pull.to_degrees().max(1.0))
}

/// How far past the rear tyres' best the tail goes out on `side` when it swings there from the other one [deg], if the wheels hold it only in `t` seconds.
/// None where they are there before it is in line: then there is time yet.
///
/// Until it is in line the tyres push it on as they do now, the wheels still being turned against the old slide: so it is fastest in the middle. From
/// there it goes on as fast until the wheels are there, and then as far as the grip lets it (`stops_in`).
fn swings_to(car: &CarSide, side: f64, t: f64) -> f64 {
    let back = -car.rear_alpha.to_degrees() * side;
    let (out, push) = (outwards(car, side), car.tail_push.to_degrees() * side);
    let squared = out * out + 2.0 * push * back;
    if back <= 0.0 || out <= 0.0 || squared <= 0.0 {
        return f64::NEG_INFINITY;
    }
    let fastest = squared.sqrt();
    let in_line = 2.0 * back / (out + fastest);
    if t < in_line {
        return f64::NEG_INFINITY;
    }
    fastest * (t - in_line) + stops_in(car, fastest) - car.grip.rear_deg
}

/// How far past the rear tyres' best the driver wants the tail out [deg], on `side`: the stick's share, held into the bend, of what the throttle
/// pushes it out to (`pushed_out`) and the steering holds with `KEPT_LOCK` left (`steering_holds`). None with the stick let go or to the other side, or on the brake.
///
/// The stick's push down or up (`RawInput::nose`) takes the nose further in or out: in, on to all that the steering holds with no lock left, whatever the
/// throttle does; out, to none. Both ends are the car's own. A pulled handbrake holds the tail without the engine.
fn wished(raw: &RawInput, aids: Aids, car: &CarSide, side: f64, k: &StickLaw) -> f64 {
    // (Into the bend the stick and the rear tyres' slip have the same sign.)
    if raw.steer * side <= 0.0 {
        return 0.0;
    }
    let stick = raw.steer.abs().min(1.0).powf(k.power(aids));
    if raw.handbrake > 0.0 {
        return stick * PULL_ASKS * steering_holds(car, KEPT_LOCK);
    }
    let (asks, nose) = (
        steering_holds(car, KEPT_LOCK).min(pushed_out(raw, car)),
        raw.nose,
    );
    if nose > 0.0 {
        let most = steering_holds(car, KEPT_LOCK * (1.0 - nose));
        stick * (asks + nose * (most - asks))
    } else {
        stick * asks * (1.0 + nose)
    }
}

/// How far past the rear tyres' best this throttle holds the tail out in a steady slide [deg].
///
/// There, at the angle a, the rear tyres push straight across the path: of what they hold, the share sin a is pull along the car. So the tail
/// stays out as far as the wheels pull (`Drive`), less what the car needs to keep its speed.
fn pushed_out(raw: &RawInput, car: &CarSide) -> f64 {
    let (d, at) = (&car.grip.drive, 10.0 * gas(raw));
    let i = (at as usize).min(9);
    let gives = d.gives[i] + (d.gives[i + 1] - d.gives[i]) * (at - i as f64);
    let out = (d.holds.min(gives) - d.needs).clamp(0.0, 1.0).asin();
    (out.to_degrees() - car.grip.rear_deg).max(0.0)
}

/// The throttle asked for, 0..1: none on the brake.
fn gas(raw: &RawInput) -> f64 {
    raw.throttle.clamp(0.0, 1.0) * (1.0 - raw.brake.clamp(0.0, 1.0))
}

/// The car's speed over the ground [m/s], more than that along its nose by as much as it stands across its way. (To no more than ten times.)
fn over_ground(car: &CarSide) -> f64 {
    car.speed / car.rear_alpha.cos().max(0.1)
}

/// How far past the rear tyres' best the steering holds the tail in a steady slide with the share `kept` of full lock left [deg]: there the
/// front wheels point along their path, so they steer the bend's own angle less the tail's.
fn steering_holds(car: &CarSide, kept: f64) -> f64 {
    let v2 = over_ground(car).powi(2).max(0.01);
    let bend = (car.wheelbase_m * car.grip.slide_g * 9.81 / v2).to_degrees();
    (bend + car.grip.slip_deg + (1.0 - kept) * full_lock(car)).max(0.0)
}

/// How long the hands take from `at` [deg] to where the wheels hold the slide wished for on that side [s].
fn hands_s(at: f64, raw: &RawInput, aids: Aids, car: &CarSide, side: f64, k: &StickLaw) -> f64 {
    let along = CarSide {
        rear_alpha: 0.0,
        ..*car
    };
    let holds = stick_angle(raw.steer, aids, &along, k) - wished(raw, aids, car, side, k) * side;
    let left = ((at - holds) * side).max(0.0);
    left / (full_lock(car) * hand_rate_for(k.turns, car.wheel_turn_deg))
}

/// The side to hold the tail on, the wheels at `at` [deg] and `spins` seconds more to lose: the one it is out on, or the other one once it swings there further than the
/// driver wants it and there is no time to lose.
fn side(at: f64, spins: f64, raw: &RawInput, aids: Aids, car: &CarSide, k: &StickLaw) -> f64 {
    let now = car.rear_alpha.signum();
    let t = hands_s(at, raw, aids, car, -now, k) + EARLY_S + spins;
    if swings_to(car, -now, t) > wished(raw, aids, car, -now, k) {
        -now
    } else {
        now
    }
}

/// Whether the steering and the throttle help with slides now, the handbrake `pulled` for so long [s].
fn helps(pulled: f64, aids: Aids, car: &CarSide, k: &StickLaw) -> bool {
    aids.traction && k.catches >= 0.5 && over_ground(car) >= SLOWEST && pulled < PULL_S
}

/// The side to hold the tail on with the throttle too, the steering being at `steer`, and how far past the rear tyres' best it may be out there [deg]. Nothing while the help rests.
fn holds(
    steer: f64,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    k: &StickLaw,
    pulled: f64,
) -> Option<(f64, f64)> {
    helps(pulled, aids, car, k).then(|| {
        let side = side(steer * full_lock(car), car.grip.spins_s, raw, aids, car, k);
        // (The same share of the same slide, to whichever side the stick is.)
        let held = RawInput {
            steer: raw.steer.abs() * side,
            ..*raw
        };
        (side, wished(&held, aids, car, side, k))
    })
}

/// How far the tail may be out now before the throttle is eased [deg], with the sign of the rear tyres' slip angle on that side: for the drive's
/// recording. Nothing while the help rests.
pub fn tail_allowed(
    steer: f64,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    k: &StickLaw,
    pulled: f64,
) -> Option<f64> {
    holds(steer, raw, aids, car, k, pulled).map(|(side, past)| side * (car.grip.rear_deg + past))
}

/// The most the throttle gives now, 0..1, the steering being at `steer`: with its own tick set (`StickLaw::eases`) eased off where the tail would go further out than the driver wants
/// (`wished`), for what the steering alone cannot hold. Spinning wheels hold nothing sideways, and go on spinning when the throttle is shut; so it goes
/// by how far the tail will go once they have stopped and the front wheels are where they hold the slide, and until the grip has stopped it. A car whose rear wheels
/// are not driven keeps its throttle: it pulls the tail in. A driver who countersteers holds the slide with the throttle, as far out as the
/// steering's help would hold it.
pub fn gas_ceiling(
    steer: f64,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    k: &StickLaw,
    pulled: f64,
) -> f64 {
    if k.eases < 0.5 || !car.grip.drives_rear {
        return 1.0;
    }
    let Some((side, wished)) = holds(steer, raw, aids, car, k, pulled) else {
        return 1.0;
    };
    let hands = hands_s(steer * full_lock(car), raw, aids, car, side, k);
    let t = hands + EARLY_S + car.grip.spins_s;
    let goes = if car.rear_alpha * side < 0.0 {
        swings_to(car, side, t)
    } else {
        let push = car.tail_push.to_degrees() * side;
        let then = slide_in(car, side, t) + stops_in(car, outwards(car, side) + 0.5 * push * t);
        // (Out further than wanted and on its way in it stays shut: open, the wheels would spin and hold it there.)
        then.max(slide_in(car, side, 0.0))
    };
    1.0 - ((goes - wished) / EASES_OVER).clamp(0.0, 1.0)
}

/// How far the wheels turn against a slide, for each degree of it and for each degree a second it grows [s], from where the car's
/// weight lies, how hard it is to turn and how stiff its front tyres are. Least
/// steering leaves the motion that dies away as it is, and makes the one that grows die away as fast as it grew (Kwakernaak and
/// Sivan, "Linear Optimal Control Systems", 1972; cited after Middleton and Braslavsky, 2000).
///
/// Going by the slide and by how fast the car turns, that is twice the one and `k` of the other. The path bends too, by the front tyres' own
/// force, and `tail_rate` has that in it: the same steering going by it takes less of both. (Else the wheels would answer their own force, and under 30 km/h
/// run away with it.)
fn shares(car: &CarSide) -> (f64, f64) {
    let (v, a) = (car.speed, car.grip.front_m);
    let (turns, side) = (car.grip.turns, car.grip.side / v);
    // (How the two motions of the car with its wheels held add up, and how fast the one that grows does [1/s].)
    let both = side + a * turns / v;
    let grows = (0.25 * both * both + turns).sqrt() - 0.5 * both;
    let k = (2.0 * grows + both + side) / turns - (2.0 * car.wheelbase_m - a) / v;
    let of_rate = k / (1.0 + side * (k + car.wheelbase_m / v));
    (2.0 - of_rate * side, of_rate)
}

/// How much further than the steady bend's own angle (`reach`) the stick turns the wheels into the bend while the tail is not out yet [deg]: to where the front tyres are at
/// their best slip now, for how fast the car turns already. Nothing once the rear tyres are at their best, or with the stick pushed down once the tail is as far out as it is asked for;
/// less with it pushed up, to none.
fn nose_first(raw: &RawInput, aids: Aids, car: &CarSide, k: &StickLaw) -> f64 {
    let (x, nose) = (raw.steer, raw.nose);
    if x == 0.0 {
        return 0.0;
    }
    let (g, way) = (&car.grip, x.signum());
    let tail = (car.rear_alpha.to_degrees() * way).max(0.0);
    let bend = (car.wheelbase_m * car.yaw_rate * way / over_ground(car).max(SLOWEST)).to_degrees();
    // (Past the rear tyres' best the steady bend's angle comes back with the tail, `caught`: what is missing then is what the car turns faster than in that bend.)
    let back = tail.min(if nose > 0.0 {
        g.rear_deg
    } else {
        f64::INFINITY
    });
    let best = bend + g.rear_deg + g.slip_deg - back;
    let on = (g.rear_deg + wished(raw, aids, car, way, k) - tail.max(g.rear_deg)).max(0.0);
    let most = (g.rear_deg - tail).max(0.0) + nose.max(0.0) * on;
    let more = (best - reach(car)).clamp(0.0, most) * (1.0 + nose.min(0.0));
    (more * x.abs().min(1.0).powf(k.power(aids))).copysign(x)
}

/// What the steering stick's place asks for with the help on: `RawInput::nose`, and `steer` with the circle taken out. Without the help, and for
/// keys or a wheel, the input is what it is.
pub fn meant(raw: &RawInput, aids: Aids, k: &StickLaw) -> RawInput {
    if !(aids.traction && k.catches >= 0.5 && raw.analog_steer && !raw.direct_steer) {
        return *raw;
    }
    let (steer, nose) = aside_and_nose(raw.steer, raw.up);
    RawInput {
        steer,
        nose,
        ..*raw
    }
}

/// How far sideways the stick counts for, and how far the nose is to go in (1, the stick all down) or out (-1, all up), from where it is: `x`, past its start, and `up`.
///
/// While it strays (`STRAYS`) nothing is asked, and sideways stays what it is, to the last bit. The stick moves in a circle: halfway between up and the side it
/// is 0.71 of each. So further up or down sideways counts as the whole push while the stick is more to the side, and then less, to none straight up; and 0.71 is all the way.
fn aside_and_nose(x: f64, up: f64) -> (f64, f64) {
    let past = up.abs() - STRAYS;
    if past.is_nan() || past <= 0.0 {
        return (x, 0.0);
    }
    let whole = x.hypot(up).min(1.0) * (x.abs() / up.abs()).min(1.0);
    let aside = x.abs() + (past / COMES_IN).min(1.0) * (whole - x.abs());
    let nose = (past / (std::f64::consts::FRAC_1_SQRT_2 - STRAYS)).min(1.0);
    (aside.min(1.0).copysign(x), nose.copysign(-up))
}

/// The road-wheel angle [deg] of the stick with a slide caught, the wheels now at `at` and as fast as `rate` [deg/s]: the stick's
/// angle without the slide and what catches it, or the stick's own countersteering where that is further.
fn with_the_slide_caught(
    at: f64,
    rate: f64,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    k: &StickLaw,
) -> f64 {
    let x = raw.steer;
    let along = CarSide {
        rear_alpha: 0.0,
        ..*car
    };
    let first = nose_first(raw, aids, car, k);
    let asked = stick_angle(x, aids, &along, k) + first;
    let lock = full_lock(car);
    let (now, side) = (car.rear_alpha.signum(), side(at, 0.0, raw, aids, car, k));
    let turned = if side == now {
        (at - asked).abs()
    } else {
        hands_s(at, raw, aids, car, side, k) * rate
    };
    let wished = wished(raw, aids, car, side, k);
    let best = car.grip.rear_deg + car.grip.slip_deg;
    let back_s = ((at - asked) * side + wished + best).max(0.0) / rate + EARLY_S;
    let caught = asked + caught(car, side, wished, (at, turned, rate, back_s));
    let caught = caught.clamp(-lock, lock);
    let own = if side == now {
        stick_angle(x, aids, car, k) + first
    } else {
        asked
    };
    if side > 0.0 {
        caught.min(own)
    } else {
        caught.max(own)
    }
}

/// The steering after one tick under a finger, from `steer`: the hands turn towards
/// `angle`, the road wheels' it asks for [deg], as fast as they can.
pub fn hands_turn(steer: f64, angle: f64, car: &CarSide, dt: f64) -> f64 {
    let to = angle / full_lock(car);
    let rate = hand_rate_for(180.0 / HALF_TURN_S, car.wheel_turn_deg);
    towards(steer, to, rate, rate, dt)
}

/// The steering after one tick on the stick, from `steer`: the hands turn towards the asked angle
/// as fast as they can. With the aids on a slide forwards is held where the player asks for it and caught beyond, if the player wants that
/// (`StickLaw::catches`); `pulled` is how long the handbrake has been pulled [s], and after `PULL_S` the slide is the player's. In the air the wheels steer nothing, and would only land turned.
pub fn stick_steer(
    steer: f64,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    c: &ControllerSettings,
    pulled: f64,
    dt: f64,
) -> f64 {
    let (k, lock) = (&c.stick, full_lock(car));
    let turns = if aids.traction && k.catches >= 0.5 {
        k.turns
    } else {
        180.0 / HALF_TURN_S
    };
    let rate = hand_rate_for(turns, car.wheel_turn_deg);
    let catches = helps(pulled, aids, car, k) && car.front_down;
    let to = if catches {
        with_the_slide_caught(steer * lock, rate * lock, raw, aids, car, k) / lock
    } else {
        stick_angle(raw.steer, aids, car, k) / lock
    };
    towards(steer, to, rate, rate, dt)
}

/// How fast the pedals follow a controller's triggers, and the handbrake its button. (As in the game
/// before: about 30 ms for all of the throttle.)
const THROTTLE: RiseFall = RiseFall {
    rise: 30.0,
    fall: 40.0,
};
const BRAKE: RiseFall = RiseFall {
    rise: 20.0,
    fall: 20.0,
};
pub const HANDBRAKE: RiseFall = RiseFall {
    rise: 10.0,
    fall: 10.0,
};
/// Aids on: the whole brake trigger's share of the pedal that would lock a second wheel now
/// (`Grip::second_lock`). One wheel may lock, two may not (one that hangs in a bend apart: `car_grip`); how far under is a choice, held by the
/// scripted stops (`pad_drive_tests`).
pub const WHOLE_GIVES_AIDS: f64 = 0.93;

/// A trigger as a pedal: one curve from its start to its end. Shares are in %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trigger {
    /// The travel that counts as none (the gamepad's alone).
    pub starts_at: f64,
    /// What half the travel gives of the whole trigger (the throttle's: the gamepad's alone).
    pub curve: f64,
    /// What the whole trigger gives of the pedal.
    pub max: f64,
}

impl Trigger {
    /// What the gamepad's trigger counts for at travel `x`, 0..1.
    pub fn travel(&self, x: f64) -> f64 {
        spread(x, self.starts_at / 100.0).max(0.0)
    }

    /// The curve at `x`, 0..1.
    pub fn curved(&self, x: f64) -> f64 {
        x.clamp(0.0, 1.0).powf(power_for(self.curve / 100.0))
    }

    /// The share `x` of the most this pedal gives.
    pub fn of_max(&self, x: f64) -> f64 {
        x.clamp(0.0, 1.0) * self.max / 100.0
    }
}

/// The brake pedal, 0..1, for its trigger at `x`: with the aids (`easing`) the whole trigger is just
/// under the second lock.
pub fn brake_pedal(x: f64, easing: bool, grip: &Grip, k: &Trigger) -> f64 {
    let end = if easing {
        (grip.second_lock * WHOLE_GIVES_AIDS).min(1.0)
    } else {
        1.0
    };
    end * k.of_max(k.curved(x))
}

/// (throttle, brake) after one tick towards the pedals asked for.
pub fn triggers(now: (f64, f64), to: (f64, f64), dt: f64) -> (f64, f64) {
    (
        towards(now.0, to.0, THROTTLE.rise, THROTTLE.fall, dt),
        towards(now.1, to.1, BRAKE.rise, BRAKE.fall, dt),
    )
}

/// The power of the curve `x^p` that gives `half` (0..1) at half the travel.
fn power_for(half: f64) -> f64 {
    half.ln() / 0.5f64.ln()
}

/// The travel past `from` spread evenly over 0..1, both ways of a stick.
fn spread(x: f64, from: f64) -> f64 {
    ((x.abs() - from) / (1.0 - from))
        .clamp(0.0, 1.0)
        .copysign(x)
}

#[cfg(test)]
mod tests {
    use super::super::tests::Rig;
    use super::*;
    use crate::device_file;
    use crate::settings::{Settings, CONTROLLER_FIXTURE};
    use serde_json::{json, Value};

    const ON: Aids = Aids { traction: true };
    const OFF: Aids = Aids { traction: false };

    /// The frozen figures, each written down here and nowhere else in the code. They never
    /// change: a new default is a change of the game's file alone.
    #[test]
    fn the_fixtures_figures() {
        let trigger = |curve| Trigger {
            starts_at: 5.0,
            curve,
            max: 100.0,
        };
        let expected = ControllerSettings {
            stick: StickLaw {
                curve: 31.0,
                most: 100.0,
                up_to: 0.0,
                least: 30.0,
                from: 100.0,
                curve_aids: 44.0,
                catches: 0.0,
                turns: 1018.0,
                eases: 0.0,
                starts_at: 5.0,
            },
            throttle: trigger(26.0),
            brake: trigger(30.0),
        };
        assert_eq!(Settings::fixture().controller, expected);
    }

    /// A wrong file of the player's is refused, not driven with, and says which field to mend.
    #[test]
    fn a_wrong_file_is_refused_with_its_field() {
        let refused = |edit: fn(&mut Value)| {
            let text = device_file::edited(CONTROLLER_FIXTURE, edit);
            ControllerSettings::from_text("controller.json", &text).unwrap_err()
        };
        let e = refused(|v| v["settings"]["brake"] = json!({ "starts_at": 5, "curve": 30 }));
        assert_eq!(e.field, "settings.brake");
        assert!(e.what.contains("\"max\" is missing"), "{e}");
        let e = refused(|v| v["settings"]["steering"]["curve"] = json!(0));
        assert_eq!(e.field, "settings.steering.curve");
        // (From one speed to the same would divide by nothing.)
        let e = refused(|v| v["settings"]["steering"]["up_to"] = json!(100));
        assert!(e.field.starts_with("settings.steering."), "{e}");
        assert_eq!(refused(|v| v["kind"] = json!("keyboard")).field, "kind");
    }

    /// Aids off: the most up to a speed, the least from another, half way half of the way.
    #[test]
    fn the_most_holds_up_to_a_speed() {
        let mut k = Settings::fixture().controller.stick;
        (k.most, k.up_to, k.least, k.from) = (90.0, 10.0, 40.0, 50.0);
        for (speed, share) in [
            (0.0, 90.0),
            (10.0, 90.0),
            (30.0, 65.0),
            (50.0, 40.0),
            (-70.0, 40.0),
        ] {
            assert!((k.share_at(speed) - share).abs() < 1e-9, "{speed}");
        }
    }

    /// A slide of `tail` degrees at `kmh`, the car otherwise the rig's.
    fn car(kmh: f64, tail: f64) -> CarSide {
        CarSide {
            speed: kmh / 3.6,
            rear_alpha: tail.to_radians(),
            ..Rig::default().car
        }
    }

    /// Aids off: the ends at a standstill, on the way and at the car's top speed, half the stick's share of
    /// each, the same both ways and in reverse.
    #[test]
    fn without_the_aids_the_end_falls_with_the_speed() {
        let k = &Settings::fixture().controller.stick;
        for (kmh, share) in [
            (0.0, 1.0),
            (100.0, 0.65),
            (200.0, 0.3),
            (250.0, 0.3),
            (-100.0, 0.65),
        ] {
            let (c, lock) = (car(kmh, 0.0), 24.7);
            let at = |x| stick_angle(x, OFF, &c, k);
            assert!((at(1.0) - lock * share).abs() < 1e-4, "{kmh}: {}", at(1.0));
            assert!((at(0.5) - 0.31 * at(1.0)).abs() < 1e-9);
            assert_eq!(at(-0.7), -at(0.7));
            assert_eq!(at(0.0), 0.0);
        }
        // A slower car has it all over its own speeds.
        let slow = CarSide {
            top_speed: 100.0 / 3.6,
            ..car(50.0, 0.0)
        };
        assert!((stick_angle(1.0, OFF, &slow, k) - 24.7 * 0.65).abs() < 1e-9);
    }

    /// Aids on: the end is the best cornering, the bend's angle and the slip on top.
    #[test]
    fn with_the_aids_the_end_is_the_best_cornering() {
        let k = &Settings::fixture().controller.stick;
        let c = car(100.0, 0.0);
        let bend = (c.wheelbase_m * c.grip.best_g * 9.81 / (100.0f64 / 3.6).powi(2)).to_degrees();
        let end = stick_angle(1.0, ON, &c, k);
        assert!((end - bend - c.grip.slip_deg).abs() < 1e-9);
        assert!((stick_angle(0.5, ON, &c, k) - 0.44 * end).abs() < 1e-9);
        assert_eq!(stick_angle(1.0, ON, &car(0.0, 0.0), k), 24.7);
        // A car that loses the rear first still gets the least slip.
        let mut rear_first = c;
        rear_first.grip.slip_deg = -2.0;
        assert!((stick_angle(1.0, ON, &rear_first, k) - bend - 1.0).abs() < 1e-9);
    }

    /// The angle never falls as the stick goes out and takes no step.
    #[test]
    fn the_curve_is_even() {
        let k = &Settings::fixture().controller.stick;
        for aids in [ON, OFF] {
            for (kmh, tail) in [(0.0, 0.0), (60.0, 10.0), (130.0, -4.0), (200.0, 0.0)] {
                let c = car(kmh, tail);
                let at = |i: i32| stick_angle(f64::from(i) / 1000.0, aids, &c, k);
                for i in -1000..1000 {
                    let step = at(i + 1) - at(i);
                    assert!((0.0..0.1).contains(&step), "{kmh} {tail} {i}: {step}");
                }
            }
        }
    }

    /// The hands take 0.23 s for half a turn of the steering wheel, out and back alike.
    #[test]
    fn the_hands_are_the_only_delay() {
        let mut s = Rig {
            aids: OFF,
            ..Default::default()
        };
        let full = RawInput {
            steer: 1.0,
            analog_steer: true,
            ..Default::default()
        };
        // (612 degrees lock to lock: 306 to the stop, 0.391 s.)
        let turned = (0..230).map(|_| s.step(&full, 0.0, 0.0, 0.0).steer).last();
        assert!((turned.unwrap() - 180.0 / 306.0).abs() < 1e-9);
        let at_the_stop = (0..165).map(|_| s.step(&full, 0.0, 0.0, 0.0).steer).last();
        assert_eq!(at_the_stop, Some(1.0));
        let let_go = RawInput { steer: 0.0, ..full };
        let back = (0..230)
            .map(|_| s.step(&let_go, 0.0, 0.0, 0.0).steer)
            .last();
        assert!((back.unwrap() - (1.0 - 180.0 / 306.0)).abs() < 1e-9);
    }

    /// Against a slide the end opens on the side that turns the front wheels along the car's path,
    /// forwards and backwards; the other side is as without it.
    #[test]
    fn a_slide_opens_the_side_against_it() {
        let k = &Settings::fixture().controller.stick;
        for (kmh, tail) in [(60.0, 10.0), (60.0, -10.0), (-60.0, 10.0), (-60.0, -10.0)] {
            let along = if kmh * tail > 0.0 { -1.0 } else { 1.0 };
            for aids in [ON, OFF] {
                let end = |x, tail| stick_angle(x, aids, &car(kmh, tail), k).abs();
                let opened = (end(along, 0.0) + 10.0).min(24.7);
                assert!((end(along, tail) - opened).abs() < 1e-9, "{kmh} {tail}");
                assert_eq!(end(-along, tail), end(-along, 0.0), "{kmh} {tail}");
            }
        }
    }

    /// The gamepad's figures with the tick set.
    fn catching() -> ControllerSettings {
        let mut c = Settings::fixture().controller;
        (c.stick.catches, c.stick.eases) = (1.0, 1.0);
        c
    }

    /// The wheels' angle [deg] asked for from `at` [deg], the stick at `x`: a tick long enough for the hands to be there.
    fn asked(
        at: f64,
        x: f64,
        handbrake: f64,
        aids: Aids,
        car: &CarSide,
        c: &ControllerSettings,
    ) -> f64 {
        let raw = RawInput {
            steer: x,
            analog_steer: true,
            handbrake,
            ..Default::default()
        };
        // (A handbrake pulled for long enough to be the driver's.)
        let pulled = if handbrake > 0.0 { PULL_S } else { 0.0 };
        24.7 * stick_steer(at / 24.7, &raw, aids, car, c, pulled, 10.0)
    }

    /// Without the tick, with the aids off, with the handbrake held, in the air, backwards, at a standstill and at a walk the tick changes no
    /// bit of the steering. (It took the stick's own opening against a slide away backwards and at a standstill once.)
    #[test]
    fn where_no_slide_is_caught_the_steering_is_the_sticks() {
        let (with, without) = (catching(), Settings::fixture().controller);
        for x in [-1.0, -0.3, 0.0, 0.6, 1.0] {
            for tail in [-40.0, -3.0, 0.0, 12.0, 80.0] {
                for (kmh, hand, aids) in [
                    (80.0, 0.0, OFF),
                    (80.0, 0.5, ON),
                    (-40.0, 0.0, ON),
                    (-0.01, 0.0, ON),
                    (0.0, 0.0, ON),
                    (0.01, 0.0, ON),
                    (1.8, 0.0, ON),
                ] {
                    let mut c = car(kmh, tail);
                    c.tail_rate = 0.7;
                    let [a, b] =
                        [&with, &without].map(|k| asked(5.0, x, hand, aids, &c, k).to_bits());
                    assert_eq!(a, b, "stick {x}, tail {tail}, {kmh} km/h, handbrake {hand}");
                    if kmh == 80.0 {
                        (c.speed, c.front_down) = (80.0 / 3.6, false);
                        let [a, b] =
                            [&with, &without].map(|k| asked(5.0, x, 0.0, ON, &c, k).to_bits());
                        assert_eq!(a, b, "stick {x}, tail {tail}, in the air");
                    }
                }
            }
        }
    }

    /// Up to the slip the rear tyres have at their best nothing is caught, unless the tail will be past it `EARLY_S` from now; past it the wheels turn
    /// against the slide by its share of what it is past it, the same to both sides and with the stick's angle on top. The stick's is that of the steady bend, and
    /// while the car goes straight on yet what brings the front tyres to their best, 7 degrees here.
    #[test]
    fn a_slide_is_caught_past_the_tyres_best() {
        let c = catching();
        let stick = stick_angle(0.5, ON, &car(80.0, 0.0), &c.stick);
        let (share, _) = shares(&car(80.0, 0.0));
        let whole = stick_angle(1.0, ON, &car(80.0, 0.0), &c.stick);
        assert!(whole < 5.0, "{whole}");
        for (tail, past) in [(0.0, 0.0), (4.9, 0.0), (5.0, 0.0), (6.0, 1.0), (9.0, 4.0)] {
            let against = share * past;
            let at = |x, tail| asked(0.0, x, 0.0, ON, &car(80.0, tail), &c);
            assert!(
                (at(0.0, tail) + against).abs() < 1e-9,
                "{tail}: {}",
                at(0.0, tail)
            );
            assert_eq!(at(0.0, -tail), -at(0.0, tail));
            // (To the slide's side the stick is taken off what catches it: the driver can hold the slide.)
            let first = (7.0 - whole - tail).max(0.0) * stick / whole;
            assert!(
                (at(0.5, tail) - (stick + first - against)).abs() < 1e-9,
                "{tail}"
            );
        }
        let mut quick = car(80.0, 4.9);
        quick.tail_rate = 0.01;
        assert_eq!(asked(0.0, 0.0, 0.0, ON, &quick, &c), 0.0);
        quick.tail_rate = 2.0;
        assert!(asked(0.0, 0.0, 0.0, ON, &quick, &c) < -5.0);
    }

    /// The slide asked for: by the stick into the bend, as far as the throttle pushes the tail out, the angle whose sine is its pull; at most what the steering holds
    /// with three quarters of the lock left. None with the stick let go or to the other side, or on the brake.
    #[test]
    fn the_stick_and_the_throttle_ask_for_a_slide() {
        let c = catching();
        let asks = |x: f64, throttle: f64, brake: f64, tail: f64| {
            let raw = RawInput {
                steer: x,
                throttle,
                brake,
                ..Default::default()
            };
            wished(&raw, ON, &car(50.0, tail), tail.signum(), &c.stick)
        };
        let whole = asks(1.0, 1.0, 0.0, 10.0);
        assert!(whole > 10.0 && whole <= 20.0, "{whole}");
        assert_eq!(asks(-1.0, 1.0, 0.0, -10.0), whole);
        // (This throttle pulls with a fifth of what the tyres hold, twice its travel; from the steering's end on more of it asks for no more.)
        let tenth = 0.2f64.asin().to_degrees() - 5.0;
        assert!((asks(1.0, 0.1, 0.0, 10.0) - tenth).abs() < 1e-9 && tenth < 0.6 * whole);
        assert_eq!(asks(1.0, 0.5, 0.0, 10.0), whole);
        let half = asks(0.5, 1.0, 0.0, 10.0);
        assert!(half > 0.0 && half < 0.5 * whole + 1e-9, "{half}");
        for (x, throttle, brake, tail) in [
            (0.0, 1.0, 0.0, 10.0),
            (1.0, 1.0, 0.0, -10.0),
            (1.0, 0.0, 0.0, 10.0),
            (1.0, 1.0, 1.0, 10.0),
        ] {
            assert_eq!(
                asks(x, throttle, brake, tail),
                0.0,
                "{x} {throttle} {brake}"
            );
        }
    }

    /// A slide asked for is held: out as far as that the wheels turn against it by what it is past the tyres' best and no more, so they keep their
    /// direction along the path; further out they turn more than the slide grows. A law without the wish turns twice as far and takes the tail in.
    #[test]
    fn a_slide_asked_for_is_held() {
        let c = catching();
        let raw = RawInput {
            steer: 1.0,
            throttle: 1.0,
            ..Default::default()
        };
        let asks = |past: f64| wished(&raw, ON, &car(50.0, 5.0 + past), 1.0, &c.stick);
        let against = |past: f64| {
            -caught(
                &car(50.0, 5.0 + past),
                1.0,
                asks(past),
                (0.0, 0.0, 100.0, EARLY_S),
            )
        };
        for past in [5.0, 10.0, 12.0] {
            assert!(past < asks(past), "{past}");
            assert!((against(past) - past).abs() < 1e-9, "{past}");
        }
        assert!(asks(18.0) < 15.0 && against(18.0) > 19.0);
    }

    /// The throttle is eased past the slide asked for, sooner with the tail on its way out and sooner still with the wheels spinning; never with the aids
    /// or the tick off, in a car whose rear wheels are not driven, or under a held handbrake.
    #[test]
    fn the_throttle_is_eased_past_the_slide_asked_for() {
        let (with, without) = (catching(), Settings::fixture().controller);
        let raw = RawInput {
            steer: 1.0,
            throttle: 1.0,
            ..Default::default()
        };
        // (As far out as asked for there: it is less the further the car stands across its way.)
        let mut whole = 10.0;
        for _ in 0..50 {
            whole = wished(&raw, ON, &car(50.0, 5.0 + whole), 1.0, &with.stick);
        }
        let out = |past: f64, rate: f64, spins_s: f64| {
            let mut c = car(50.0, 5.0 + past);
            (c.tail_rate, c.grip.spins_s) = (rate, spins_s);
            c
        };
        // (The wheels already against the slide, so that the hands take no time.)
        let most = |c: &CarSide| gas_ceiling(-1.0, &raw, ON, c, &with.stick, 0.0);
        assert_eq!(most(&out(whole, 0.0, 0.0)), 1.0);
        assert!((most(&out(whole + 0.5 * EASES_OVER, 0.0, 0.0)) - 0.5).abs() < 0.1);
        assert_eq!(most(&out(whole + EASES_OVER, 0.0, 0.0)), 0.0);
        let [still, spinning] = [0.0, 0.5].map(|s| most(&out(whole - 2.0, 0.5, s)));
        assert!(still < 1.0 && spinning < still, "{still} {spinning}");
        let far = out(40.0, 1.0, 0.5);
        // (Countersteering, the driver has the throttle as far out as the help would hold the car, and no further.)
        let other = RawInput { steer: -1.0, ..raw };
        let own = |c: &CarSide| gas_ceiling(-1.0, &other, ON, c, &with.stick, 0.0);
        assert_eq!(own(&out(whole - 1.0, 0.0, 0.0)), 1.0);
        assert_eq!(own(&far), 0.0);
        assert_eq!(gas_ceiling(0.0, &raw, OFF, &far, &with.stick, 0.0), 1.0);
        assert_eq!(gas_ceiling(0.0, &raw, ON, &far, &without.stick, 0.0), 1.0);
        // (Its own tick unset, the throttle is the driver's.)
        let mut free = with.stick;
        free.eases = 0.0;
        assert_eq!(gas_ceiling(0.0, &raw, ON, &far, &free, 0.0), 1.0);
        assert_eq!(gas_ceiling(0.0, &raw, ON, &far, &with.stick, PULL_S), 1.0);
        let mut pulled_in = far;
        pulled_in.grip.drives_rear = false;
        assert_eq!(
            gas_ceiling(0.0, &raw, ON, &pulled_in, &with.stick, 0.0),
            1.0
        );
    }

    /// The player's own countersteering is never less with the tick than without it.
    #[test]
    fn the_players_countersteering_still_counts() {
        let (with, without) = (catching(), Settings::fixture().controller);
        for tail in [3.0, 6.0, 12.0, 30.0] {
            for x in [-0.2, -0.6, -1.0] {
                let [a, b] = [&with, &without].map(|k| asked(0.0, x, 0.0, ON, &car(80.0, tail), k));
                assert!(a <= b + 1e-9, "tail {tail}, stick {x}: {a}, without {b}");
            }
        }
    }

    /// A tail on its way in is given up sooner the further the wheels are turned: with none to turn back the slide is still caught,
    /// with much to turn back the wheels are already on their way. They never turn into the slide.
    #[test]
    fn the_wheels_start_back_in_time() {
        let c = catching();
        let mut coming_in = car(80.0, 15.0);
        coming_in.tail_rate = -0.3;
        let at = |from| asked(from, 0.0, 0.0, ON, &coming_in, &c);
        assert!(at(0.0) < -5.0, "{}", at(0.0));
        assert!(at(-10.0) > at(0.0) && at(-20.0) > at(-10.0));
        // (20 degrees and the early start take 0.42 s, in which the tail comes in by 7 of the 10 degrees it is past its best.)
        for turned in 0..25 {
            // (Faster on its way in it swings through: the next test.)
            for rate in [-0.3, -0.2, 0.0, 1.0] {
                let mut s = car(80.0, 15.0);
                s.tail_rate = rate;
                let a = asked(-f64::from(turned), 0.0, 0.0, ON, &s, &c);
                assert!((-24.7..=0.0).contains(&a), "{turned} {rate}: {a}");
            }
        }
    }

    /// A tail that swings from one side to the other goes as far as the same swing stepped through in time: pushed on until it is in line, as fast from there
    /// until the wheels hold it, slowed by the grip after that. Nothing while there is time yet, or where it does not get through.
    #[test]
    fn a_swing_goes_as_far_as_it_is_reckoned() {
        for (push, t) in [(0.0, 0.4), (2.0, 0.4), (-1.0, 0.5), (4.0, 0.25)] {
            let mut c = car(50.0, -20.0);
            (c.tail_rate, c.tail_push) = (1.5, push);
            let slows = 1.0 / (2.0 * stops_in(&c, 1.0));
            let (mut at, mut rate, mut now) = (-20.0, 1.5f64.to_degrees(), 0.0);
            while rate > 0.0 {
                rate += 1e-5
                    * if at < 0.0 {
                        push.to_degrees()
                    } else if now < t {
                        0.0
                    } else {
                        -slows
                    };
                (at, now) = (at + 1e-5 * rate, now + 1e-5);
            }
            let got = swings_to(&c, 1.0, t) + c.grip.rear_deg;
            assert!(
                (got - at).abs() < 0.1,
                "push {push}, {t} s: {got}, stepped {at}"
            );
            // (As far to the left as to the right.)
            let mut left = c;
            (left.rear_alpha, left.tail_rate, left.tail_push) = (-c.rear_alpha, -1.5, -push);
            assert_eq!(swings_to(&left, -1.0, t) + c.grip.rear_deg, got);
            assert_eq!(swings_to(&c, 1.0, 0.1), f64::NEG_INFINITY);
        }
        let mut stays = car(50.0, -20.0);
        (stays.tail_rate, stays.tail_push) = (0.5, -3.0);
        assert_eq!(swings_to(&stays, 1.0, 1.0), f64::NEG_INFINITY);
    }

    /// On the way from one slide into the other the wheels, far against the old one, start back before the car is in line, and the throttle shuts with them;
    /// with the wheels there in time they stay against the old slide. (By the side the tail is on alone both wait until it is through.) They come back to the stick's own
    /// angle into the new bend where that slide is wanted, and past the middle against it where it is not, the throttle shut.
    #[test]
    fn a_swing_is_met_on_the_other_side() {
        let c = catching();
        let raw = RawInput {
            steer: -1.0,
            throttle: 1.0,
            ..Default::default()
        };
        let mut s = car(50.0, 15.0);
        s.tail_rate = -1.5;
        let to = |from: f64, s: &CarSide| with_the_slide_caught(from, 62.9, &raw, ON, s, &c.stick);
        let own = stick_angle(-1.0, ON, &car(50.0, 0.0), &c.stick);
        assert!(
            (to(-24.7, &s) - own).abs() < 0.01 && own > -10.0,
            "{}",
            to(-24.7, &s)
        );
        let shut = RawInput {
            throttle: 0.0,
            ..raw
        };
        let back = with_the_slide_caught(-24.7, 62.9, &shut, ON, &s, &c.stick);
        assert!(back > 0.0, "{back}");
        assert_eq!(gas_ceiling(-1.0, &raw, ON, &s, &c.stick, 0.0), 0.0);
        s.tail_rate = -0.1;
        assert!(to(-24.7, &s) < -23.0, "{}", to(-24.7, &s));
        assert_eq!(gas_ceiling(-1.0, &raw, ON, &s, &c.stick, 0.0), 1.0);
    }

    /// The stick's push down asks for all that the steering holds with no lock left, whatever the throttle does, and up for no slide; halfway for half of the way. The end is the
    /// bend's own angle, what the front tyres slip more, and the lock.
    #[test]
    fn down_asks_for_more_and_up_for_none() {
        let c = catching();
        let asks = |nose: f64, throttle: f64| {
            let raw = RawInput {
                steer: 1.0,
                nose,
                throttle,
                ..Default::default()
            };
            wished(&raw, ON, &car(50.0, 10.0), 1.0, &c.stick)
        };
        let bend =
            (2.225 * 0.9 * 9.81 / (50.0f64 / 3.6 / 10f64.to_radians().cos()).powi(2)).to_degrees();
        for throttle in [0.0, 1.0] {
            assert!((asks(1.0, throttle) - (bend + 2.0 + 24.7)).abs() < 1e-9);
            assert_eq!(asks(-1.0, throttle), 0.0);
        }
        let middle = asks(0.0, 1.0);
        assert!((asks(-0.5, 1.0) - 0.5 * middle).abs() < 1e-9);
        assert!(asks(0.5, 1.0) > middle + 3.0 && asks(0.5, 1.0) < asks(1.0, 1.0) - 3.0);
    }

    /// The nose going in first, before the tail is out, is the whole of it in the middle, half with half of the push up and none with all of it. Pushed down the front tyres stay at
    /// their best past the rear ones', until the tail is where it is asked for.
    #[test]
    fn up_takes_the_nose_first_away_and_down_goes_on_with_it() {
        let c = catching();
        let first = |nose: f64, tail: f64| {
            let mut s = car(50.0, tail);
            s.yaw_rate = 1.0;
            let raw = RawInput {
                steer: 1.0,
                nose,
                throttle: 1.0,
                ..Default::default()
            };
            nose_first(&raw, ON, &s, &c.stick)
        };
        let middle = first(0.0, 0.0);
        assert!(middle > 1.0, "{middle}");
        assert!((first(-0.5, 0.0) - 0.5 * middle).abs() < 1e-9);
        assert_eq!(first(-1.0, 0.0), 0.0);
        assert_eq!(first(0.0, 15.0), 0.0);
        assert!(first(1.0, 15.0) > 1.0);
        assert_eq!(first(1.0, 50.0), 0.0);
    }

    /// A thumb that strays changes nothing, to the last bit; the whole push to the side is there on the circle's edge up to halfway, where the other way is all
    /// there too; and nothing jumps on the way.
    #[test]
    fn the_stick_moves_in_a_circle() {
        for x in [-1.0, -0.37, 0.0, 0.05, 0.92] {
            for up in [-0.4, -0.2, 0.0, 0.3, 0.4] {
                let (aside, nose) = aside_and_nose(x, up);
                assert_eq!((aside.to_bits(), nose), (x.to_bits(), 0.0));
            }
        }
        for deg in [32.0f64, 38.0, 44.9] {
            let (up, x) = deg.to_radians().sin_cos();
            let (down, over) = (aside_and_nose(x, -up), aside_and_nose(-x, up));
            assert!(down.0 > 0.999 && down.1 > 0.0, "{deg}: {down:?}");
            assert_eq!(over, (-down.0, -down.1));
        }
        assert!(aside_and_nose(0.7071, -0.7072).1 == 1.0);
        assert_eq!(aside_and_nose(0.0, 1.0), (0.0, -1.0));
        let mut was = aside_and_nose(0.7, 0.0);
        for i in 1..=100 {
            let now = aside_and_nose(0.7, f64::from(i) / 100.0);
            let steps = [now.0 - was.0, now.1 - was.1].map(f64::abs);
            assert!(steps[0] < 0.06 && steps[1] < 0.06, "{i}: {steps:?}");
            was = now;
        }
    }

    /// Up and down count with the help on alone: with the aids or the tick off, on a wheel and for keys the input is what it is. So does the speed
    /// of the help's hands, 1018 over 783 of a driver's, in cars with quick and slow steering.
    #[test]
    fn up_and_down_and_the_quicker_hands_are_the_helps() {
        let (with, without) = (catching(), Settings::fixture().controller);
        let raw = RawInput {
            steer: 0.6,
            up: -0.8,
            analog_steer: true,
            ..Default::default()
        };
        let wheel = RawInput {
            direct_steer: true,
            ..raw
        };
        let keys = RawInput {
            analog_steer: false,
            ..raw
        };
        for (raw, aids, c) in [
            (raw, OFF, &with),
            (raw, ON, &without),
            (wheel, ON, &with),
            (keys, ON, &with),
        ] {
            assert_eq!(meant(&raw, aids, &c.stick), raw);
        }
        assert!(meant(&raw, ON, &with.stick).nose == 1.0);
        for turn in [612.0, 1317.0] {
            let mut s = car(50.0, 0.0);
            s.wheel_turn_deg = turn;
            let first = |aids, c| stick_steer(0.0, &raw, aids, &s, c, 0.0, 0.001);
            let drivers = first(ON, &without);
            assert_eq!(first(OFF, &with), drivers);
            assert!((drivers - 0.001 * 782.6 / (0.5 * turn)).abs() < 1e-6);
            assert!((first(ON, &with) / drivers - 1018.0 / 782.6).abs() < 1e-3);
        }
    }

    /// Turned back from now on the tail still goes further the faster it goes out, the longer the hands take and the faster the wheels spin, the same to both sides; and with the wheels
    /// along the path and the tail at rest it stays where it is, less than a degree.
    #[test]
    fn the_tail_goes_further_the_later_it_is_turned_back() {
        let goes = |out: f64, spin: f64, rate: f64| {
            let of = |side: f64| {
                let mut s = car(50.0, 10.0 * side);
                (s.tail_rate, s.yaw_rate) = (out * side, 0.6 * side);
                s.rear_wheels = [[spin, 0.5]; 2];
                furthest(&s, side, 7.0 * side, rate, 7.0 / rate + EARLY_S)
            };
            assert!((of(1.0) - of(-1.0)).abs() < 1e-9);
            of(1.0)
        };
        let calm = goes(0.0, 0.0, 60.0);
        assert!(calm >= 5.0, "{calm}");
        let (spins, slow) = (goes(0.0, 0.5, 60.0), goes(0.0, 0.5, 20.0));
        println!("GOES calm {calm:.1}, spinning {spins:.1}, and slow hands {slow:.1} deg");
        assert!(spins > calm + 1.0 && slow > spins + 1.0);
    }

    /// What the tyres do to the tail counts while the wheels come back: pulled in, they start back sooner, pushed out, they turn
    /// further, the more so the longer they take. (The wheels straight and a tenth of a second from it, 3 radians a second squared.)
    #[test]
    fn what_the_tyres_do_to_the_tail_counts() {
        let c = catching();
        let tenth = 24.7 * hand_rate_for(c.stick.turns, car(80.0, 0.0).wheel_turn_deg) * 0.1;
        for (from, push, t) in [
            (0.0, 3.0, EARLY_S),
            (tenth, 3.0, EARLY_S + 0.1),
            (tenth, -3.0, EARLY_S + 0.1),
        ] {
            for side in [1.0, -1.0] {
                let mut s = car(80.0, 10.0 * side);
                s.tail_push = push * side;
                let slide = 5.0 + f64::to_degrees(push) * t * t / 3.0;
                let got = asked(-from * side, 0.0, 0.0, ON, &s, &c);
                let asks = shares(&s).0 * slide;
                assert!((got + asks * side).abs() < 1e-9, "{push}: {got}");
            }
        }
    }

    /// The shares steady the car as they are meant to: on a car of two axles whose rear tyres push no harder the further they slide, the motion that
    /// dies away with the wheels held still does as before, and the one that grows dies away as fast. From a walk to 200 km/h, for
    /// cars with soft and stiff front tyres. (Shares that forget that the path bends by the front tyres' own force let the wheels run away under 30 km/h.)
    #[test]
    fn the_shares_steady_the_car() {
        for kmh in [11.0, 20.0, 30.0, 50.0, 80.0, 120.0, 200.0] {
            for (length, front, side, turns) in [
                (1.84, 1.14, 27.4, 32.7),
                (2.45, 0.96, 66.7, 45.6),
                (2.48, 0.89, 29.8, 16.7),
            ] {
                let mut c = car(kmh, 0.0);
                c.wheelbase_m = length;
                (c.grip.front_m, c.grip.side, c.grip.turns) = (front, side, turns);
                let (of_slide, of_rate) = shares(&c);
                let (v, rear) = (c.speed, length - front);
                // The car's state: its speed sideways and how fast it turns. What the front tyres slip for each of the two, the wheels turned by
                // the shares of the tail's angle, -(sideways - rear * turning) / v, and of its rate, turning - side * slip / v.
                let own = 1.0 - of_rate * side / v;
                let of_sideways = (of_slide - 1.0) / v / own;
                let of_turning = (-of_slide * rear / v - of_rate - front / v) / own;
                let a = [
                    [side * of_sideways, -v + side * of_turning],
                    [turns * of_sideways, turns * of_turning],
                ];
                let (sum, product) = (a[0][0] + a[1][1], a[0][0] * a[1][1] - a[0][1] * a[1][0]);
                // With the wheels held still: one grows, one dies away.
                let both = (side + front * turns) / v;
                let grows = (0.25 * both * both + turns).sqrt() - 0.5 * both;
                let dies = grows + both;
                assert!((sum + grows + dies).abs() < 1e-6 * dies, "{kmh}: {sum}");
                assert!(
                    (product - grows * dies).abs() < 1e-6 * grows * dies,
                    "{kmh}: {product}"
                );
            }
        }
    }

    const GRIP: Grip = Grip {
        best_g: 1.0,
        slip_deg: 2.0,
        rear_deg: 5.0,
        front_m: 1.1,
        side: 35.0,
        turns: 35.0,
        slide_g: 0.9,
        drive: crate::Drive {
            holds: 1.0,
            needs: 0.0,
            gives: [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8, 2.0],
        },
        drives_rear: true,
        spins_s: 0.0,
        second_lock: 0.4,
    };

    /// Aids off: half the trigger and the whole pedal, whatever the grip of the moment; aids on: the end is just under the second lock now, however little it is.
    #[test]
    fn the_brakes_trigger() {
        let k = &Settings::fixture().controller.brake;
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} {b}");
        for second_lock in [0.05, 0.4, 1.0] {
            let grip = Grip {
                second_lock,
                ..GRIP
            };
            let (off, on) = (
                |x| brake_pedal(x, false, &grip, k),
                |x| brake_pedal(x, true, &grip, k),
            );
            near(off(0.5), 0.3);
            near(off(1.0), 1.0);
            near(on(1.0), 0.93 * second_lock);
            near(on(0.5), 0.3 * 0.93 * second_lock);
            for f in [&off as &dyn Fn(f64) -> f64, &on] {
                assert_eq!(f(0.0), 0.0);
                // One curve: it climbs all the way, never less steeply and with no bend in it.
                let step = |i: i32| f(f64::from(i + 1) / 1000.0) - f(f64::from(i) / 1000.0);
                for i in 1..1000 {
                    let more = step(i) - step(i - 1);
                    assert!(step(i) > 0.0 && (0.0..2e-5).contains(&more), "{i}: {more}");
                }
            }
        }
    }

    /// Each pedal follows its own trigger at its own pace, down and up: a hundredth of a second of each.
    #[test]
    fn each_pedal_follows_at_its_own_pace() {
        let near = |a: (f64, f64), b: (f64, f64)| {
            assert!(
                (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
                "{a:?} {b:?}"
            );
        };
        near(triggers((0.0, 0.0), (1.0, 1.0), 0.01), (0.3, 0.2));
        near(triggers((1.0, 1.0), (0.0, 0.0), 0.01), (0.6, 0.8));
        near(triggers((0.95, 0.05), (1.0, 0.0), 0.01), (1.0, 0.0));
    }

    /// A trigger counts from its start to the end of its travel; a lesser `max` takes its share off
    /// every pedal.
    #[test]
    fn a_trigger_has_its_start_and_its_most() {
        let k = Trigger {
            starts_at: 15.0,
            ..Settings::fixture().controller.throttle
        };
        assert_eq!((k.travel(0.15), k.travel(1.0)), (0.0, 1.0));
        assert!(k.travel(0.99) < 0.99);
        assert!((k.curved(k.travel(0.575)) - 0.26).abs() < 1e-12);
        let whole = Settings::fixture().controller.brake;
        let less = Trigger { max: 60.0, ..whole };
        for easing in [false, true] {
            for x in [0.0, 0.4, 0.9, 1.0] {
                let [a, b] = [whole, less].map(|k| brake_pedal(x, easing, &GRIP, &k));
                assert!((b - 0.6 * a).abs() < 1e-12);
            }
        }
    }

    /// The gamepad's curve: half the travel gives what is said, the end the whole; the travel left
    /// past a start is spread evenly, both ways of a stick.
    #[test]
    fn a_power_by_its_half_and_a_spread_travel() {
        for half in [0.1, 0.31, 0.5, 0.6] {
            assert!(
                (0.5f64.powf(power_for(half)) - half).abs() < 1e-12,
                "{half}"
            );
        }
        for (x, y) in [
            (0.0, 0.0),
            (0.05, 0.0),
            (0.525, 0.5),
            (0.905, 0.9),
            (1.0, 1.0),
        ] {
            assert!((spread(x, 0.05) - y).abs() < 1e-12);
            assert!((spread(-x, 0.05) + y).abs() < 1e-12);
        }
    }
}
