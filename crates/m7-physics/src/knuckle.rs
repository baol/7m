//! Steering knuckles at the ends of a rigid axle: how a live axle steers.
//!
//! Each end of the axle carries a knuckle that turns about an inclined pin fixed in the
//! axle. A track rod joins the two knuckles; a drag link runs from the steering box's drop
//! arm, on the frame, to one of them. The steer angles are not inputs: the box places the
//! drop arm's ball, the drag link's length then sets one knuckle's angle wherever the axle
//! is, and the track rod's length sets the other's. So the axle's rise, roll and wind-up
//! steer the car a little (bump steer), and the lock differs between the inner and the
//! outer wheel as the arms' angles have it.
//!
//! The pin leans inwards (its inclination) and back (its caster) and stands inboard of the
//! wheel, so a knuckle's turning moves the wheel's centre, leans the wheel and lifts the
//! car. All of it follows from turning the wheel about the pin.
//!
//! Forces: the knuckles have no inertia of their own about their pins (it is lumped in the
//! axle, wheels straight ahead), so the moments about each pin balance at every instant.
//! The tyre's force and moment, the brake, the half shaft's joint and the turning wheel's
//! gyroscopic moment give a moment about each pin; the track rod carries the far one's to
//! the knuckle with the drag link, and the drag link carries the sum to the frame. The
//! drag link's force acts on the axle at its ball and, opposite, on the frame at the drop
//! arm's: the rest of the wheels' load goes through the pins, inside the axle. With this
//! the linkage neither makes nor loses energy.
//!
//! The lock is the drop arm's alone: a knuckle's own stop on the axle is not here. With the
//! axle hanging, the drag link's length adds to the lock one way and takes from it the other
//! (`the_lock_with_the_axle_hanging` in the tests has the size). The rods are checked to reach
//! at full lock with the wheels on their stops when the car is built (`Car::new`).
//!
//! Left out: friction in the steering box, shimmy (it needs the knuckles' inertia), play and friction in the joints, the
//! rods' stretch, the knuckles' weight about their pins, and the shift of the axle's mass
//! centre as they turn. The box is carried at its frame node: the frame as a whole takes the
//! drag link's force where it acts, but the frame's flexing takes it at the node, without its moment
//! about the node, and the node's own turning does not move the ball. The half shaft's joint is taken as one of constant velocity
//! centred on the pin: a single cross joint has a torque that swings twice a turn about
//! that mean.

use crate::suspension::Kinematics;
use nalgebra::{Matrix3, Rotation3, Vector3};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Steering knuckles of a rigid axle, their rods and the drop arm. Points are design
/// positions [m] with the wheels straight ahead.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Knuckles {
    /// Two points on the right-hand pin's axis (its ball joints or bearings); the left is
    /// the mirror image. Only the line through them matters.
    pub lower_joint: Vector3<f64>,
    pub upper_joint: Vector3<f64>,
    /// The track rod's ball on the right-hand knuckle's arm; the left is the mirror image.
    pub track_rod_ball: Vector3<f64>,
    /// The drag link's ball on the knuckle it steers: the right-hand one with z above 0, the
    /// left-hand one with z below.
    pub drag_link_ball: Vector3<f64>,
    /// Frame node (full name) that carries the steering box.
    pub box_node: String,
    /// The drop arm: its ball, a point on its shaft's axis, and the axis. It swings about
    /// the axis by the right-hand rule for a positive `Telemetry::rack`, which for this kind
    /// is the ball's way along its arc.
    pub drop_arm_ball: Vector3<f64>,
    pub drop_arm_shaft: Vector3<f64>,
    pub drop_arm_axis: Vector3<f64>,
}

impl Knuckles {
    /// The drop arm's length: from its shaft's axis to its ball [m].
    pub fn drop_arm_length(&self) -> f64 {
        let s = self.drop_arm_axis.normalize();
        let d = self.drop_arm_ball - self.drop_arm_shaft;
        (d - s * s.dot(&d)).norm()
    }

    /// What of it cannot be built, if anything.
    pub fn fault(&self) -> Option<&'static str> {
        let pin = self.upper_joint - self.lower_joint;
        // (written so that a figure that is no number is a fault too)
        let long = |v: f64| v > 1e-3;
        if !long(pin.norm()) {
            return Some("lower_joint and upper_joint are one point");
        }
        if pin.y <= 0.0 || !(self.lower_joint.z > 0.0 && self.upper_joint.z > 0.0) {
            return Some("lower_joint and upper_joint are given for the right (z above 0), the upper one above");
        }
        let arm = |p: Vector3<f64>| (p - self.lower_joint).cross(&pin.normalize()).norm();
        let drag = Vector3::new(self.drag_link_ball.x, self.drag_link_ball.y, self.drag_link_ball.z.abs());
        if !(long(arm(self.track_rod_ball)) && long(arm(drag))) {
            return Some("track_rod_ball and drag_link_ball stand off the pin's axis");
        }
        if self.track_rod_ball.z <= 0.0 {
            return Some("track_rod_ball is given for the right (z above 0)");
        }
        if !(long(self.drop_arm_axis.norm()) && long(self.drop_arm_length())) {
            return Some("drop_arm_ball stands off its shaft's axis, and drop_arm_axis has a length");
        }
        if !long((self.drag_link_ball - self.drop_arm_ball).norm()) {
            return Some("drag_link_ball and drop_arm_ball are one point");
        }
        None
    }
}

/// Knuckles as built into a car: points relative to the axle's mass centre at design, left
/// then right.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KnucklePair {
    /// The axle's assembly.
    pub asm: usize,
    pin: [Vector3<f64>; 2],
    axis: [Vector3<f64>; 2],
    wheel: [Vector3<f64>; 2],
    track: [Vector3<f64>; 2],
    track_length: f64,
    /// The knuckle with the drag link, its ball, and the link's length.
    side: usize,
    drag: Vector3<f64>,
    drag_length: f64,
    /// Which of a rod's two solutions is the design's, for the drag link and the track rod.
    root: [f64; 2],
    /// The steering box's frame node, the shaft's point from it, the arm and its axis.
    pub pickup: usize,
    shaft: Vector3<f64>,
    arm: Vector3<f64>,
    arm_axis: Vector3<f64>,
    arm_length: f64,
    /// Whether the driver steers it (the front axle).
    steered: bool,
}

/// The knuckles at one instant, chassis axes; points relative to the axle's mass centre.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KnuckleMotion {
    /// How fast each knuckle turns about its pin [rad/s] (positive to the left).
    pub rate: [f64; 2],
    /// Design axes to chassis axes, for each knuckle.
    pub rot: [Matrix3<f64>; 2],
    pub axis: [Vector3<f64>; 2],
    pub pin: [Vector3<f64>; 2],
    pub wheel: [Vector3<f64>; 2],
    pub track: [Vector3<f64>; 2],
    pub drag: Vector3<f64>,
    /// The drop arm's ball (chassis frame), and the way it moves with the box.
    pub ball: Vector3<f64>,
    tangent: Vector3<f64>,
    /// Along the drag link to the knuckle; along the track rod to the far knuckle.
    drag_dir: Vector3<f64>,
    track_dir: Vector3<f64>,
}

/// The angle about `axis` at which an arm `u` from the pin ends at the distance `length`
/// from `d` (both from the pin): `|R u − d| = length`, one of its two solutions. None within a
/// degree of turn of where arm and rod come into one line, past which the rod does not reach.
fn turn(axis: &Vector3<f64>, u: &Vector3<f64>, d: &Vector3<f64>, length: f64, root: f64) -> Option<f64> {
    let along = axis * axis.dot(u);
    let across = u - along;
    let (a, b) = (d.dot(&across), d.dot(&axis.cross(&across)));
    let c = 0.5 * (u.norm_squared() + d.norm_squared() - length * length) - d.dot(&along);
    let cos = c / a.hypot(b);
    // (cos 1 degree = 0.99985; a figure that is no number fails too)
    if cos.is_nan() || cos.abs() > 0.99985 {
        return None;
    }
    let angle = b.atan2(a) + root * cos.acos();
    Some(angle - TAU * (angle / TAU).round())
}

/// Which solution of `turn` is the design's (no turn).
fn design_root(axis: &Vector3<f64>, u: &Vector3<f64>, d: &Vector3<f64>) -> Option<f64> {
    let length = (u - d).norm();
    [1.0, -1.0].into_iter().find(|&r| turn(axis, u, d, length, r).is_some_and(|t| t.abs() < 1e-6))
}

impl KnucklePair {
    /// The knuckles `k` on the axle with its mass centre at `cg` and its right wheel's centre
    /// at `wheel`; `node` is the box's pickup and its place, `caster` a change of the pins'
    /// caster [rad].
    pub fn new(k: &Knuckles, asm: usize, cg: Vector3<f64>, wheel: Vector3<f64>, node: (usize, Vector3<f64>), caster: f64, steered: bool) -> KnucklePair {
        assert!(k.fault().is_none(), "steering knuckles: {}", k.fault().unwrap_or_default());
        let two = |v: Vector3<f64>| [Vector3::new(v.x, v.y, -v.z), v];
        let mut upper = k.upper_joint;
        upper.x -= (upper.y - k.lower_joint.y) * caster.tan();
        let axis = two((upper - k.lower_joint).normalize());
        let pin = two(k.lower_joint).map(|p| p - cg);
        let track = two(k.track_rod_ball).map(|p| p - cg);
        let side = usize::from(k.drag_link_ball.z > 0.0);
        let drag = k.drag_link_ball - cg;
        let ball = k.drop_arm_ball - cg;
        let far = 1 - side;
        let dead = "steering knuckles: a rod is in line with its arm";
        let root = [
            design_root(&axis[side], &(drag - pin[side]), &(ball - pin[side])).expect(dead),
            design_root(&axis[far], &(track[far] - pin[far]), &(track[side] - pin[far])).expect(dead),
        ];
        KnucklePair {
            asm,
            pin,
            axis,
            wheel: two(wheel).map(|p| p - cg),
            track,
            track_length: (track[1] - track[0]).norm(),
            side,
            drag,
            drag_length: (drag - ball).norm(),
            root,
            pickup: node.0,
            shaft: k.drop_arm_shaft - node.1,
            arm: k.drop_arm_ball - k.drop_arm_shaft,
            arm_axis: k.drop_arm_axis.normalize(),
            arm_length: k.drop_arm_length(),
            steered,
        }
    }

    /// The knuckles with the axle at `k`, the box's node at `node` moving at `node_v`, and
    /// the drop arm's ball `rack.0` along its arc, moving at `rack.1`. None where a rod does
    /// not reach.
    pub fn motion(&self, k: &Kinematics, node: Vector3<f64>, node_v: Vector3<f64>, rack: (f64, f64)) -> Option<KnuckleMotion> {
        let (way, speed) = if self.steered { rack } else { (0.0, 0.0) };
        let swing = Rotation3::from_scaled_axis(self.arm_axis * (way / self.arm_length));
        let arm = swing * self.arm;
        let tangent = self.arm_axis.cross(&arm) / self.arm_length;
        let ball = node + self.shaft + arm;
        // The axle's frame: the drop arm's ball in it, then each rod's length.
        let to_axle = k.rot.transpose();
        let b = to_axle * (ball - k.pose.p);
        let (s, f) = (self.side, 1 - self.side);
        let mut angle = [0.0; 2];
        angle[s] = turn(&self.axis[s], &(self.drag - self.pin[s]), &(b - self.pin[s]), self.drag_length, self.root[0])?;
        let near = Rotation3::from_scaled_axis(self.axis[s] * angle[s]);
        let near_track = self.pin[s] + near * (self.track[s] - self.pin[s]);
        angle[f] = turn(&self.axis[f], &(self.track[f] - self.pin[f]), &(near_track - self.pin[f]), self.track_length, self.root[1])?;

        let own = [0, 1].map(|i| Rotation3::from_scaled_axis(self.axis[i] * angle[i]).into_inner());
        let at = |i: usize, p: Vector3<f64>| k.rot * (self.pin[i] + own[i] * (p - self.pin[i]));
        let axis = self.axis.map(|a| k.rot * a);
        let pin = self.pin.map(|p| k.rot * p);
        let track = [at(0, self.track[0]), at(1, self.track[1])];
        let drag = at(s, self.drag);
        let drag_dir = (k.pose.p + drag - ball) / self.drag_length;
        let track_dir = (track[f] - track[s]) / self.track_length;
        // Rates: neither rod changes its length.
        let ball_v = node_v + tangent * speed;
        let mut rate = [0.0; 2];
        rate[s] = drag_dir.dot(&(ball_v - k.v - k.w.cross(&drag))) / drag_dir.dot(&axis[s].cross(&(drag - pin[s])));
        rate[f] = rate[s] * track_dir.dot(&axis[s].cross(&(track[s] - pin[s]))) / track_dir.dot(&axis[f].cross(&(track[f] - pin[f])));
        Some(KnuckleMotion {
            rate,
            rot: own.map(|r| k.rot * r),
            axis,
            pin,
            wheel: [at(0, self.wheel[0]), at(1, self.wheel[1])],
            track,
            drag,
            ball,
            tangent,
            drag_dir,
            track_dir,
        })
    }

    /// The drag link's force on its knuckle that balances the moments `m` about the pins
    /// (left, right), and the force along its arc that the drop arm's ball takes from it.
    pub fn drag_link(&self, n: &KnuckleMotion, m: [f64; 2]) -> (Vector3<f64>, f64) {
        let (s, f) = (self.side, 1 - self.side);
        let arm = |i: usize, dir: &Vector3<f64>, p: &Vector3<f64>| dir.dot(&n.axis[i].cross(&(p - n.pin[i])));
        // (the track rod's push on the far knuckle, the opposite one on the near)
        let rod = -m[f] / arm(f, &n.track_dir, &n.track[f]);
        let link = (rod * arm(s, &n.track_dir, &n.track[s]) - m[s]) / arm(s, &n.drag_dir, &n.drag);
        let force = n.drag_dir * link;
        (force, -force.dot(&n.tangent))
    }
}

impl KnuckleMotion {
    /// Moment about a knuckle's pin of a half shaft that drives its wheel with `torque` about
    /// the wheel's axis `wheel`, through a joint of constant velocity at the pin from a shaft
    /// about `shaft`. The joint's torque lies half way between the two axes, with `torque`
    /// about each; what it has beyond the wheel's own is the knuckle's.
    pub fn shaft_moment(&self, side: usize, wheel: &Vector3<f64>, shaft: &Vector3<f64>, torque: f64) -> f64 {
        let joint = (wheel + shaft) / (1.0 + wheel.dot(shaft));
        self.axis[side].dot(&(joint - wheel)) * torque
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::suspension::Pose;
    use nalgebra::UnitQuaternion;

    /// The knuckles of the tests' car (`tests/data/steered-axle.ron`), rounded, or with the
    /// drag link on the left-hand knuckle.
    fn pair(left: bool) -> KnucklePair {
        let z = if left { -1.0 } else { 1.0 };
        let k = Knuckles {
            lower_joint: Vector3::new(1.198, 0.24, 0.621),
            upper_joint: Vector3::new(1.174, 0.46, 0.582),
            track_rod_ball: Vector3::new(1.345, 0.32, 0.662),
            drag_link_ball: Vector3::new(1.337, 0.37, 0.660 * z),
            box_node: "SB_l".into(),
            drop_arm_ball: Vector3::new(1.337, 0.42, -0.151),
            drop_arm_shaft: Vector3::new(1.505, 0.42, -0.151),
            drop_arm_axis: Vector3::new(0.0, 1.0, 0.0),
        };
        KnucklePair::new(&k, 0, Vector3::new(1.186, 0.35, 0.02), Vector3::new(1.186, 0.35, 0.7085), (0, Vector3::new(1.5, 0.48, -0.35)), 0.0, true)
    }

    /// The axle moved from design by `at` (place, turn) and moving at `v`, `w`.
    fn axle(p: Vector3<f64>, turn: Vector3<f64>, v: Vector3<f64>, w: Vector3<f64>) -> Kinematics {
        let mut k = Kinematics::empty();
        k.pose = Pose { p: Vector3::new(1.186, 0.35, 0.02) + p, q: UnitQuaternion::from_scaled_axis(turn) };
        k.rot = k.pose.q.to_rotation_matrix().into_inner();
        k.v = v;
        k.w = w;
        k
    }

    fn cases() -> impl Iterator<Item = (KnucklePair, f64, Vector3<f64>, Vector3<f64>)> {
        [false, true].into_iter().flat_map(|left| {
            [-0.07, 0.0, 0.04].into_iter().flat_map(move |way| {
                [0.0, 1.0].into_iter().map(move |much| {
                    (pair(left), way, Vector3::new(0.01, 0.04, -0.005) * much, Vector3::new(0.05, 0.01, -0.03) * much)
                })
            })
        })
    }

    /// The knuckles' rates are those of their angles, by differences, and both rods keep
    /// their length.
    #[test]
    fn rates_are_the_angles_differences() {
        let node = Vector3::new(1.5, 0.48, -0.35);
        let (v, w) = (Vector3::new(0.1, 0.5, -0.2), Vector3::new(0.7, -0.1, 0.3));
        let (node_v, speed) = (Vector3::new(0.02, -0.03, 0.04), 0.3);
        for (n, way, p, turn) in cases() {
            let at = |t: f64| {
                let q = UnitQuaternion::from_scaled_axis(w * t) * UnitQuaternion::from_scaled_axis(turn);
                n.motion(&axle(p + v * t, q.scaled_axis(), v, w), node + node_v * t, node_v, (way + speed * t, speed)).expect("reaches")
            };
            let h = 1e-5;
            let (a, m, b) = (at(-h), at(0.0), at(h));
            for i in 0..2 {
                let spin = (b.rot[i] * a.rot[i].transpose() - a.rot[i] * b.rot[i].transpose()) / (4.0 * h);
                let by_difference = Vector3::new(spin[(2, 1)], spin[(0, 2)], spin[(1, 0)]);
                let given = w + m.axis[i] * m.rate[i];
                assert!((by_difference - given).norm() < 1e-6, "{by_difference:?} {given:?}");
            }
            assert!(((m.track[1] - m.track[0]).norm() - n.track_length).abs() < 1e-12);
            let drag = axle(p, turn, v, w).pose.p + m.drag - m.ball;
            assert!((drag.norm() - n.drag_length).abs() < 1e-12);
        }
    }

    /// Virtual work: whatever loads the wheels take and however axle, frame and steering move, the
    /// power of the loads on the turning wheels and of the frame on the drag link is the power
    /// of the same forces on the rigid axle. So the linkage neither makes nor loses energy.
    #[test]
    fn the_linkage_passes_on_all_the_power() {
        let node = Vector3::new(1.5, 0.48, -0.35);
        let (v, w) = (Vector3::new(0.1, 0.5, -0.2), Vector3::new(0.7, -0.1, 0.3));
        let (node_v, speed) = (Vector3::new(0.02, -0.03, 0.04), 0.3);
        let load = [
            (Vector3::new(900.0, 3100.0, -1500.0), Vector3::new(20.0, -60.0, 300.0)),
            (Vector3::new(-400.0, 2500.0, -900.0), Vector3::new(-10.0, 45.0, -500.0)),
        ];
        for (n, way, p, turn) in cases() {
            let m = n.motion(&axle(p, turn, v, w), node, node_v, (way, speed)).expect("reaches");
            let mut about = [0.0; 2];
            let (mut on_wheels, mut on_axle) = (0.0, 0.0);
            for i in 0..2 {
                let (f, t) = load[i];
                // Where the road pushes: under the wheel, off its middle.
                let r = m.wheel[i] + Vector3::new(0.03, -0.35, 0.01);
                about[i] = m.axis[i].dot(&((r - m.pin[i]).cross(&f) + t));
                let turning = m.axis[i] * m.rate[i];
                on_axle += f.dot(&(v + w.cross(&r))) + t.dot(&w);
                on_wheels += f.dot(&(v + w.cross(&r) + turning.cross(&(r - m.pin[i])))) + t.dot(&(w + turning));
            }
            let (link, on_arm) = n.drag_link(&m, about);
            let ball_v = node_v + m.tangent * speed;
            on_wheels += link.dot(&ball_v);
            on_axle += link.dot(&(v + w.cross(&m.drag)));
            assert!((on_wheels - on_axle).abs() < 1e-9 * on_axle.abs().max(1e3), "{on_wheels} {on_axle}");
            assert!((on_arm + link.dot(&m.tangent)).abs() < 1e-9);
        }
    }

    /// A rod that does not reach has no pose, and says so instead of a figure.
    #[test]
    fn a_rod_that_does_not_reach_is_told() {
        let far = Vector3::new(1.5, 0.48, -0.75);
        assert!(pair(false).motion(&axle(Vector3::zeros(), Vector3::zeros(), Vector3::zeros(), Vector3::zeros()), far, Vector3::zeros(), (0.0, 0.0)).is_none());
    }
}
