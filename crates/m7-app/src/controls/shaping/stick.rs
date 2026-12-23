//! The gamepad's stick (and a finger on the screen): a steering angle, with caster
//! countersteer when the tail slides, and flick steering.

use super::curve::{unshape, PAD_CURVE};
use super::rate::{hand_rate_for, key_rate, towards};
use super::{Aids, RawInput};
use crate::controls::CarSide;

/// Stick, angle mode: full stick is a little more wheel than the car can use. Measured on
/// the default car (constant speed, steer ramped slowly; physics test
/// `steer_angle_at_the_grip_peak`): the cornering grip peaks at 1.19 g at 60-80 km/h falling
/// to 1.09 g at 190, with the road wheels 4.6 to 6.1 deg beyond the kinematic angle of that
/// corner (95 % of the grip is reached 2 to 3 deg earlier). So the limit is the kinematic
/// angle of a STICK_GRIP corner plus a margin [deg]: STICK_MARGIN up to STICK_FAST_FROM
/// [m/s] (100 km/h), falling linearly to STICK_MARGIN_FAST at STICK_FAST_TO (170 km/h) and
/// to STICK_MARGIN_TOP at STICK_TOP_V (200 km/h): 11.4 deg at 60 km/h, 7.9 at 100, 5.7 at
/// 130, 4.3 at 150, 3.2 at 170, 2.5 at 200. The taper is for stability, not grip: with
/// 6 deg at 170 km/h a full-stick pulse swings back by 26 % of its first yaw peak and
/// with 4.5 the wider sweep still fails at 170 and 200 (`road_eval::stick_law_damped`,
/// `stick_pendulum_report`); this taper passes both. So full stick is just past the grip
/// peak up to about 110 km/h and short of it above (still over 95 % of the grip to about
/// 170 km/h). (Until 2026-12 the margin fell from 5 deg towards 1.5 with speed, which kept
/// full stick below the peak from 60 km/h up.)
pub const STICK_GRIP: f64 = 1.2;
pub const STICK_MARGIN: f64 = 6.0;
pub const STICK_MARGIN_FAST: f64 = 2.5;
pub const STICK_FAST_FROM: f64 = 28.0;
pub const STICK_FAST_TO: f64 = 47.0;
pub const STICK_MARGIN_TOP: f64 = 2.0;
pub const STICK_TOP_V: f64 = 55.5;
/// Stick, slide mode: front slip angle at full stick [deg].
pub const STICK_SLIP: f64 = 9.0;
/// Stick: rate [1/s] at which the road wheels follow the target (the angle mode always; the
/// slide mode up to `SERVO_V`, and above that speed [m/s] (59 km/h) falling as
/// (SERVO_V / v)^2.5).
pub const SERVO_RATE: f64 = 12.0;
pub const SERVO_V: f64 = 16.5;
/// The roadster's wheelbase [m], for the tests and evaluations that drive the stick law
/// without a sim (it gives the car's own, `CarSide::wheelbase_m`).
#[cfg(test)]
pub const STICK_WHEELBASE: f64 = 2.225;
/// Rear slip angle [deg] at which the stick's slide mode (caster countersteer) starts to
/// fade in, and where it is fully in.
pub const SLIDE_FROM: f64 = 4.0;
pub const SLIDE_TO: f64 = 8.0;
/// The catch: degrees [road-wheel angle; front slip angle in the slide mode] the hands steer
/// against the car's rotation relative to its path, per rad/s of body-slip rate. Fully in
/// the slide mode; in the angle mode only at speed, fading in from CATCH_FROM to CATCH_TO
/// [m/s] (90 to 180 km/h), where the car's own yaw damping is low.
pub const YAW_CATCH: f64 = 4.0;
pub const CATCH_FROM: f64 = 25.0;
pub const CATCH_TO: f64 = 50.0;
/// Flick steering (stick only). Hitting "30 % stick" with a thumb is hard, so players flick
/// the stick to the edge and back, like tapping a key; with the plain stick law a flick
/// is a near-full-limit jab however short it is (the servo is 70 % there in 0.1 s). While
/// the stick flicks, the angle mode's wheel moves towards the same target (stick x the
/// stick limit, so the stick's speed-dependent limit is kept) at the flick's own rates
/// (`flick_rates`: turning in at the turn rate, back towards centre at the centring rate),
/// so a short flick is a small step and a long one a big step.
///
/// A flick starts when the raw stick travel (before the response curve) reaches
/// FLICK_EDGE, or when the stick moves outwards faster than FLICK_SPEED [travel/s] (full
/// travel in 0.1 s; so the way out to the edge does not jump the wheel). It ends when the
/// stick is inside FLICK_EDGE and has been slower than FLICK_SPEED for FLICK_SETTLE [s],
/// and, if it reached the edge, the wheel is back within FLICK_CONVERGED [lock fraction]
/// of where the proportional law puts it (so letting go returns at the centring rate). A
/// quick but deliberate move to a middle position is therefore rate-limited only while it
/// moves (plus FLICK_SETTLE), and a quick move back towards the centre from a held angle
/// is the plain stick. The stick's speed is |travel − travel low-passed| /
/// STICK_SPEED_TAU, which is the speed for a steady movement and ignores the steps of a
/// stick read once per frame.
///
/// With the tail out (rear slip angle past SLIDE_FROM, where the slide mode starts; with
/// the aid on or off) there are no flicks: the stick law is exactly the plain one, so
/// catching a slide is unchanged, and a stick held at the edge through the slide is not
/// taken for a flick when the tail comes back.
pub const FLICK_EDGE: f64 = 0.85;
pub const FLICK_SPEED: f64 = 10.0;
pub const FLICK_SETTLE: f64 = 0.03;
pub const STICK_SPEED_TAU: f64 = 0.02;
pub const FLICK_CONVERGED: f64 = 0.002;

/// The flick's wheel: its turn rate and its centring rate [lock fractions/s, on the lock the
/// rates are calibrated on] at a standstill, and the speeds [m/s] at which each has halved.
/// Equal to the keyboard's today, on purpose its own. Assumed figures: carried unchanged
/// from the shaping before this module, no measured basis is recorded for them.
const FLICK_TURN: f64 = 2.2;
const FLICK_TURN_V: f64 = 10.0;
const FLICK_CENTRE: f64 = 3.5;
const FLICK_CENTRE_V: f64 = 25.0;
/// The road-wheel angle the flick's rates are scaled with (`flick_reach`): the speed [m/s]
/// at which it has halved. Equal to the keyboard's limit today, on purpose its own.
const FLICK_REACH_V: f64 = 14.0;
/// Its least fraction at speed. Equal to the keyboard's today, on purpose its own.
const FLICK_REACH_MIN: f64 = 0.18;
/// The speed [m/s] at which half of a longer rack's extra lock is left in it. Equal to the
/// keyboard's today, on purpose its own.
const FLICK_EXTRA_V: f64 = 4.0;

/// The lock fraction the flick's rates are scaled with, at forward speed `v` [m/s] with
/// `lock` [deg] at full lock, calibrated on the lock `base` [deg].
fn flick_reach(v: f64, lock: f64, base: f64) -> f64 {
    let lock = lock.max(5.0);
    let v = v.abs();
    let frac = (1.0 / (1.0 + (v / FLICK_REACH_V).powi(2))).max(FLICK_REACH_MIN);
    let extra = (lock - base).max(0.0) / (1.0 + (v / FLICK_EXTRA_V).powi(4));
    (frac * (base / lock) + extra / lock).min(1.0)
}

/// The rates the wheel moves at while the stick flicks, at forward speed `v` [m/s] with
/// `lock` [deg] at full lock: (turn rate, centring rate) in lock fractions per second. As
/// road-wheel angles they are those of the lock `base` [deg] they are calibrated on, so more
/// lock changes nothing at speed.
pub fn flick_rates(v: f64, lock: f64, base: f64) -> (f64, f64) {
    let scale = flick_reach(v, lock, base) / flick_reach(v, base, base);
    let turn_rate = scale * FLICK_TURN / (1.0 + v / FLICK_TURN_V);
    let centre_rate = scale * FLICK_CENTRE / (1.0 + v / FLICK_CENTRE_V);
    (turn_rate, centre_rate)
}

/// Flick detector of the stick path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flick {
    /// Flicking: the angle mode moves at the flick's rates (`flick_rates`).
    on: bool,
    /// This flick reached the edge (`FLICK_EDGE`): it stays on until the wheel is back on
    /// the proportional angle.
    edge: bool,
    /// Stick travel low-passed with `STICK_SPEED_TAU` (for its speed).
    travel_lp: f64,
    /// Time the stick has been slower than `FLICK_SPEED` [s].
    slow_for: f64,
    /// The stick has been at the edge since the tail was last out (not a flick).
    held_edge: bool,
}

impl Flick {
    /// Flick detector, once per physics step on the stick path: true while the stick
    /// flicks (`FLICK_EDGE`); `converged`: the wheel is on the proportional law's target;
    /// `sliding`: the tail is out, which ends a flick and starts none.
    fn step(&mut self, travel: f64, converged: bool, sliding: bool, dt: f64) -> bool {
        self.travel_lp += (travel - self.travel_lp) * (dt / STICK_SPEED_TAU).min(1.0);
        let moved = travel - self.travel_lp;
        // Fast outwards only: snapping back towards the centre from a held angle is the
        // plain stick (a flick's own way back is already a flick).
        let fast = moved.abs() > FLICK_SPEED * STICK_SPEED_TAU;
        let outwards = fast && moved * travel > 0.0;
        let edge = travel.abs() >= FLICK_EDGE;
        self.slow_for = if fast { 0.0 } else { self.slow_for + dt };
        if sliding {
            // Tail out: the plain stick law (the slide mode and its catch exactly as
            // without flicks). A stick still at the edge from the slide is not a new flick.
            self.on = false;
            self.edge = false;
            self.held_edge = edge;
            return false;
        }
        self.held_edge &= edge;
        if (edge && !self.held_edge) || outwards {
            self.on = true;
            self.edge |= edge;
        } else if self.on && !edge && self.slow_for >= FLICK_SETTLE && (!self.edge || converged) {
            self.on = false;
            self.edge = false;
        }
        self.on
    }
}

/// Servo rate of the stick's slide mode at forward speed `v` [m/s] (along the car) [1/s].
///
/// Why it falls with speed (from when the slip law was the whole stick law): it holds the front slip angle where the stick puts
/// it, so within its bandwidth the front axle stops resisting yaw and the car yaws on
/// the rear axle alone. In the linear bicycle model that mode has a natural frequency
/// sqrt(b Cr / Iz), independent of speed (~1.5 Hz here), and a damping rate
/// Cr (1/m + b^2/Iz) / v that falls as 1/v; the servo's lag takes damping away on top.
/// Keeping the servo slower than the mode at speed leaves the wheel effectively held
/// over one yaw swing (close to the fixed-wheel car, which damps it) while the slip angle still
/// settles where the stick asks. The model (rear and front axle stiffness and the
/// tyres' relaxation fitted to this car's measured yaw responses) gives the fastest rate
/// for a damping ratio of 0.5 as about 13 /s at 60 km/h, 5.3 at 80, 3.0 at 100 and
/// 1.8 at 120, falling as about v^-2.7; on the simulation 12 (59 km/h / v)^2.5 keeps
/// the stick pulse at a damping ratio of 0.74 or more at every speed tested to 200 km/h
/// (5.7 /s at 80, 2.1 at 120, 1.0 at 160, 0.6 at 200 km/h), and the old fixed 12 /s
/// up to 59 km/h, where it was already well damped.
pub fn servo_rate(v: f64) -> f64 {
    SERVO_RATE * (SERVO_V / v.abs().max(0.1)).powf(2.5).min(1.0)
}

/// Largest stick steering fraction at speed `v` [m/s] with `lock` [deg] at full lock:
/// the road-wheel angle for a `STICK_GRIP` corner at this speed plus the margin for the
/// tyres' slip (together about the grip peak, see the constants), plus whatever
/// the tail is already out by so there is always opposite lock available. `wheelbase` [m] is
/// the car's.
pub fn stick_steer_limit_wb(v: f64, rear_alpha: f64, lock: f64, wheelbase: f64) -> f64 {
    let v = v.abs().max(3.0);
    let kinematic = (wheelbase * STICK_GRIP * 9.81 / (v * v))
        .atan()
        .to_degrees();
    let fast = ((v - STICK_FAST_FROM) / (STICK_FAST_TO - STICK_FAST_FROM)).clamp(0.0, 1.0);
    let top = ((v - STICK_FAST_TO) / (STICK_TOP_V - STICK_FAST_TO)).clamp(0.0, 1.0);
    let margin = STICK_MARGIN
        + (STICK_MARGIN_FAST - STICK_MARGIN) * fast
        + (STICK_MARGIN_TOP - STICK_MARGIN_FAST) * top;
    let allowed = kinematic + margin + rear_alpha.abs().to_degrees();
    (allowed / lock.max(5.0)).min(1.0)
}

/// Weight of the stick's slide mode: 0 below SLIDE_FROM deg of rear slip angle, 1 from
/// SLIDE_TO (smooth in between); 0 with the aid off and below walking pace, where slip
/// angles mean nothing and the stick is a plain steering angle.
fn slide_weight(traction: bool, speed: f64, rear_alpha: f64) -> f64 {
    let ra =
        ((rear_alpha.abs().to_degrees() - SLIDE_FROM) / (SLIDE_TO - SLIDE_FROM)).clamp(0.0, 1.0);
    let slide = ra * ra * (3.0 - 2.0 * ra);
    if traction {
        ((speed - 2.0) / 3.0).clamp(0.0, 1.0) * slide
    } else {
        0.0
    }
}

/// The steering after one tick on the stick, from `steer`. `base`: the lock the flick's rates
/// are calibrated on [deg].
pub fn stick_steer(
    steer: f64,
    flick: &mut Flick,
    raw: &RawInput,
    aids: Aids,
    car: &CarSide,
    base: f64,
    dt: f64,
) -> f64 {
    let (speed, rear_alpha) = (car.speed, car.rear_alpha);
    let v = speed.abs();
    // A thumb-stick has ~1 cm of travel where a steering wheel has 1.3 turns, so
    // full stick maps to the lock a driver would actually use at this speed, not
    // to full lock. With the aid off the stick is raw full lock and a plain angle.
    // Extra lock only for opposite lock: the tail's slip angle has the sign of the
    // turn, so it widens the limit when the stick points the other way and never
    // lets the driver wind on more lock into a slide.
    let opposite = raw.steer * rear_alpha < 0.0;
    let extra = if opposite { rear_alpha } else { 0.0 };
    let lock = car.full_lock_deg.max(5.0);
    let limit = if aids.traction {
        stick_steer_limit_wb(v, extra, lock, car.wheelbase_m)
    } else {
        1.0
    };
    let stick = raw.steer.clamp(-1.0, 1.0);
    // Hands on the wheel (the tail not sliding): the stick sets the road-wheel angle,
    // stick x limit; centred = wheel held straight, so the front axle keeps its yaw
    // stiffness and damping and the car runs straight hands-off. At speed (fading in
    // from 90 to 180 km/h, where the car's own yaw damping is low) the hands also
    // catch the car's rotation relative to its path: YAW_CATCH deg of wheel against
    // each rad/s of body-slip rate.
    let gate = if aids.traction {
        ((speed - 2.0) / 3.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fast = ((v - CATCH_FROM) / (CATCH_TO - CATCH_FROM)).clamp(0.0, 1.0);
    let by_angle = stick * limit + gate * fast * YAW_CATCH * car.slip_rate / lock;
    // Tail out (rear slip angle fading in from SLIDE_FROM to SLIDE_TO): the hands go
    // light and the caster turns the wheel towards the front axle's path (opposite
    // lock); the stick then sets how far the front tyres point away from that path
    // (their slip angle, STICK_SLIP at full stick), plus the catch at any speed: the
    // hands unwind the countersteer as the car rotates back and add to it while the
    // slide grows (YAW_CATCH deg of front slip per rad/s of body-slip rate), which
    // stops the swing back from becoming a tank-slapper. The road-wheel angle d [deg]
    // moves as
    //     dd/dt = servo_rate(u) * (STICK_SLIP * stick + catch - front slip angle).
    let catch = YAW_CATCH * car.slip_rate;
    let by_slip = (steer + (stick * STICK_SLIP + catch - car.front_alpha.to_degrees()) / lock)
        .clamp(-1.0, 1.0);
    let w = slide_weight(aids.traction, speed, rear_alpha);
    let target = w * by_slip + (1.0 - w) * by_angle;
    // The yaw mode's speed is the forward speed along the car (u in the bicycle
    // model): speed x cos(rear slip angle), so in a drift (tail out 35 deg at
    // 60 km/h is 49 km/h forward) the servo stays at its low-speed rate.
    // Stick-to-angle (parking, or the aid off) follows at the low-speed rate.
    let u = v * rear_alpha.cos().max(0.0);
    let k = w * servo_rate(u) + (1.0 - w) * SERVO_RATE;
    let mut step = ((target - steer) * k).clamp(-10.0, 10.0) * dt;
    if aids.flick {
        // Flick steering (see FLICK_EDGE): with the tail in, the wheel moves towards
        // the angle mode's target at the flick's rates instead of the servo's.
        // With the tail out (past SLIDE_FROM, where the slide mode starts; also with
        // the aid off) the law is as above, so catching a slide is exactly as
        // without flicks.
        let travel = raw.stick_travel.map_or_else(
            || unshape(stick.abs(), PAD_CURVE).copysign(stick),
            |t| t.clamp(-1.0, 1.0),
        );
        let converged = (target - steer).abs() < FLICK_CONVERGED;
        let sliding = rear_alpha.abs().to_degrees() > SLIDE_FROM && speed > 2.0;
        if flick.step(travel, converged, sliding, dt) {
            let (turn_rate, centre_rate) = flick_rates(v, lock, base);
            let rate = key_rate(steer, by_angle, turn_rate, centre_rate);
            step = towards(steer, by_angle, rate, rate, dt) - steer;
        }
    } else {
        *flick = Flick::default();
    }
    // Hands, not a thumb: the angle mode's share moves no faster than `HAND_SPEED`.
    let cap = hand_rate_for(car.wheel_turn_deg) * dt;
    step = w * step + (1.0 - w) * step.clamp(-cap, cap);
    (steer + step).clamp(-1.0, 1.0)
}

/// The stick position a thumb that knows the law uses (the drift driver model) to ask
/// for the road-wheel lock fraction `target` while the tail is in, and for the front
/// slip angle `slip` [deg, positive to the right] while it is out (blended as the law
/// blends its two modes).
#[cfg(test)]
pub fn stick_for(target: f64, slip: f64, aids: Aids, car: &CarSide) -> f64 {
    let (speed, rear_alpha) = (car.speed, car.rear_alpha);
    let lock = car.full_lock_deg.max(5.0);
    let extra = if target * rear_alpha < 0.0 {
        rear_alpha
    } else {
        0.0
    };
    let limit = if aids.traction {
        stick_steer_limit_wb(speed.abs(), extra, lock, car.wheelbase_m)
    } else {
        1.0
    };
    let w = slide_weight(aids.traction, speed, rear_alpha);
    ((w * slip / lock + (1.0 - w) * target) / (w * STICK_SLIP / lock + (1.0 - w) * limit))
        .clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::super::curve::Curve;
    use super::super::tests::{busy, stick_raw, Rig};
    use super::super::{TEST_BASE_LOCK_DEG, WHEEL_TURN};
    use super::*;

    #[test]
    fn stick_holds_the_wheel_and_countersteers_only_in_a_slide() {
        let stick = |steer: f64| RawInput {
            steer,
            analog_steer: true,
            ..Default::default()
        };
        let run = |s: &mut Rig, raw: &RawInput, v: f64, rear_alpha: f64| {
            for _ in 0..1000 {
                s.step(raw, v, 0.0, rear_alpha);
            }
            s.hands.steer
        };
        // Tail in: centred = wheel straight whatever the front slip angle (the slip law
        // used to follow it); held = the limited angle.
        let mut s = Rig::default();
        s.car.front_alpha = 0.05;
        s.hands.steer = 0.1;
        assert!(run(&mut s, &stick(0.0), 25.0, 0.02).abs() < 1e-3);
        let lim = stick_steer_limit_wb(25.0, 0.0, s.car.full_lock_deg, STICK_WHEELBASE);
        assert!((run(&mut s, &stick(1.0), 25.0, 0.02) - lim).abs() < 1e-3);
        // Tail out 15 deg (a left-hand slide: rear slip angle negative), stick centred: the
        // wheel turns towards the front axle's path (front slip angle to zero: opposite lock).
        let mut s = Rig::default();
        for _ in 0..1000 {
            // A crude front axle: its slip angle is the wheel angle minus its path's angle
            // (the path 10 deg to the right of the nose).
            s.car.front_alpha = (s.hands.steer * s.car.full_lock_deg - 10.0).to_radians();
            s.step(&stick(0.0), 12.0, 0.0, -15f64.to_radians());
        }
        assert!(
            (s.hands.steer * s.car.full_lock_deg - 10.0).abs() < 0.2,
            "opposite lock {:.2} deg",
            s.hands.steer * s.car.full_lock_deg
        );
        // The catch: rotating back towards straight (body-slip rate against the slide)
        // unwinds that countersteer.
        let held = s.hands.steer;
        s.car.slip_rate = -0.5;
        s.step(&stick(0.0), 12.0, 0.0, -15f64.to_radians());
        s.car.front_alpha = (s.hands.steer * s.car.full_lock_deg - 10.0).to_radians();
        let mut t = s;
        run(&mut t, &stick(0.0), 12.0, -15f64.to_radians());
        assert!(t.hands.steer < held, "{} vs {held}", t.hands.steer);
        // The drift driver's inverse: the stick it picks gives the target it asked for.
        let mut s = Rig::default();
        s.car.front_alpha = 0.02;
        s.car.speed = 25.0;
        s.car.rear_alpha = 0.02;
        let k = stick_for(0.08, 0.0, s.aids, &s.car);
        assert!((run(&mut s, &stick(k), 25.0, 0.02) - 0.08).abs() < 1e-3);
    }

    /// The stick law before flick steering, verbatim: the reference for "flick off".
    fn legacy_stick(s: &mut Rig, raw: &RawInput, speed: f64, rear_alpha: f64, dt: f64) {
        let v = speed.abs();
        let opposite = raw.steer * rear_alpha < 0.0;
        let extra = if opposite { rear_alpha } else { 0.0 };
        let lock = s.car.full_lock_deg.max(5.0);
        let limit = if s.aids.traction {
            stick_steer_limit_wb(v, extra, lock, STICK_WHEELBASE)
        } else {
            1.0
        };
        let stick = raw.steer.clamp(-1.0, 1.0);
        let gate = if s.aids.traction {
            ((speed - 2.0) / 3.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fast = ((v - CATCH_FROM) / (CATCH_TO - CATCH_FROM)).clamp(0.0, 1.0);
        let by_angle = stick * limit + gate * fast * YAW_CATCH * s.car.slip_rate / lock;
        let catch = YAW_CATCH * s.car.slip_rate;
        let by_slip = (s.hands.steer
            + (stick * STICK_SLIP + catch - s.car.front_alpha.to_degrees()) / lock)
            .clamp(-1.0, 1.0);
        let w = slide_weight(s.aids.traction, speed, rear_alpha);
        let target = w * by_slip + (1.0 - w) * by_angle;
        let u = v * rear_alpha.cos().max(0.0);
        let k = w * servo_rate(u) + (1.0 - w) * SERVO_RATE;
        let step = ((target - s.hands.steer) * k).clamp(-10.0, 10.0) * dt;
        let cap = hand_rate_for(WHEEL_TURN) * dt;
        let step = w * step + (1.0 - w) * step.clamp(-cap, cap);
        s.hands.steer = (s.hands.steer + step).clamp(-1.0, 1.0);
    }

    #[test]
    fn flick_off_is_the_plain_stick_bit_for_bit() {
        for aid in [true, false] {
            let mut s = Rig::with(aid, false);
            let mut r = s;
            for (k, (x, v, ra, fa, sr)) in busy(60_000).into_iter().enumerate() {
                s.car.front_alpha = fa;
                s.car.slip_rate = sr;
                r.car.front_alpha = fa;
                r.car.slip_rate = sr;
                let raw = RawInput {
                    stick_travel: Some(x),
                    ..stick_raw(x)
                };
                s.step(&raw, v, 0.0, ra);
                legacy_stick(&mut r, &raw, v, ra, 0.001);
                assert_eq!(
                    s.hands.steer.to_bits(),
                    r.hands.steer.to_bits(),
                    "aid {aid}, step {k}"
                );
            }
        }
    }

    /// Run `raw` for `ms` milliseconds at `v` m/s (tail in); the wheel and whether flicking.
    fn hold(s: &mut Rig, raw: &RawInput, v: f64, ms: usize) -> (f64, bool) {
        for _ in 0..ms {
            s.step(raw, v, 0.0, 0.0);
        }
        (s.hands.steer, s.hands.flick.on)
    }

    fn travel(t: f64) -> RawInput {
        RawInput {
            stick_travel: Some(t),
            ..stick_raw(Curve::PAD.apply_signed(t))
        }
    }

    #[test]
    fn flick_enters_at_the_edge_and_steers_at_its_own_rates() {
        let v = 60.0 / 3.6;
        let lock = Rig::default().car.full_lock_deg;
        let (turn, centre) = flick_rates(v, lock, TEST_BASE_LOCK_DEG);
        // A slow push (0.5 travel/s) is proportional until the edge.
        let mut s = Rig::default();
        let mut off = Rig::with(true, false);
        for i in 0..=1700 {
            let raw = travel(i as f64 * 0.0005);
            s.step(&raw, v, 0.0, 0.0);
            off.step(&raw, v, 0.0, 0.0);
            let t = i as f64 * 0.0005;
            assert_eq!(s.hands.flick.on, t >= FLICK_EDGE, "travel {t}");
            if t < FLICK_EDGE {
                assert_eq!(s.hands.steer, off.hands.steer);
            }
        }
        // A 100 ms flick from the centre: the wheel turns at the flick's turn rate
        // (the stick's speed alone starts it), then returns at its centring rate.
        let mut s = Rig::default();
        let (a, on) = hold(&mut s, &travel(1.0), v, 100);
        assert!(on && (a - 0.1 * turn).abs() < 1e-9, "{a} vs {}", 0.1 * turn);
        let (b, on) = hold(&mut s, &travel(0.0), v, 10);
        assert!(on && (a - b - 0.01 * centre).abs() < 1e-9);
        // The plain stick would be over half way to the limit (as far as hands get).
        let mut p = Rig::with(true, false);
        let (c, _) = hold(&mut p, &travel(1.0), v, 100);
        let lim = stick_steer_limit_wb(v, 0.0, lock, STICK_WHEELBASE);
        assert!(
            c > 0.5 * lim && a < 0.3 * lim,
            "plain {c}, flick {a}, limit {lim}"
        );
    }

    #[test]
    fn flick_enters_on_fast_motion_and_hands_back_to_the_servo() {
        let v = 60.0 / 3.6;
        // Snapped to 60 % travel (not the edge) and held: rate-limited while it moves, then
        // the plain stick's servo from wherever the wheel is.
        let mut s = Rig::default();
        let (_, on) = hold(&mut s, &travel(0.6), v, 1);
        assert!(on, "fast motion starts a flick");
        let mut n = 1;
        while s.hands.flick.on {
            hold(&mut s, &travel(0.6), v, 1);
            n += 1;
        }
        // Fast for about STICK_SPEED_TAU ln(0.6 / (FLICK_SPEED STICK_SPEED_TAU)), then FLICK_SETTLE.
        let expect =
            STICK_SPEED_TAU * (0.6f64 / (FLICK_SPEED * STICK_SPEED_TAU)).ln() + FLICK_SETTLE;
        assert!(
            ((n as f64) * 0.001 - expect).abs() < 0.003,
            "{n} ms vs {expect}"
        );
        let (a, _) = hold(&mut s, &travel(0.6), v, 1000);
        let mut p = Rig::with(true, false);
        let (b, _) = hold(&mut p, &travel(0.6), v, 1000);
        assert!((a - b).abs() < 1e-5, "{a} vs {b}");
    }

    #[test]
    fn flick_ends_when_the_wheel_is_back_on_the_stick() {
        let v = 100.0 / 3.6;
        let lock = Rig::default().car.full_lock_deg;
        let (turn, centre) = flick_rates(v, lock, TEST_BASE_LOCK_DEG);
        let mut s = Rig::default();
        hold(&mut s, &travel(1.0), v, 300);
        let peak = s.hands.steer;
        assert!((peak - 0.3 * turn).abs() < 1e-9);
        // Let go: back at the centring rate, flicking until centred (not when the stick
        // has settled), then the plain stick.
        let mut t = 0;
        while s.hands.flick.on {
            hold(&mut s, &travel(0.0), v, 1);
            t += 1;
            assert!(t < 1000);
        }
        let expect = (peak / centre * 1000.0).ceil() as i32;
        assert!((t - expect).abs() <= 1, "{t} ms vs {expect}");
        assert!(s.hands.steer.abs() < FLICK_CONVERGED);
        // Back to centre, then a slow move: proportional again.
        let mut p = Rig::with(true, false);
        hold(&mut s, &travel(0.0), v, 500);
        hold(&mut p, &travel(0.0), v, 500);
        for i in 0..500 {
            let raw = travel(0.4 * i as f64 / 500.0);
            s.step(&raw, v, 0.0, 0.0);
            p.step(&raw, v, 0.0, 0.0);
            assert!(!s.hands.flick.on);
        }
        assert!((s.hands.steer - p.hands.steer).abs() < 1e-6);
        // Held at the edge: the same angle as the plain stick in the end.
        let (a, _) = hold(&mut s, &travel(1.0), v, 3000);
        let (b, _) = hold(&mut p, &travel(1.0), v, 3000);
        assert!((a - b).abs() < 1e-9, "{a} vs {b}");
    }

    #[test]
    fn a_slide_is_caught_exactly_as_without_flicks() {
        // Tail out 15 deg to the right, slowly coming back in (the slide mode fading out
        // past SLIDE_FROM half way): full stick to opposite lock for 0.3 s, a flick back,
        // then held at the edge past the end of the slide and let go. Bit for bit the
        // plain stick, aid on or off: no flick starts or carries on while the tail is out, and a stick
        // still at the edge from the slide is not a flick when the tail comes back in.
        // The same with the aid off (no slide mode: the plain stick is a raw angle).
        let v = 50.0 / 3.6;
        for aid in [true, false] {
            let mut s = Rig::with(aid, true);
            let mut p = Rig::with(aid, false);
            for i in 0..3000 {
                let ra = (15.0 - 0.01 * i as f64).max(0.0).to_radians();
                let x = match i {
                    0..300 => -1.0,
                    300..340 => 1.0,
                    340..2000 => -1.0,
                    _ => 0.0,
                };
                for q in [&mut s, &mut p] {
                    q.car.front_alpha =
                        (q.hands.steer * q.car.full_lock_deg + 10.0).to_radians() * 0.3;
                    q.car.slip_rate = -0.2;
                    q.step(&travel(x), v, 0.0, ra);
                }
                assert_eq!(
                    s.hands.steer.to_bits(),
                    p.hands.steer.to_bits(),
                    "aid {aid}, step {i}"
                );
            }
        }
        // The same flick with the tail in is a flick.
        let mut s = Rig::default();
        assert!(hold(&mut s, &travel(-1.0), v, 10).1);
    }

    #[test]
    fn stick_travel_defaults_to_the_pad_curve() {
        // A script's stick value (after the default curve) gives the same as the travel.
        let mut a = Rig::default();
        let mut b = Rig::default();
        for (x, v, ra, _, _) in busy(20_000) {
            let t = travel(x);
            a.step(&t, v, 0.0, ra);
            b.step(&stick_raw(t.steer), v, 0.0, ra);
            assert!((a.hands.steer - b.hands.steer).abs() < 1e-9);
        }
    }

    /// The stick turns the wheel no faster than hands can (`HAND_SPEED`), aid on or off,
    /// flick steering on or off; a slow stick is not held back.
    #[test]
    fn stick_is_limited_to_hand_speed() {
        for (aid, flick) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut s = Rig::with(aid, flick);
            let mut worst = 0.0f64;
            for _ in 0..100 {
                let before = s.hands.steer;
                s.step(&travel(1.0), 5.0, 0.0, 0.0);
                worst = worst.max((s.hands.steer - before) / 0.001);
            }
            assert!(
                worst <= hand_rate_for(WHEEL_TURN) + 1e-9,
                "aid {aid} flick {flick}: {worst}"
            );
            // 0.1 s of full stick is at most 80 deg of steering wheel.
            assert!(
                s.hands.steer <= 0.1 * hand_rate_for(WHEEL_TURN) + 1e-9,
                "{}",
                s.hands.steer
            );
        }
        // Aid off, plain stick: the limit is what holds it (it was 70 % of full lock in 0.1 s).
        let mut s = Rig::with(false, false);
        for _ in 0..100 {
            s.step(&travel(1.0), 5.0, 0.0, 0.0);
        }
        assert!(
            (s.hands.steer - 0.1 * hand_rate_for(WHEEL_TURN)).abs() < 1e-6,
            "{}",
            s.hands.steer
        );
        assert!((hand_rate_for(WHEEL_TURN) - 2.614).abs() < 1e-3);
    }
}
