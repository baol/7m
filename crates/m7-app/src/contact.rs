//! Contact between the car and the static world (guard rails, barriers, walls,
//! buildings, poles, parked cars): the car's structure crushes (elastic-plastic, per car
//! piece face) and guard rails deflect (elastic-plastic, per rail node), so an impact
//! follows force plateaus of real structures instead of a rigid penalty spring; see
//! `resolve` and docs/design.md. Forces go into the physics through
//! `Car::add_external_force`, recomputed before every 1 ms physics call.
//!
//! Geometry is in world coordinates whatever the car's attitude: each car piece is a box
//! in the chassis frame, an obstacle a vertical prism (a thick line, a post or a box)
//! between two heights. The part of a piece's box inside the obstacle's height range is
//! projected on the ground plane and tested there, so the contact normal is horizontal
//! (the obstacle's face) and the force acts at the height where the two overlap. A piece
//! whose box centre is above the top of a line obstacle (a car dropped or rolled onto a
//! rail, a barrier or a wall) bears on its top edges instead, with the face that looked
//! down when the contact started, along that face's normal. Each face's normal force
//! gives back no more work than it took in (see `resolve`). The physics owns the ground.

use crate::layout::{Layout, Obstacle, ObstacleKind, Shape};
use m7_physics::nalgebra::{Isometry3, Point3, Vector3};
use m7_physics::Car;
use m7_scene::one_world::{Give, Push, W_BEAM};

/// Simple car footprint: rectangles in the chassis frame, `(x0, x1, z0, z1, front)`.
/// `front` is the front lower edge (chassis frame Y): the lower edge of the part of the
/// piece ahead of the front wheels' front, where a cone met nose-on touches (`cones`);
/// the rest of the piece reaches down to its `PIECE_Y` lower edge, as for the world
/// contacts, which use the vertical extents only. On the body it is the drawn body's
/// lowest point there across its middle (measured: `cones::tests`); on a tyre, the
/// ground, its own lower edge.
pub const CAR_PIECES: [(f64, f64, f64, f64, f64); 5] = [
    // Body: nose cone tip to rear panel, cockpit width; the nose's underside, 0.12 m off
    // the ground where it meets the bonnet (`car_view::body_mesh`).
    (-1.42, 1.72, -0.50, 0.50, 0.12),
    // Front wheels / cycle wings.
    (0.81, 1.41, -0.80, -0.54, 0.0),
    (0.81, 1.41, 0.54, 0.80, 0.0),
    // Rear wheels / rear wings.
    (-1.43, -0.79, -0.80, -0.50, 0.0),
    (-1.43, -0.79, 0.50, 0.80, 0.0),
];

/// Vertical extent of each piece (chassis frame Y, the ground at 0) [m]: the body from
/// its floor to the scuttle and cockpit sides (the frame's nodes span 0.12-1.05 m, the
/// top being the narrow roll hoop), the wheel corners from the ground to the top of the
/// tyre (radius 0.27 m) and its cycle wing.
pub const PIECE_Y: [(f64, f64); 5] = [
    (0.10, 0.85),
    (0.0, 0.58),
    (0.0, 0.58),
    (0.0, 0.58),
    (0.0, 0.58),
];

/// A car's contact outline: five pieces (the body, then the wheel corners FL, FR, RL, RR)
/// as rectangles in the chassis frame (`CAR_PIECES`' layout) with their vertical extents
/// (`PIECE_Y`'s). Every car has the same five pieces, so the crush memory and the plateaus
/// (`car_plateau`) are shared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarShape {
    pub pieces: [(f64, f64, f64, f64, f64); 5],
    pub piece_y: [(f64, f64); 5],
}

/// The roadster: `CAR_PIECES` and `PIECE_Y`.
pub const ROADSTER_SHAPE: CarShape = CarShape {
    pieces: CAR_PIECES,
    piece_y: PIECE_Y,
};

/// Elastic (loading and unloading) stiffness of one car piece face [N/m]: the stiff
/// line a crushed structure springs back along, which sets the rebound (F^2 / 2k: 1 kJ
/// at 140 kN, 7 kJ at 370 kN; a restitution of 0.1-0.15, as in barrier tests).
pub const K_CAR: f64 = 1.0e7;
/// Damping on the elastic part of the normal force [N s/m], capped at `DAMP_CAP` of
/// that force (no force jump at first touch, no pull when separating).
pub const C_CONTACT: f64 = 2.0e3;
pub const DAMP_CAP: f64 = 0.3;
/// Low-speed regularisation of the sliding friction [N s/m].
pub const CT_CONTACT: f64 = 1.5e4;
/// A guard rail's dent spreads to the neighbouring nodes (`one_world::RAIL_NODE` apart)
/// with at most this slope (the beam is continuous: a 1 m dent is about 10 m long).
pub const RAIL_SLOPE: f64 = 0.2;
/// Contacts of one car piece closer than this, with normals within ~30 degrees, are one
/// contact (a car corner at the joint of two rail segments) [m].
const MERGE_DIST: f64 = 1.0;
const MERGE_COS: f64 = 0.866;
/// Car piece faces: 0 front +x, 1 rear -x, 2 right +z, 3 left -z, 4 top +y, 5 bottom -y.
pub const N_FACES: usize = 6;

/// Force-deflection plateau (yield force) of a crushing structure: piecewise linear
/// through `(deflection [m], force [N])` knots, then a backstop of `back` N/m (the
/// structure is used up: engine block, bulkhead, a rail on its flattened posts) up to
/// `cap`, the most the whole load path can carry before it gives way (mounts shear, the
/// floor folds, the rail tears off its posts): beyond that it deforms at `cap`.
#[derive(Clone, Copy, Debug)]
pub struct Plateau {
    pub knots: [(f64, f64); 3],
    pub back: f64,
    pub cap: f64,
}

impl Plateau {
    /// The plateau of a solid that gives (`m7_scene::one_world::Give`).
    pub fn of(g: &Give) -> Plateau {
        Plateau {
            knots: g.knots,
            back: g.back,
            cap: g.cap,
        }
    }

    pub fn force(&self, x: f64) -> f64 {
        let k = &self.knots;
        let f = if x <= k[0].0 {
            k[0].1
        } else if x <= k[1].0 {
            k[0].1 + (k[1].1 - k[0].1) * (x - k[0].0) / (k[1].0 - k[0].0)
        } else if x <= k[2].0 {
            k[1].1 + (k[2].1 - k[1].1) * (x - k[1].0) / (k[2].0 - k[1].0)
        } else {
            k[2].1 + self.back * (x - k[2].0)
        };
        f.min(self.cap)
    }
}

/// Car body crush (chassis piece 0), front face: nose cone and front frame bay, then the
/// engine and the footwell bulkhead. 70 kN rising to 160 kN at 0.6 m and 250 kN at
/// 1.1 m: about 70 kJ in the first 0.6 m, 170 kJ to 1.1 m (a light spaceframe car of
/// ~0.65 t; small cars in 50-56 km/h rigid-barrier tests average 15-25 g over 0.5-0.7 m).
/// At most 400 kN (62 g on the whole car): the engine mounts and bulkhead give way.
pub const BODY_FRONT: Plateau = Plateau {
    knots: [(0.0, 70e3), (0.6, 160e3), (1.1, 250e3)],
    back: 5e6,
    cap: 400e3,
};
/// Rear: rear frame, differential, fuel tank bay.
pub const BODY_REAR: Plateau = Plateau {
    knots: [(0.0, 60e3), (0.5, 120e3), (0.9, 200e3)],
    back: 5e6,
    cap: 300e3,
};
/// Sides: side tubes and panels; short (0.25-0.45 m to the seat), weaker.
pub const BODY_SIDE: Plateau = Plateau {
    knots: [(0.0, 35e3), (0.25, 60e3), (0.45, 120e3)],
    back: 5e6,
    cap: 200e3,
};
/// Top (the car on its roof or side against something): the roll hoop and the scuttle
/// hoop of an open car bend at 30-60 kN, then the cockpit sides fold.
pub const BODY_TOP: Plateau = Plateau {
    knots: [(0.0, 30e3), (0.25, 60e3), (0.5, 100e3)],
    back: 5e6,
    cap: 160e3,
};
/// Bottom: floor pan on the lower frame rails (dropped onto a rail or a wall top).
pub const BODY_BOTTOM: Plateau = Plateau {
    knots: [(0.0, 40e3), (0.15, 80e3), (0.3, 140e3)],
    back: 5e6,
    cap: 220e3,
};
/// Wheel corners (pieces 1-4: wheel, upright, wishbones, cycle wing), every face: the
/// wishbones bend at 25-45 kN, then the wheel is pushed into the frame.
pub const WHEEL: Plateau = Plateau {
    knots: [(0.0, 25e3), (0.3, 43e3), (0.8, 93e3)],
    back: 5e6,
    cap: 150e3,
};

/// Yield plateau of a car piece face (`N_FACES`).
pub fn car_plateau(piece: usize, face: usize) -> &'static Plateau {
    match (piece, face) {
        (0, 0) => &BODY_FRONT,
        (0, 1) => &BODY_REAR,
        (0, 4) => &BODY_TOP,
        (0, 5) => &BODY_BOTTOM,
        (0, _) => &BODY_SIDE,
        _ => &WHEEL,
    }
}

/// Sliding friction against an obstacle (steel rail / pole on the body 0.4, concrete 0.5).
pub fn friction(kind: ObstacleKind) -> f64 {
    match kind {
        ObstacleKind::Rail | ObstacleKind::Pole | ObstacleKind::ParkedCar => 0.4,
        ObstacleKind::Barrier | ObstacleKind::Wall | ObstacleKind::Shrub => 0.5,
    }
}
/// The largest of `friction`.
pub const MU_MAX: f64 = 0.5;

/// Most total force [N] one car piece face can put on the car: its elastic normal force
/// is at most the plateau's cap (`resolve` keeps every face on or under its plateau),
/// damping adds at most `DAMP_CAP`, friction at most `MU_MAX` of the normal force.
pub fn face_force_bound(piece: usize, face: usize) -> f64 {
    car_plateau(piece, face).cap * (1.0 + DAMP_CAP) * (1.0 + MU_MAX * MU_MAX).sqrt()
}

/// Which side / face a contact was first made on, kept while it lasts (a deep crush must
/// not flip the contact to the far side of a car piece or of a rail line).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stick {
    /// Side of the obstacle line the car is on (+1 / -1; 0 for a point obstacle).
    side: i8,
    /// Car piece face taking the load.
    face: u8,
    /// 0: the line of a segment; 1 / 2: its first / second end (a post: 1).
    end: u8,
    /// Resting on the top of a line obstacle (normal up).
    top: bool,
    /// Post or end contact: the direction the obstacle pushes the car, chassis frame.
    dir: [f64; 3],
}

/// A car's contact memory: permanent crush of every car piece face (reset with the car)
/// and the sides / faces of the contacts in progress. (A rail's bend is the world's own
/// geometry: `m7_scene::one_world::RailLine`.)
#[derive(Clone, Debug, Default)]
pub struct ContactState {
    /// Permanent crush per car piece and face (`N_FACES`) [m].
    pub crush: [[f64; N_FACES]; 5],
    sticks: Vec<((u8, u32, u8), Stick)>,
    /// Per piece face in contact: the energy the contact may still give back [J] (see
    /// `resolve`).
    tank: [[f64; N_FACES]; 5],
    /// The world's faces around the car, gathered again when it has moved off the
    /// point they were gathered at or a rail has bent since.
    faces: Faces,
}

/// The world's steep faces within `GATHER` of a point and `REACH_Y` of a height.
#[derive(Clone, Debug, Default)]
struct Faces {
    at: Option<([f64; 3], u32)>,
    list: Vec<Face>,
}

/// Radius the world's faces are gathered in [m]: the pieces' reach from the car's origin
/// (2.5, `obstacle_hits`' broad phase) and the distance the car may move before they
/// are gathered again (`REGATHER`).
const GATHER: f64 = 2.5 + REGATHER;
const REGATHER: f64 = 0.5;

impl ContactState {
    /// A new (or repaired) car: no crush, no contact in progress. The rails stay bent.
    pub fn reset_car(&mut self) {
        self.crush = [[0.0; N_FACES]; 5];
        self.sticks.clear();
        self.tank = [[0.0; N_FACES]; 5];
    }

    /// Largest crush of any car piece face [m].
    pub fn max_crush(&self) -> f64 {
        self.crush.iter().flatten().cloned().fold(0.0, f64::max)
    }
}

/// Rigid-body snapshot of the car used by all contact code during one tick.
#[derive(Clone, Copy)]
pub struct CarKin {
    pub pose: Isometry3<f64>,
    pub cg: Point3<f64>,
    pub v: Vector3<f64>,
    /// Angular velocity, world axes.
    pub w: Vector3<f64>,
    /// The car's outline.
    pub shape: &'static CarShape,
}

impl CarKin {
    /// The roadster's outline (`ROADSTER_SHAPE`).
    pub fn of(car: &Car) -> CarKin {
        Self::with_shape(car, &ROADSTER_SHAPE)
    }

    pub fn with_shape(car: &Car, shape: &'static CarShape) -> CarKin {
        let pose = car.chassis_pose();
        CarKin {
            pose,
            cg: car.cg_position(),
            v: car.velocity(),
            w: pose.rotation * car.angular_velocity(),
            shape,
        }
    }

    fn is_finite(&self) -> bool {
        self.pose
            .translation
            .vector
            .iter()
            .chain(self.pose.rotation.coords.iter())
            .chain(self.v.iter())
            .chain(self.w.iter())
            .chain(self.cg.coords.iter())
            .all(|x| x.is_finite())
    }

    /// World velocity of a world point attached to the chassis.
    pub fn point_velocity(&self, p: &Point3<f64>) -> Vector3<f64> {
        self.v + self.w.cross(&(p - self.cg))
    }

    /// Chassis-frame (x, z) of a world point.
    /// A world point (x, z) on the level of the car's height `y` (car frame): the world
    /// vertical through it, taken at the world height of the car's origin column at `y`
    /// (not at world height `y`: far above sea level a small roll would shift it sideways).
    pub fn to_local2(&self, p: [f64; 2], y: f64) -> [f64; 2] {
        let wy = self.to_world(0.0, y, 0.0).y;
        let l = self
            .pose
            .inverse_transform_point(&Point3::new(p[0], wy, p[1]));
        [l.x, l.z]
    }

    pub fn to_world(&self, x: f64, y: f64, z: f64) -> Point3<f64> {
        self.pose.transform_point(&Point3::new(x, y, z))
    }

    /// Horizontal world direction of a chassis-frame (x, z) direction.
    pub fn dir_to_world(&self, dx: f64, dz: f64) -> Vector3<f64> {
        let d = self.pose.rotation * Vector3::new(dx, 0.0, dz);
        let h = Vector3::new(d.x, 0.0, d.z);
        let n = h.norm();
        if n > 1e-9 {
            h / n
        } else {
            Vector3::new(dx, 0.0, dz)
        }
    }
}

/// One resolved contact: force on the car at a world point.
#[derive(Clone, Copy, Debug)]
pub struct ContactForce {
    pub point: Point3<f64>,
    pub force: Vector3<f64>,
    /// Elastic penetration left after crush and rail deflection [m] (a few cm at most).
    pub depth: f64,
    /// Permanent crush of the car piece face taking this contact [m].
    pub crush: f64,
    /// Permanent deflection of the guard rail at this contact [m] (0 for rigid things).
    pub deflection: f64,
    /// Car piece and face (`N_FACES`) taking it.
    pub piece: u8,
    pub face: u8,
}

/// Distance from `p` to the segment a-b and the parameter of the closest point.
fn seg_dist(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    ((p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1]), t)
}

/// A geometric contact before the force law: overlap `depth` of the undeformed car piece
/// with the undeflected obstacle, normal `n` (pushes the car), the car piece face loaded.
#[derive(Clone, Copy, Debug)]
struct Hit {
    piece: usize,
    face: usize,
    depth: f64,
    n: Vector3<f64>,
    point: Point3<f64>,
    kind: ObstacleKind,
    /// Guard rail: its line in the world (`World::rails`) and the node bearing.
    rail: Option<(u32, usize)>,
    /// The closed solid of the world whose face this is (0: none).
    body: u32,
}

/// Face of a car piece loaded by a push in the local direction (dx, dz): front / rear
/// within 50 degrees of the car's axis (an oblique corner hit crushes the front or rear
/// structure behind that corner, not the short side), else a side.
fn face_of(dx: f64, dz: f64) -> usize {
    if dx.abs() * 1.19 >= dz.abs() {
        if dx > 0.0 {
            0
        } else {
            1
        }
    } else if dz > 0.0 {
        2
    } else {
        3
    }
}

/// Face loaded by an obstacle lying in the chassis-frame direction `d` from the car:
/// top / bottom when that is mostly along the car's vertical axis (the car on its side
/// or roof, or resting on something), else as `face_of`.
fn face_of3(d: Vector3<f64>) -> usize {
    if d.y.abs() > d.x.abs().max(d.z.abs()) {
        if d.y > 0.0 {
            4
        } else {
            5
        }
    } else {
        face_of(d.x, d.z)
    }
}

/// Box corner index bits: 1 = x1, 2 = y1, 4 = z1; the 12 edges join corners one bit apart.
const BOX_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// World corners of car piece `pi`'s box.
fn piece_box(kin: &CarKin, pi: usize) -> [Point3<f64>; 8] {
    let (x0, x1, z0, z1, _) = kin.shape.pieces[pi];
    let (y0, y1) = kin.shape.piece_y[pi];
    std::array::from_fn(|i| {
        kin.to_world(
            if i & 1 != 0 { x1 } else { x0 },
            if i & 2 != 0 { y1 } else { y0 },
            if i & 4 != 0 { z1 } else { z0 },
        )
    })
}

/// Vertices of the part of a box (world corners `c`) between the heights `y[0]` and
/// `y[1]`: the corners inside and where its edges cross those two levels. Empty when the
/// box is all above or all below.
fn clip_slab(c: &[Point3<f64>; 8], y: [f64; 2], out: &mut Vec<Point3<f64>>) {
    out.clear();
    out.extend(c.iter().filter(|p| p.y >= y[0] && p.y <= y[1]));
    for &(i, j) in &BOX_EDGES {
        let (a, b) = (c[i], c[j]);
        for h in y {
            if h.is_finite() && (a.y - h) * (b.y - h) < 0.0 {
                out.push(a + (b - a) * ((h - a.y) / (b.y - a.y)));
            }
        }
    }
}

/// Convex hull of the points' ground positions (x, z), counter-clockwise in (x, z).
fn hull2(pts: &[Point3<f64>], out: &mut Vec<[f64; 2]>) {
    let mut p: Vec<[f64; 2]> = pts.iter().map(|q| [q.x, q.z]).collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    out.clear();
    if p.len() < 3 {
        out.extend(p);
        return;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    for &q in &p {
        while out.len() >= 2 && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
            out.pop();
        }
        out.push(q);
    }
    let lower = out.len() + 1;
    for &q in p.iter().rev().skip(1) {
        while out.len() >= lower && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
            out.pop();
        }
        out.push(q);
    }
    out.pop();
}

/// Closest point of a convex polygon (`hull2`) to `p`, the unit normal from the polygon
/// toward `p` (outward through the nearest edge when `p` is inside), and the signed
/// distance (negative inside).
fn hull_closest(h: &[[f64; 2]], p: [f64; 2]) -> ([f64; 2], [f64; 2], f64) {
    let n = h.len();
    if n == 1 {
        let d = [p[0] - h[0][0], p[1] - h[0][1]];
        let len = d[0].hypot(d[1]);
        return if len > 1e-12 {
            (h[0], [d[0] / len, d[1] / len], len)
        } else {
            (h[0], [1.0, 0.0], 0.0)
        };
    }
    let edges = if n == 2 { 1 } else { n };
    let mut inside = n >= 3;
    let (mut best_d, mut best_q, mut best_out) = (f64::INFINITY, h[0], [1.0, 0.0]);
    let (mut in_d, mut in_out) = (f64::INFINITY, [1.0, 0.0]);
    for i in 0..edges {
        let (a, b) = (h[i], h[(i + 1) % n]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let el = e[0].hypot(e[1]).max(1e-12);
        let out = [e[1] / el, -e[0] / el];
        let ap = [p[0] - a[0], p[1] - a[1]];
        let t = ((ap[0] * e[0] + ap[1] * e[1]) / (el * el)).clamp(0.0, 1.0);
        let q = [a[0] + t * e[0], a[1] + t * e[1]];
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        if d < best_d {
            (best_d, best_q, best_out) = (d, q, out);
        }
        // Distance inside, through this edge.
        let s = -(ap[0] * out[0] + ap[1] * out[1]);
        if s <= 0.0 {
            inside = false;
        } else if s < in_d {
            (in_d, in_out) = (s, out);
        }
    }
    if inside {
        return (
            [p[0] + in_out[0] * in_d, p[1] + in_out[1] * in_d],
            in_out,
            -in_d,
        );
    }
    let nrm = if best_d > 1e-12 {
        [(p[0] - best_q[0]) / best_d, (p[1] - best_q[1]) / best_d]
    } else {
        best_out
    };
    (best_q, nrm, best_d)
}

/// A piece (the vertices `pts` of its part in the obstacle's height range) against the
/// line through a-b (radius `r`), the car on side `side`: the overlap of the deepest
/// vertex beyond the line within the segment's span; the contact point is the
/// depth-weighted mean of the vertices beyond it (the middle of a face lying flat on it,
/// at the height of the overlap). None when no vertex is beyond it.
fn line_hit(
    pts: &[Point3<f64>],
    la: [f64; 2],
    lb: [f64; 2],
    r: f64,
    side: f64,
) -> Option<(f64, [f64; 2], Point3<f64>, f64)> {
    let d = [lb[0] - la[0], lb[1] - la[1]];
    let len = d[0].hypot(d[1]);
    let u = [d[0] / len, d[1] / len];
    let n = [-side * u[1], side * u[0]];
    let (mut depth, mut w, mut pw) = (0.0f64, 0.0, Vector3::zeros());
    for v in pts {
        let rel = [v.x - la[0], v.z - la[1]];
        let tv = rel[0] * u[0] + rel[1] * u[1];
        let sv = rel[0] * n[0] + rel[1] * n[1];
        if (0.0..=len).contains(&tv) && sv < r {
            let dv = r - sv;
            depth = depth.max(dv);
            w += dv;
            pw += v.coords * dv;
        }
    }
    if depth <= 0.0 {
        return None;
    }
    let p = Point3::from(pw / w);
    let t = (((p.x - la[0]) * u[0] + (p.z - la[1]) * u[1]) / len).clamp(0.0, 1.0);
    Some((depth, n, p, t))
}

/// A post (or the end cap of a segment) at `e`, radius `r`, pushing the car along the
/// ground direction `n` against the polygon `hull`: the overlap measured along `n` (a
/// post deeper than half the piece does not jump to the far side) and the car's surface
/// point there. None when the post is off the polygon's extent across `n`.
fn post_along(hull: &[[f64; 2]], e: [f64; 2], r: f64, n: [f64; 2]) -> Option<(f64, [f64; 2])> {
    let t = [-n[1], n[0]];
    let (mut s, mut t0, mut t1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for v in hull {
        let rel = [v[0] - e[0], v[1] - e[1]];
        s = s.min(rel[0] * n[0] + rel[1] * n[1]);
        let tv = rel[0] * t[0] + rel[1] * t[1];
        t0 = t0.min(tv);
        t1 = t1.max(tv);
    }
    if !(t0 <= 0.0 && t1 >= 0.0) || r - s <= 0.0 {
        return None;
    }
    Some((r - s, [e[0] + n[0] * s, e[1] + n[1] * s]))
}

/// Penetration of the top edges of a line obstacle (the lines at height `ytop` along a-b,
/// at its centre line and `r` either side) into face `face` of a box (world corners
/// `c`): the deepest point of those lines inside the box, measured along the face's
/// outward normal `o` behind the face. Returns (depth, point on the edge, `o`). The force
/// on the car then acts at that fixed edge point along -`o`, so the rate of the depth is
/// exactly the car's approach speed there and the contact does no work it did not take.
fn face_line_depth(
    c: &[Point3<f64>; 8],
    face: usize,
    a: [f64; 2],
    b: [f64; 2],
    r: f64,
    ytop: f64,
) -> Option<(f64, Point3<f64>, Vector3<f64>)> {
    let e = [c[1] - c[0], c[2] - c[0], c[4] - c[0]];
    let len_e = [e[0].norm(), e[1].norm(), e[2].norm()];
    let unit = [e[0] / len_e[0], e[1] / len_e[1], e[2] / len_e[2]];
    let (k, sgn) = match face {
        0 => (0, 1.0),
        1 => (0, -1.0),
        2 => (2, 1.0),
        3 => (2, -1.0),
        4 => (1, 1.0),
        _ => (1, -1.0),
    };
    let o = unit[k] * sgn;
    let plane = if sgn > 0.0 { c[0] + e[k] } else { c[0] };
    let h = o.dot(&plane.coords);
    let d = Vector3::new(b[0] - a[0], 0.0, b[1] - a[1]);
    let len = d.norm();
    if len < 1e-9 {
        return None;
    }
    let u = d / len;
    let side = Vector3::new(-u.z, 0.0, u.x);
    let mut best: Option<(f64, Point3<f64>)> = None;
    for off in [-r, 0.0, r] {
        let q0 = Point3::new(a[0], ytop, a[1]) + side * off;
        // The part of the line inside the box: 0 <= unit_j . (q - c0) <= |e_j| for all j.
        let (mut t0, mut t1) = (0.0f64, len);
        for j in 0..3 {
            let alpha = unit[j].dot(&(q0 - c[0]));
            let beta = unit[j].dot(&u);
            if beta.abs() < 1e-12 {
                if alpha < 0.0 || alpha > len_e[j] {
                    t1 = -1.0;
                }
                continue;
            }
            let (ta, tb) = ((0.0 - alpha) / beta, (len_e[j] - alpha) / beta);
            t0 = t0.max(ta.min(tb));
            t1 = t1.min(ta.max(tb));
        }
        if t1 < t0 {
            continue;
        }
        for t in [t0, t1] {
            let q = q0 + u * t;
            let depth = h - o.dot(&q.coords);
            if depth > 0.0 && best.is_none_or(|bst| depth > bst.0) {
                best = Some((depth, q));
            }
        }
    }
    best.map(|(depth, q)| (depth, q, o))
}

/// Ground direction of a chassis-frame direction (None when it is nearly vertical).
fn ground_dir(kin: &CarKin, d: [f64; 3]) -> Option<[f64; 2]> {
    let w = kin.pose.rotation * Vector3::new(d[0], d[1], d[2]);
    let l = w.x.hypot(w.z);
    (l > 0.3).then(|| [w.x / l, w.z / l])
}

/// Chassis-frame direction of a world ground direction.
fn body_dir(kin: &CarKin, n: [f64; 2]) -> Vector3<f64> {
    kin.pose.rotation.inverse() * Vector3::new(n[0], 0.0, n[1])
}

/// One car piece against the capsule a-b of radius `r` (a = b: a post): `pts` are the
/// vertices of the piece's part in the obstacle's height range, `hull` their ground
/// polygon, `ymid` their mean height. `stick`: how this contact was made, if it is in
/// progress. Returns the overlap, the ground normal (pushing the car), the contact point,
/// the parameter along a-b, and how the contact is made (to remember).
#[allow(clippy::too_many_arguments)]
fn capsule_hit(
    kin: &CarKin,
    pts: &[Point3<f64>],
    hull: &[[f64; 2]],
    ymid: f64,
    la: [f64; 2],
    lb: [f64; 2],
    r: f64,
    stick: Option<Stick>,
    side_hint: impl FnOnce() -> Option<i8>,
    centre: [f64; 2],
) -> Option<(f64, [f64; 2], Point3<f64>, f64, Stick)> {
    let d = [lb[0] - la[0], lb[1] - la[1]];
    let len = d[0].hypot(d[1]);
    let degenerate = len <= 1e-9;
    let at3 = |q: [f64; 2]| Point3::new(q[0], ymid, q[1]);
    // A contact in progress keeps its side, face and push direction while it lasts.
    if let Some(st) = stick {
        if st.end != 0 || degenerate {
            let (e, t) = if st.end == 2 { (lb, 1.0) } else { (la, 0.0) };
            if let Some(n) = ground_dir(kin, st.dir) {
                if let Some((dp, p)) = post_along(hull, e, r, n) {
                    return Some((dp, n, at3(p), t, st));
                }
            }
        } else if let Some((dp, n, p, t)) = line_hit(pts, la, lb, r, st.side as f64) {
            return Some((dp, n, p, t, st));
        }
    }
    // New contact: closest approach of the segment to the polygon (the distance from a
    // convex polygon to a point moving along the segment is convex in the parameter:
    // golden-section search for its minimum).
    let at = |t: f64| [la[0] + t * d[0], la[1] + t * d[1]];
    let f = |t: f64| hull_closest(hull, at(t)).2;
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    if !degenerate {
        let g = 0.618_033_988_749_895;
        let (mut t1, mut t2) = (hi - g * (hi - lo), lo + g * (hi - lo));
        let (mut f1, mut f2) = (f(t1), f(t2));
        for _ in 0..30 {
            if f1 < f2 {
                hi = t2;
                t2 = t1;
                f2 = f1;
                t1 = hi - g * (hi - lo);
                f1 = f(t1);
            } else {
                lo = t1;
                t1 = t2;
                f1 = f2;
                t2 = lo + g * (hi - lo);
                f2 = f(t2);
            }
        }
    }
    let tc = 0.5 * (lo + hi);
    let (q, nrm, dist) = hull_closest(hull, at(tc));
    if r - dist <= 0.0 {
        return None;
    }
    // Pushed away from the post: the obstacle lies along `nrm` from the car.
    let post = |end: u8, side: i8| {
        let n = [-nrm[0], -nrm[1]];
        let b = body_dir(kin, n);
        let st = Stick {
            side,
            face: face_of3(-b) as u8,
            end,
            top: false,
            dir: [b.x, b.y, b.z],
        };
        Some((r - dist, n, at3(q), tc, st))
    };
    if degenerate {
        return post(1, 0);
    }
    // The side of the line the car is on: that of a contact in progress on this line or
    // the one it continues, else the side the car body's centre is on (a wheel corner
    // may already be past the line of the next rail segment when the car slides along).
    // (A line contact in progress whose side no longer finds the line, no corner of the
    // piece being within the segment's span, becomes a contact with the segment's end,
    // not a line contact on the other side: the body's centre may be past the
    // undeflected line of a rail pushed back further than half the car's width, and the
    // side its centre is on would push it on through.)
    let side_hint = stick
        .filter(|st| st.side != 0)
        .map(|st| st.side)
        .or_else(side_hint);
    let c = [centre[0] - la[0], centre[1] - la[1]];
    let side = match side_hint {
        Some(sd) => sd as f64,
        None if c[0] * -d[1] + c[1] * d[0] >= 0.0 => 1.0,
        None => -1.0,
    };
    if let Some((dp, n, p, t)) = line_hit(pts, la, lb, r, side) {
        let st = Stick {
            side: side as i8,
            face: face_of3(-body_dir(kin, n)) as u8,
            end: 0,
            top: false,
            dir: [0.0; 3],
        };
        return Some((dp, n, p, t, st));
    }
    // The end of the segment against the car.
    post(if tc < 0.5 { 1 } else { 2 }, side as i8)
}

/// How far along a rail or wall polyline the side of a contact in progress is passed on
/// [m]: past the length of a car (a car sliding along a rail touches it at its corners,
/// some 1 m segments apart; assumed).
const HINT_REACH: f64 = 6.0;

/// The segments of the polyline segment `oi` (a-b) belongs to, within `HINT_REACH` along
/// it either way, nearest first: each of the same kind (a wall joined to a rail's end does
/// not take its side), joined end to end to the last (within 5 cm) and running within 30
/// degrees of a-b, the straightest at a fork, with +1 / -1 when its left / right normal is
/// a-b's / the opposite.
fn chain(obs: &Obs, oi: u32, (a, b): ([f64; 2], [f64; 2])) -> Vec<(u32, i8)> {
    let mut out: Vec<(u32, i8, f64)> = Vec::new();
    let d = [b[0] - a[0], b[1] - a[1]];
    let dl = d[0].hypot(d[1]);
    let kind = obs.get(oi).kind;
    for start in [a, b] {
        let (mut cur, mut end, mut run) = (oi, start, 0.0);
        while run < HINT_REACH {
            let near = obs.near();
            let next = near.iter().filter_map(|&i| {
                if i == cur || i == oi || out.iter().any(|x| x.0 == i) || obs.get(i).kind != kind {
                    return None;
                }
                let Shape::Segment { a: na, b: nb, .. } = obs.get(i).shape else {
                    return None;
                };
                let close = |p: [f64; 2]| (p[0] - end[0]).hypot(p[1] - end[1]) < 0.05;
                let far = if close(na) {
                    nb
                } else if close(nb) {
                    na
                } else {
                    return None;
                };
                let e = [nb[0] - na[0], nb[1] - na[1]];
                let el = e[0].hypot(e[1]);
                let c = (d[0] * e[0] + d[1] * e[1]) / (dl * el).max(1e-12);
                (c.abs() > 0.866).then_some((i, c, far, el))
            });
            // At a fork, the straightest continuation.
            let Some((i, c, far, len)) = next.max_by(|x, y| x.1.abs().total_cmp(&y.1.abs())) else {
                break;
            };
            out.push((i, if c > 0.0 { 1 } else { -1 }, run));
            (cur, end, run) = (i, far, run + len);
        }
    }
    out.sort_by(|x, y| x.2.total_cmp(&y.2));
    out.into_iter().map(|(i, sign, _)| (i, sign)).collect()
}

/// Side of the line a-b (sub-line `sub` of obstacle `oi`) a contact in progress is on:
/// another car piece on the same line, or any piece on a segment of the same polyline
/// within `HINT_REACH` (`chain`), its side carried over.
fn side_hint<'a>(
    obs: &Obs,
    oi: u32,
    sub: u8,
    ab: ([f64; 2], [f64; 2]),
    sticks: impl Iterator<Item = &'a ((u8, u32, u8), Stick)> + Clone,
) -> Option<i8> {
    let lines = || sticks.clone().filter(|(_, st)| st.end == 0 && !st.top);
    if let Some((_, st)) = lines().find(|((_, o, sb), _)| *o == oi && *sb == sub) {
        return Some(st.side);
    }
    if sub != 0 || lines().all(|((_, _, sb), _)| *sb != 0) {
        return None;
    }
    // The nearest segment along the chain with a contact in progress.
    chain(obs, oi, ab).into_iter().find_map(|(o, sign)| {
        lines()
            .find(|((_, so, sb), _)| *so == o && *sb == 0)
            .map(|(_, st)| st.side * sign)
    })
}

/// Does another segment start at the end `e.0` of segment `oi` (other end `e.1`) and go
/// on within 30 degrees of straight?
fn continues_straight(obs: &Obs, oi: u32, e: ([f64; 2], [f64; 2])) -> bool {
    let (end, other) = e;
    let d = [end[0] - other[0], end[1] - other[1]];
    let dl = d[0].hypot(d[1]);
    obs.near().into_iter().any(|i| {
        let Shape::Segment { a, b, .. } = obs.get(i).shape else {
            return false;
        };
        let close = |p: [f64; 2]| (p[0] - end[0]).hypot(p[1] - end[1]) < 0.05;
        let q = if close(a) {
            b
        } else if close(b) {
            a
        } else {
            return false;
        };
        let f = [q[0] - end[0], q[1] - end[1]];
        let fl = f[0].hypot(f[1]);
        i != oi && fl > 1e-6 && (d[0] * f[0] + d[1] * f[1]) > 0.866 * dl * fl
    })
}

/// The world's faces within this of the car's height are gathered each tick [m]: more
/// than any piece's reach from the car's origin (`PIECE_Y`, the body tilted).
const REACH_Y: f64 = 2.5 + REGATHER;

/// Ids of the world's faces among the obstacles of a tick (`Obs`).
const WORLD: u32 = 1 << 31;

/// A face of the world steeper than this (the vertical part of its normal) is met by the
/// car's pieces from the side; a flatter one by the tyres and the underbody from above.
const FACE_STEEP: f64 = m7_scene::one_world::FACE_STEEP;

/// The obstacles one tick sees: the layout's, and the world's steep solid faces around the
/// car, each as the line of its footprint with its height range (a wall, a house's side,
/// a tree's trunk), its id `WORLD` and a hash of its corners (the same face keeps its id
/// from tick to tick, so its contact carries over).
struct Obs<'a> {
    layout: &'a Layout,
    world: &'a [Face],
}

/// A face of the world as an obstacle of one tick: its id, its footprint line and
/// height range, and the side of the line its solid's outside is on (+1:
/// the left of a to b, as `Stick::side`; `None`: no side found, met from either).
#[derive(Clone, Debug)]
struct Face {
    id: u32,
    ob: Obstacle,
    out: Option<i8>,
    /// A face that bends: its rail line and the nodes at the line's ends a and b.
    bend: Option<(u32, u32, u32)>,
    /// The closed solid it bounds (`Tri::body`).
    body: u32,
}

impl<'a> Obs<'a> {
    fn new(layout: &'a Layout, faces: &'a mut Faces, car: [f64; 3]) -> Obs<'a> {
        let dents = layout.world.as_ref().map_or(0, |w| w.world().dents_made());
        let fresh = faces.at.is_some_and(|(p, d)| {
            d == dents
                && (p[0] - car[0]).hypot(p[2] - car[2]) < REGATHER
                && (p[1] - car[1]).abs() < REGATHER
        });
        if !fresh {
            faces.list = gather(layout, car);
            faces.at = Some((car, dents));
        }
        Obs {
            layout,
            world: &faces.list,
        }
    }
}

/// The world's steep solid faces around `car` (x, y, z).
fn gather(layout: &Layout, car: [f64; 3]) -> Vec<Face> {
    let (car_pos, car_y) = ([car[0], car[2]], car[1]);
    let mut world: Vec<Face> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    if let Some(w) = &layout.world {
        let r = GATHER;
        w.solids(
            car_pos[0] - r,
            car_pos[0] + r,
            car_pos[1] - r,
            car_pos[1] + r,
            |m| {
                let (t, o) = (m.tri, m.o);
                // (a triangle is in every index cell it covers: met once)
                let h = face_hash(&t.p);
                if seen.contains(&h) {
                    return;
                }
                seen.push(h);
                let q = m.corners();
                let n = face_normal(&q);
                if n[1].abs() >= FACE_STEEP || t.lies() {
                    return;
                }
                // (the footprint's longest side: a vertical face's footprint is that line)
                let (mut a, mut b, mut l, mut ends) = ([0.0; 2], [0.0; 2], -1.0, (0, 0));
                for (i, k) in [(0, 1), (1, 2), (2, 0)] {
                    let d = (q[i][0] - q[k][0]).hypot(q[i][2] - q[k][2]);
                    if d > l {
                        (a, b, l, ends) = ([q[i][0], q[i][2]], [q[k][0], q[k][2]], d, (i, k));
                    }
                }
                if l < 1e-6 {
                    return;
                }
                let y0 = q.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
                let y1 = q.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
                // (a face out of the car's reach in height: none of its pieces meets it)
                if y1 < car_y - REACH_Y || y0 > car_y + REACH_Y {
                    return;
                }
                // (its solid's outside: the side its normal looks to; a face of the ground
                // looks up, a thing's sides look out from it)
                let (m, nl) = (
                    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
                    [-(b[1] - a[1]) / l, (b[0] - a[0]) / l],
                );
                let flip = if !t.stands && n[1] < 0.0 { -1.0 } else { 1.0 };
                let along = flip * (n[0] * nl[0] + n[2] * nl[1]);
                let out = if along.abs() < 1e-3 {
                    None
                } else if along > 0.0 {
                    Some(1)
                } else {
                    Some(-1)
                };
                // (only its part above the ground in front of it is bare: a retaining wall's
                // face against the ground it holds is buried; the ground just outside the
                // face's middle, read at its top)
                let y0 = match out {
                    Some(sd) => {
                        let g = w.height_near_y(
                            m[0] + sd as f64 * 0.05 * nl[0],
                            m[1] + sd as f64 * 0.05 * nl[1],
                            y1,
                        );
                        if g >= y1 {
                            return;
                        }
                        y0.max(g)
                    }
                    None => y0,
                };
                // (a face is its footprint and its height range: the two triangles of a
                // quad over the same line are one face, its id that of the line as built)
                let foot = |i: usize| {
                    [
                        ((t.p[i][0] as f64 + o[0]) * 1e3).round() as i64,
                        ((t.p[i][2] as f64 + o[1]) * 1e3).round() as i64,
                    ]
                };
                let (fa, fb) = (foot(ends.0), foot(ends.1));
                let line = if fa <= fb { [fa, fb] } else { [fb, fa] };
                let id = WORLD
                    | (line.iter().flatten().fold(0x811c_9dc5u32, |h, &v| {
                        v.to_le_bytes()
                            .iter()
                            .fold(h, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
                    }) & !WORLD);
                if let Some(e) = world.iter_mut().find(|e| e.id == id) {
                    if let Shape::Segment { y, .. } = &mut e.ob.shape {
                        *y = [y[0].min(y0), y[1].max(y1)];
                    }
                    return;
                }
                let kind = if t.give.is_some() {
                    ObstacleKind::Rail
                } else {
                    ObstacleKind::Wall
                };
                world.push(Face {
                    id,
                    ob: Obstacle {
                        shape: Shape::Segment {
                            a,
                            b,
                            r: 0.0,
                            y: [y0, y1],
                        },
                        kind,
                    },
                    out,
                    bend: t.bend.map(|bd| (bd.line, bd.node[ends.0], bd.node[ends.1])),
                    body: t.body,
                });
            },
        );
        world.sort_by_key(|e| e.id);
    }
    world
}

impl<'a> Obs<'a> {
    fn face(&self, oi: u32) -> Option<&Face> {
        (oi & WORLD != 0).then(|| {
            &self.world[self
                .world
                .binary_search_by_key(&oi, |e| e.id)
                .expect("a face of this tick")]
        })
    }

    fn get(&self, oi: u32) -> &Obstacle {
        match self.face(oi) {
            Some(f) => &f.ob,
            None => &self.layout.obstacles[oi as usize],
        }
    }

    /// The obstacles to test: all of the layout's and every world face of the tick.
    fn near(&self) -> Vec<u32> {
        let mut v: Vec<u32> = (0..self.layout.obstacles.len() as u32).collect();
        v.extend(self.world.iter().map(|e| e.id));
        v
    }
}

/// Unit normal of a triangle.
fn face_normal(p: &[[f64; 3]; 3]) -> [f64; 3] {
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
    [n[0] / l, n[1] / l, n[2] / l]
}

/// A hash of a triangle's corners (FNV-1a over their bits).
fn face_hash(p: &[[f32; 3]; 3]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for v in p.iter().flatten() {
        for b in v.to_bits().to_le_bytes() {
            h = (h ^ b as u32).wrapping_mul(0x0100_0193);
        }
    }
    h
}

/// The permanent crush per car piece face (`ContactState::crush`).
type Crush = [[f64; N_FACES]; 5];

/// Per-tick scratch geometry of the car: piece boxes and the body's ground centre.
struct CarGeom {
    boxes: [[Point3<f64>; 8]; 5],
    /// Each box's bounds: x, y, z, low and high.
    bounds: [[[f64; 2]; 3]; 5],
    centre: [f64; 2],
}

impl CarGeom {
    fn new(boxes: [[Point3<f64>; 8]; 5]) -> CarGeom {
        let c = boxes[0].iter().fold(Vector3::zeros(), |s, p| s + p.coords) / 8.0;
        let bounds = std::array::from_fn(|i| {
            std::array::from_fn(|k| {
                boxes[i]
                    .iter()
                    .fold([f64::INFINITY, f64::NEG_INFINITY], |m, p| {
                        [m[0].min(p[k]), m[1].max(p[k])]
                    })
            })
        });
        CarGeom {
            boxes,
            bounds,
            centre: [c.x, c.z],
        }
    }
}

/// Geometric contacts of the car's pieces with one obstacle (index `oi`). Boxes are
/// their four sides (radius 0), posts and poles zero-length capsules.
#[allow(clippy::too_many_arguments)]
fn obstacle_hits(
    kin: &CarKin,
    geo: &CarGeom,
    obs: &Obs,
    oi: u32,
    ob: &Obstacle,
    car_pos: [f64; 2],
    old: &[((u8, u32, u8), Stick)],
    crush: &Crush,
    sticks: &mut Vec<((u8, u32, u8), Stick)>,
    out: &mut Vec<Hit>,
) {
    let mut caps: [([f64; 2], [f64; 2], f64); 4] = [([0.0; 2], [0.0; 2], 0.0); 4];
    let (n, y) = match ob.shape {
        Shape::Circle { c, r } => {
            if (c[0] - car_pos[0]).hypot(c[1] - car_pos[1]) > r + 3.0 {
                return;
            }
            caps[0] = (c, c, r);
            (1, crate::layout::UNBOUNDED)
        }
        Shape::Segment { a, b, r, y } => {
            // Broad phase: the car fits in a 2.2 m sphere around its origin.
            if seg_dist(a, b, car_pos).0 > r + 2.5 {
                return;
            }
            caps[0] = (a, b, r);
            (1, y)
        }
        Shape::Aabb { c, half } => {
            if (car_pos[0] - c[0]).abs() > half[0] + 2.5
                || (car_pos[1] - c[1]).abs() > half[1] + 2.5
            {
                return;
            }
            let (x0, x1, z0, z1) = (
                c[0] - half[0],
                c[0] + half[0],
                c[1] - half[1],
                c[1] + half[1],
            );
            caps = [
                ([x0, z0], [x1, z0], 0.0),
                ([x1, z0], [x1, z1], 0.0),
                ([x1, z1], [x0, z1], 0.0),
                ([x0, z1], [x0, z0], 0.0),
            ];
            (4, crate::layout::UNBOUNDED)
        }
    };
    let mut pts = Vec::with_capacity(32);
    let mut hull = Vec::with_capacity(16);
    // (the obstacle's bounds, for the pieces it cannot reach)
    let reach = match ob.shape {
        Shape::Segment { a, b, r, y } => Some((
            [a[0].min(b[0]) - r, a[0].max(b[0]) + r],
            [a[1].min(b[1]) - r, a[1].max(b[1]) + r],
            y,
        )),
        _ => None,
    };
    for (pi, bx) in geo.boxes.iter().enumerate() {
        if let Some((x, z, y)) = reach {
            let bd = &geo.bounds[pi];
            if x[1] < bd[0][0]
                || x[0] > bd[0][1]
                || z[1] < bd[2][0]
                || z[0] > bd[2][1]
                || y[1] < bd[1][0]
                || y[0] > bd[1][1]
            {
                continue;
            }
        }
        // The part of the piece within the obstacle's height range (none: it passes over
        // or under, e.g. a deck above a valley wall, the top of a retaining wall).
        clip_slab(bx, y, &mut pts);
        if pts.is_empty() {
            continue;
        }
        let ymid = pts.iter().map(|p| p.y).sum::<f64>() / pts.len() as f64;
        let ycentre = bx.iter().map(|p| p.y).sum::<f64>() / 8.0;
        hull2(&pts, &mut hull);
        for (sub, &(a, b, r)) in caps[..n].iter().enumerate() {
            let key = (pi as u8, oi, sub as u8);
            // (a face of the world pushes out of its solid only: its side is its outside)
            let face_out = obs.face(oi).and_then(|f| f.out);
            let stick = old
                .iter()
                .find(|e| e.0 == key)
                .map(|e| e.1)
                .filter(|st| face_out.is_none_or(|o| st.side == 0 || st.side == o));
            // (a face of the world is first met by a piece on its solid's outside: the far
            // face of a beam a piece is pushing into is behind its near one)
            if let (None, Some(o)) = (stick, face_out) {
                let bd = &geo.bounds[pi];
                let c = [
                    0.5 * (bd[0][0] + bd[0][1]) - a[0],
                    0.5 * (bd[2][0] + bd[2][1]) - a[1],
                ];
                if (c[0] * -(b[1] - a[1]) + c[1] * (b[0] - a[0]) >= 0.0) != (o > 0) {
                    continue;
                }
            }
            // (Looked up only for a piece that touches the line, and once: it walks the
            // polyline.)
            let hint_once = std::cell::OnceCell::new();
            let hint = || {
                *hint_once.get_or_init(|| {
                    if face_out.is_some() {
                        face_out
                    } else if stick.is_none() && a != b {
                        side_hint(obs, oi, sub as u8, (a, b), old.iter().chain(sticks.iter()))
                    } else {
                        None
                    }
                })
            };
            let down = || face_of3(kin.pose.rotation.inverse() * -Vector3::y());
            // A piece whose centre is above the top of a line obstacle (a guard rail, a
            // barrier, a wall or a building side with a top) rests on it if it came down
            // onto it: the top edges are less deep in its lower face than the line is in
            // its side (each beyond the crush of that face; the side that of a contact in progress on the same polyline, if
            // any), and the same piece is not already against the side of the polyline
            // within `HINT_REACH` (a piece cannot be beside a rail and on it a few metres
            // along: it is sliding along it, its box's centre near the top of the beam).
            // A tall body (a hatchback's, sills to roof) has its centre near the top of a
            // guard rail's beam, and a little above it on a road that falls towards the
            // rail: its side meeting the beam is a side contact. Another piece's contact
            // does not stop it (a car going over a rail with a wheel still against its
            // side rests its floor on the beam).
            let beside = || {
                a != b
                    && side_hint(
                        obs,
                        oi,
                        sub as u8,
                        (a, b),
                        old.iter()
                            .chain(sticks.iter())
                            .filter(|e| e.0 .0 == pi as u8),
                    )
                    .is_some()
            };
            let top = match stick {
                Some(st) => st.top,
                None => {
                    a != b
                        && y[1].is_finite()
                        && ycentre > y[1]
                        && face_line_depth(bx, down(), a, b, r, y[1]).is_none_or(|(v, ..)| {
                            let v = v - crush[pi][down()];
                            capsule_hit(kin, &pts, &hull, ymid, a, b, r, None, &hint, geo.centre)
                                .is_none_or(|(h, _, _, _, st)| v <= h - crush[pi][st.face as usize])
                        })
                        && !beside()
                }
            };
            if top {
                // Resting on (or sliding over) the top of the obstacle: the face that
                // looks down when the contact starts bears on its top edges.
                let face = stick.map_or_else(down, |st| st.face as usize);
                let Some((depth, point, o)) = face_line_depth(bx, face, a, b, r, y[1]) else {
                    continue;
                };
                sticks.push((
                    key,
                    Stick {
                        side: 0,
                        face: face as u8,
                        end: 0,
                        top: true,
                        dir: [0.0, 1.0, 0.0],
                    },
                ));
                out.push(Hit {
                    piece: pi,
                    face,
                    depth,
                    n: -o,
                    point,
                    kind: ob.kind,
                    rail: None,
                    body: 0,
                });
                continue;
            }
            let Some((depth, nl, point, t, st)) =
                capsule_hit(kin, &pts, &hull, ymid, a, b, r, stick, hint, geo.centre)
            else {
                continue;
            };
            // The end of a segment where the line goes on nearly straight (a rail or wall
            // polyline) is not an end: the next segment's line takes the contact.
            if st.end != 0
                && a != b
                && n == 1
                && continues_straight(obs, oi, if st.end == 1 { (a, b) } else { (b, a) })
            {
                continue;
            }
            sticks.push((key, st));
            // (a rail's node: the nearer of its face's line's ends' nodes)
            let rail = obs
                .face(oi)
                .and_then(|f| f.bend)
                .map(|(line, ka, kb)| (line, if t < 0.5 { ka } else { kb } as usize));
            out.push(Hit {
                piece: pi,
                face: st.face as usize,
                depth,
                n: Vector3::new(nl[0], 0.0, nl[1]),
                point,
                kind: ob.kind,
                rail,
                body: obs.face(oi).map_or(0, |f| f.body),
            });
        }
    }
}

/// Smallest x >= x0 with `g(x) <= 0` for a decreasing `g` (bisection; `x0` if `g(x0) <= 0`).
fn solve_down(x0: f64, span: f64, g: impl Fn(f64) -> f64) -> f64 {
    if g(x0) <= 0.0 {
        return x0;
    }
    let (mut lo, mut hi) = (x0, x0 + span.max(1e-6));
    for _ in 0..48 {
        let m = 0.5 * (lo + hi);
        if g(m) > 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    hi
}

/// All contacts between the car's pieces and the static obstacles (every obstacle in
/// order, then the world's faces), with the crush of the
/// car (in `st`, the car's) and the bend of guard rails (the world's, `RailLine`).
///
/// Each contact is the car piece face in series with the obstacle: overlap = permanent
/// crush + permanent rail deflection + elastic part, force = stiffness x elastic part.
/// Crush (per car piece face) and rail deflection (per rail node) are elastic-plastic:
/// they grow while the force their contacts carry would exceed their plateau, so the
/// force follows the plateau while loading and drops along the stiff elastic line when
/// unloading (the energy of the crush is gone). Both are solved together each tick
/// (Gauss-Seidel over the rail nodes and the crush faces, each a monotone 1-D problem;
/// the faces last, so every face ends on or under its plateau: the total elastic normal
/// force of a face is at most its `Plateau::cap`, see `face_force_bound`).
pub fn resolve(kin: &CarKin, layout: &Layout, st: &mut ContactState, out: &mut Vec<ContactForce>) {
    let mut faces = std::mem::take(&mut st.faces);
    resolve_in(kin, layout, st, &mut faces, out);
    st.faces = faces;
}

fn resolve_in(
    kin: &CarKin,
    layout: &Layout,
    st: &mut ContactState,
    faces: &mut Faces,
    out: &mut Vec<ContactForce>,
) {
    out.clear();
    let car_pos = [kin.pose.translation.x, kin.pose.translation.z];
    let old = std::mem::take(&mut st.sticks);
    if !kin.is_finite() {
        return;
    }
    let boxes: [[Point3<f64>; 8]; 5] = std::array::from_fn(|i| piece_box(kin, i));
    let geo = CarGeom::new(boxes);
    let mut hits = Vec::new();
    // Faces out of contact store nothing.
    let tank0 = std::mem::take(&mut st.tank);
    let obs = Obs::new(
        layout,
        faces,
        [car_pos[0], kin.pose.translation.y, car_pos[1]],
    );
    for i in obs.near() {
        obstacle_hits(
            kin,
            &geo,
            &obs,
            i,
            obs.get(i),
            car_pos,
            &old,
            &st.crush,
            &mut st.sticks,
            &mut hits,
        );
    }
    // A piece inside a closed solid of the world is pushed out of it by the face it is
    // least deep behind (the way out), not by every face it is behind.
    let mut least: Vec<((usize, u32), f64)> = Vec::new();
    for h in hits.iter().filter(|h| h.body != 0) {
        match least.iter_mut().find(|e| e.0 == (h.piece, h.body)) {
            Some(e) => e.1 = e.1.min(h.depth),
            None => least.push(((h.piece, h.body), h.depth)),
        }
    }
    hits.retain(|h| {
        h.body == 0
            || least
                .iter()
                .any(|e| e.0 == (h.piece, h.body) && h.depth <= e.1)
    });
    if ow_debug() && !hits.is_empty() {
        let up = kin.pose.rotation * Vector3::y();
        eprintln!(
            "tilt {:.0} at {:.2} {:.2}: {}",
            up.y.clamp(-1.0, 1.0).acos().to_degrees(),
            kin.pose.translation.x,
            kin.pose.translation.z,
            hits.iter()
                .map(|h| format!(
                    "[p{} f{} d{:.3} {:?} n({:.2},{:.2},{:.2}) y{:.2}]",
                    h.piece, h.face, h.depth, h.kind, h.n.x, h.n.y, h.n.z, h.point.y
                ))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    if hits.is_empty() {
        return;
    }
    // One contact per car corner: at the joint of two segments (or a box's two sides) the
    // same corner is beyond both; keep the deeper.
    let mut keep = vec![true; hits.len()];
    for i in 0..hits.len() {
        for j in 0..hits.len() {
            let (a, b) = (&hits[i], &hits[j]);
            if i != j
                && keep[j]
                && a.piece == b.piece
                && (b.depth > a.depth || (b.depth == a.depth && j < i))
                && a.n.dot(&b.n) > MERGE_COS
                && (a.point - b.point).norm() < MERGE_DIST
            {
                keep[i] = false;
                break;
            }
        }
    }
    let hits: Vec<Hit> = hits
        .into_iter()
        .zip(keep)
        .filter(|h| h.1)
        .map(|h| h.0)
        .collect();

    // Unknowns: crush per (piece, face), deflection per rail node.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut nodes: Vec<(u32, usize)> = Vec::new();
    let mut gi = Vec::with_capacity(hits.len());
    let mut bi = Vec::with_capacity(hits.len());
    for h in &hits {
        let g = (h.piece, h.face);
        gi.push(groups.iter().position(|x| *x == g).unwrap_or_else(|| {
            groups.push(g);
            groups.len() - 1
        }));
        bi.push(h.rail.map(|b| {
            nodes.iter().position(|x| *x == b).unwrap_or_else(|| {
                nodes.push(b);
                nodes.len() - 1
            })
        }));
    }
    // (a rail's node: its dent is the world's, along the line's normal; the push on
    // it is along the hit's normal, back from the car: its deflection that way, and the
    // overlap measured from the rail as built, the model's measure)
    let world = layout.world.as_ref().map(|w| w.world());
    let line = |o: u32| &world.expect("a rail is the world's").rails[o as usize];
    // (the side a node is pushed to: that its line is dented to, else that of the hits
    // on it, summed)
    let mut sgn = vec![0.0; nodes.len()];
    for (i, h) in hits.iter().enumerate() {
        let Some(b) = bi[i] else { continue };
        let (o, k) = nodes[b];
        let nl = line(o).nl[k];
        sgn[b] -= h.n.x * nl[0] + h.n.z * nl[1];
    }
    for (b, &(o, _)) in nodes.iter().enumerate() {
        sgn[b] = line(o)
            .pushed()
            .unwrap_or(if sgn[b] >= 0.0 { 1.0 } else { -1.0 });
    }
    let q0: Vec<f64> = nodes
        .iter()
        .enumerate()
        .map(|(b, &(o, k))| (sgn[b] * line(o).dent(k)).max(0.0))
        .collect();
    let mut hits = hits;
    for (i, h) in hits.iter_mut().enumerate() {
        if let Some(b) = bi[i] {
            let (o, k) = nodes[b];
            let nl = line(o).nl[k];
            h.depth += q0[b] * (h.n.x * nl[0] + h.n.z * nl[1]).abs();
        }
    }
    let c0: Vec<f64> = groups.iter().map(|&(p, f)| st.crush[p][f]).collect();
    let stiff: Vec<f64> = bi
        .iter()
        .map(|b| b.map_or(K_CAR, |_| K_CAR * W_BEAM.k / (K_CAR + W_BEAM.k)))
        .collect();
    let (mut c, mut q) = (c0.clone(), q0.clone());
    let qof = |q: &[f64], i: usize| bi[i].map_or(0.0, |b| q[b]);
    for _sweep in 0..12 {
        for b in 0..nodes.len() {
            let mine: Vec<usize> = (0..hits.len()).filter(|&i| bi[i] == Some(b)).collect();
            let span = mine
                .iter()
                .map(|&i| hits[i].depth - c[gi[i]] - q0[b])
                .fold(0.0, f64::max);
            q[b] = solve_down(q0[b], span, |x| {
                mine.iter()
                    .map(|&i| stiff[i] * (hits[i].depth - c[gi[i]] - x).max(0.0))
                    .sum::<f64>()
                    - Plateau::of(&W_BEAM).force(x)
            });
        }
        for g in 0..groups.len() {
            let mine: Vec<usize> = (0..hits.len()).filter(|&i| gi[i] == g).collect();
            let span = mine
                .iter()
                .map(|&i| hits[i].depth - qof(&q, i) - c0[g])
                .fold(0.0, f64::max);
            let plateau = car_plateau(groups[g].0, groups[g].1);
            c[g] = solve_down(c0[g], span, |x| {
                mine.iter()
                    .map(|&i| stiff[i] * (hits[i].depth - qof(&q, i) - x).max(0.0))
                    .sum::<f64>()
                    - plateau.force(x)
            });
        }
        if nodes.is_empty() {
            break;
        }
    }
    // Commit: crush and rail deflection are permanent; a rail dent spreads along the beam.
    for (g, &(p, f)) in groups.iter().enumerate() {
        st.crush[p][f] = c[g];
    }
    // (all of the tick's pushes are made at once: the cars' tyres read the ground after)
    let mut pushes: Vec<Push> = Vec::new();
    for (b, &(o, k)) in nodes.iter().enumerate() {
        if q[b] <= q0[b] {
            continue;
        }
        // (outwards from the node, by the distance along the line, falling by at most
        // `RAIL_SLOPE`; a node keeps the side it was dented to)
        let l = line(o);
        for dir in [-1i64, 1] {
            let (mut j, mut s) = (k as i64, 0.0);
            while j >= 0 && (j as usize) < l.len() {
                let ju = j as usize;
                if ju != k {
                    let p = (l.pts[ju], l.pts[(j - dir) as usize]);
                    s += (p.0[0] - p.1[0]).hypot(p.0[2] - p.1[2]);
                }
                let top = q[b] - RAIL_SLOPE * s;
                if top <= 0.0 {
                    break;
                }
                let before = pushes.iter_mut().find(|p| (p.line, p.node) == (o, ju));
                // (a node holds its dent as an `f32`)
                let d = before.as_ref().map_or(l.dent(ju), |p| p.to as f32 as f64);
                if sgn[b] * d >= 0.0 && sgn[b] * d < top {
                    let to = sgn[b] * top;
                    match before {
                        Some(p) => p.to = to,
                        None => pushes.push(Push {
                            line: o,
                            node: ju,
                            to,
                        }),
                    }
                }
                j += dir;
            }
        }
    }
    if let (Some(w), false) = (&layout.world, pushes.is_empty()) {
        w.push(&pushes);
    }
    let first = out.len();
    let mut group_of = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        let e = h.depth - c[gi[i]] - qof(&q, i);
        if e <= 0.0 {
            continue;
        }
        let f_el = stiff[i] * e;
        let v = kin.point_velocity(&h.point);
        let approach = -v.dot(&h.n);
        let fn_ = (f_el + C_CONTACT * approach).clamp(0.0, (1.0 + DAMP_CAP) * f_el);
        // Friction against the sliding over the obstacle's face (any direction in it).
        let vn = v.dot(&h.n);
        let vt = v - h.n * vn;
        let vt_len = vt.norm();
        let ft = if vt_len > 1e-6 {
            -vt / vt_len * (friction(h.kind) * fn_).min(CT_CONTACT * vt_len)
        } else {
            Vector3::zeros()
        };
        out.push(ContactForce {
            point: h.point,
            force: h.n * fn_ + ft,
            depth: e,
            crush: c[gi[i]],
            deflection: qof(&q, i),
            piece: h.piece as u8,
            face: h.face as u8,
        });
        group_of.push((gi[i], 0.5 * stiff[i] * e * e, h.n * fn_, ft, v));
    }
    // Passivity. An elastic-plastic contact gives back at most the elastic energy it took
    // in. The geometry above is approximate where a box slides over an edge (the deepest
    // point then moves over the car faster than the car moves, so the depth stops
    // following the car's motion there) or a contact appears or changes face already
    // deep, and the normal force could then push on a car moving away from it for as
    // long as the overlap lasts. Each face keeps an account of the work its normal force
    // has taken from the car (power at the start of the tick, force held over it), never
    // more than the elastic energy stored now (the rest went into crush), and gives back
    // no more than that: where it would overdraw, the normal force (and the friction
    // with it) is scaled down.
    for (g, &(p, f)) in groups.iter().enumerate() {
        let stored: f64 = group_of.iter().filter(|x| x.0 == g).map(|x| x.1).sum();
        let p_n: f64 = group_of
            .iter()
            .filter(|x| x.0 == g)
            .map(|x| x.2.dot(&x.4))
            .sum();
        let mut tank = tank0[p][f];
        if p_n <= 0.0 {
            tank += -p_n * TICK;
        } else {
            let scale = (tank / TICK / p_n).clamp(0.0, 1.0);
            if scale < 1.0 {
                for (k, x) in out[first..].iter_mut().zip(&group_of) {
                    if x.0 == g {
                        k.force = (x.2 + x.3) * scale;
                    }
                }
            }
            tank -= p_n * scale * TICK;
        }
        st.tank[p][f] = tank.clamp(0.0, stored);
    }
}

/// Simulation tick the contact forces are held over [s] (`sim::DT`).
const TICK: f64 = crate::sim::DT;

/// `resolve` for a new car (no memory): tests and one-off queries.
#[cfg(test)]
pub fn static_contacts(kin: &CarKin, layout: &Layout, out: &mut Vec<ContactForce>) {
    resolve(kin, layout, &mut ContactState::default(), out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_physics::CarParams;

    /// Where a border's edge pulls a road's face up steep (another road lies over it there),
    /// the body meets no wall: the places of tusa-cefalu where this was measured.
    #[test]
    fn no_wall_where_an_edge_pulls_the_road_up() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("*** SKIPPED: tusa-cefalu not found, nothing checked ***");
            return;
        };
        let l = Layout::road_scene(&road);
        let mut met = Vec::new();
        for [x, y, z] in [
            [-83275.9, 11.4, -37632.3],
            [-83712.5, 10.0, -37537.0],
            [-81332.0, 6.6, -37120.6],
            [-68352.0, 8.3, -36256.6],
        ] {
            let mut pulled = 0;
            road.terrain
                .solids(x - 1.0, x + 1.0, z - 1.0, z + 1.0, |m| {
                    let n = face_normal(&m.corners());
                    pulled += (m.tri.lies() && n[1].abs() < FACE_STEEP) as usize;
                });
            assert!(pulled > 0, "no pulled face at {x}, {z}: a place to renew");
            let walls = gather(&l, [x, y, z])
                .iter()
                .filter(|f| f.body == 0 && f.bend.is_none())
                .count();
            if walls > 0 {
                met.push(format!("{walls} at {x}, {z}"));
            }
        }
        assert!(met.is_empty(), "walls of the ground: {met:?}");
    }

    /// What is gathered round a car is the same over a border of two pieces, and of four, as
    /// inside one: a rail as built, pushed up to the border and pushed over it, each face
    /// once.
    #[test]
    fn a_rail_over_a_border_is_gathered_as_inside_a_piece() {
        // (the same place twice: at the corner of four pieces, and whole cells away from it)
        const OFF: [f64; 2] = [100.0, 40.0];
        for z in [0.0, -1.0] {
            let [over, inside] = [[0.0; 2], OFF]
                .map(|o| rail_on_flat([o[0] - 20.0, o[1] + z], [o[0] + 20.0, o[1] + z]));
            for peak in [0.0, 0.05, 0.12, 0.5, 1.0, 3.0, -0.5] {
                let found = [(&over, [0.0; 2]), (&inside, OFF)].map(|(l, o)| {
                    let w = l.world.as_ref().unwrap();
                    let n = w.world().rails[0].len();
                    let to: Vec<Push> = (0..n)
                        .map(|node| {
                            let off = 0.5 * node.abs_diff(n / 2) as f64;
                            let d = (f64::abs(peak) - RAIL_SLOPE * off).max(0.0);
                            Push {
                                line: 0,
                                node,
                                to: d.copysign(peak),
                            }
                        })
                        .collect();
                    w.push(&to);
                    // (each face's line from one end, whichever triangle gave it)
                    let mut faces: Vec<_> = gather(l, [o[0] + 0.3, 0.3, o[1] - 0.7])
                        .into_iter()
                        .map(|f| {
                            let Shape::Segment { a, b, y, .. } = f.ob.shape else {
                                panic!("a face is a line")
                            };
                            let at = |p: [f64; 2]| [p[0] - o[0], p[1] - o[1]];
                            let (a, b, (_, i, k)) = (at(a), at(b), f.bend.expect("the rail's"));
                            if (i, a[0] + a[1]) <= (k, b[0] + b[1] - 1e-3) {
                                ((i, k, f.out), [a, b, y])
                            } else {
                                ((k, i, f.out.map(|s| -s)), [b, a, y])
                            }
                        })
                        .collect();
                    faces.sort_by_key(|f| f.0);
                    faces
                });
                let [over, mut inside] = found;
                assert!(over.len() > 10, "{} faces", over.len());
                let what = format!("the rail at {z}, pushed {peak} m");
                assert_eq!(over.len(), inside.len(), "{what}");
                for (name, at) in over {
                    let same = |f: &((u32, u32, Option<i8>), [[f64; 2]; 3])| {
                        let mut d = f.1.iter().flatten().zip(at.iter().flatten());
                        f.0 == name && d.all(|(a, b)| (a - b).abs() < 1e-4)
                    };
                    let k = inside.iter().position(same);
                    inside.remove(k.unwrap_or_else(|| {
                        panic!("{what}: {name:?} at {at:?} is not gathered inside a piece")
                    }));
                }
            }
        }
    }

    fn car_at_origin() -> Car {
        let mut car = Car::new(CarParams::roadster());
        car.reset(Vector3::new(0.0, 0.0, 0.0), 0.0);
        car
    }

    /// A guard rail of the one world from `a` to `b` on flat ground.
    fn rail_on_flat(a: [f64; 2], b: [f64; 2]) -> Layout {
        Layout {
            world: Some(crate::test_ground::rails(&[crate::test_ground::line(
                a, b, 1.0, 0.0,
            )])),
            ..Default::default()
        }
    }

    #[test]
    fn guard_rail_segment_pushes_the_car_away() {
        let car = car_at_origin();
        let kin = CarKin::of(&car);
        let mut out = Vec::new();
        // A rail across the nose (x = 1.65, nose tip at 1.72), and one along the right side.
        for (a, b, dir) in [
            ([1.65, -3.0], [1.65, 3.0], [-1.0, 0.0]),
            ([-3.0, 0.85], [3.0, 0.85], [0.0, -1.0]),
        ] {
            let layout = rail_on_flat(a, b);
            static_contacts(&kin, &layout, &mut out);
            assert!(!out.is_empty(), "no contact with the rail {a:?}-{b:?}");
            let f: Vector3<f64> = out.iter().map(|c| c.force).sum();
            assert!(
                f.x * dir[0] + f.z * dir[1] > 0.0,
                "rail {a:?}-{b:?} pulls the car in: {f:?}"
            );
            assert!(f.y.abs() < 1e-9, "horizontal only");
        }
        // Far away: nothing.
        let layout = rail_on_flat([10.0, -3.0], [10.0, 3.0]);
        static_contacts(&kin, &layout, &mut out);
        assert!(out.is_empty());
    }

    /// A segment across the car's nose (x = 1.65) with a height range.
    fn nose_wall(y: [f64; 2]) -> Layout {
        Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [1.65, -3.0],
                    b: [1.65, 3.0],
                    r: 0.12,
                    y,
                },
                kind: ObstacleKind::Wall,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn segments_only_touch_within_their_height_range() {
        let car = car_at_origin();
        let kin = CarKin::of(&car);
        let mut out = Vec::new();
        assert!(
            PIECE_Y
                .iter()
                .all(|&(lo, hi)| lo >= 0.0 && hi < 0.9 && hi > lo),
            "piece heights {PIECE_Y:?}"
        );
        // A wall in the valley 8-10 m below a deck the car is on: not touched.
        static_contacts(&kin, &nose_wall([-10.0, -8.0]), &mut out);
        assert!(out.is_empty(), "wall below the deck touched");
        // A parapet / wall at the car's level: touched.
        static_contacts(&kin, &nose_wall([0.0, 1.0]), &mut out);
        assert!(!out.is_empty());
        // Something well above (a bridge deck edge over the road): not touched.
        static_contacts(&kin, &nose_wall([5.0, 6.0]), &mut out);
        assert!(out.is_empty());
    }

    /// A body coming down onto a rail of 1 m pieces rests on its beam even while another
    /// piece is in a side contact with the same rail 2 m along (a car going over a rail
    /// with a wheel still against it): the contact on the top is not overridden by the
    /// side passed along the rail.
    #[test]
    fn body_coming_down_onto_a_rail_rests_on_it_beside_a_side_contact() {
        let layout = rail_on_flat([-10.0, 0.0], [10.0, 0.0]);
        // Across the rail (its axis along Z), the body's floor 3 cm into the beam's top.
        let mut car = car_at_origin();
        let floor = PIECE_Y[0].0;
        car.set_pose(
            Vector3::new(0.0, crate::layout::RAIL_BEAM[1] - 0.03 - floor, 0.0),
            m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
                &Vector3::y_axis(),
                std::f64::consts::FRAC_PI_2,
            ),
        );
        let kin = CarKin::of(&car);
        // A face of the beam 2 m along, on the side of the car's middle: a front wheel in a
        // side contact on it.
        let o = kin.pose.translation;
        let along = gather(&layout, [o.x, o.y, o.z])
            .into_iter()
            .find(|f| match f.ob.shape {
                Shape::Segment { a, b, .. } => {
                    f.bend.is_some() && a[1] < 0.0 && b[1] < 0.0 && a[0].min(b[0]) > 1.9
                }
                _ => false,
            })
            .expect("a face of the beam 2 m along");
        let side = Stick {
            side: along.out.expect("its outside"),
            face: 2,
            end: 0,
            top: false,
            dir: [0.0; 3],
        };
        for seeded in [false, true] {
            let mut st = ContactState::default();
            if seeded {
                st.sticks.push(((1, along.id, 0), side));
            }
            let mut out = Vec::new();
            resolve(&kin, &layout, &mut st, &mut out);
            let up: f64 = out.iter().filter(|c| c.piece == 0).map(|c| c.force.y).sum();
            let across: f64 = out
                .iter()
                .filter(|c| c.piece == 0)
                .map(|c| c.force.z.abs())
                .sum();
            assert!(
                out.iter().any(|c| c.piece == 0 && c.face == 5) && up > 0.0,
                "seeded {seeded}: the floor does not rest on the beam: {out:?}"
            );
            assert!(
                across < 0.5 * up,
                "seeded {seeded}: pushed across the rail {across:.0} N against {up:.0} N up"
            );
        }
    }
}

/// The body against the one world's solids: a car nosed 5 cm into a house wall is pushed
/// out, and what one tick of contact costs there and in the open.
#[cfg(test)]
mod one_world_body {
    use super::*;
    use m7_physics::CarParams;
    use std::time::Instant;

    fn inside(pts: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut c = false;
        let n = pts.len();
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                c = !c;
            }
        }
        c
    }

    #[test]
    #[ignore]
    fn one_world_body() {
        let road = crate::scene::road(crate::scene::SceneId::Busa).expect("busa");
        let t = &road.terrain;
        let layout = Layout::road_scene(&road);
        let mut car = Car::new(CarParams::roadster());
        let (mut tried, mut pushed, mut cost, mut n) = (0, 0, 0.0, 0);
        let mut spots = String::new();
        // (the first 40 houses with a long enough wall on open level ground before it)
        for b in road
            .scene
            .buildings
            .iter()
            .filter(|b| b.pts.len() >= 3 && b.height > 2.5)
        {
            if tried == 40 {
                break;
            }
            let k = (0..b.pts.len())
                .max_by(|&i, &j| {
                    let l = |i: usize| {
                        let (a, c) = (b.pts[i], b.pts[(i + 1) % b.pts.len()]);
                        (c[0] - a[0]).hypot(c[1] - a[1])
                    };
                    l(i).total_cmp(&l(j))
                })
                .unwrap();
            let (a, c) = (b.pts[k], b.pts[(k + 1) % b.pts.len()]);
            let l = (c[0] - a[0]).hypot(c[1] - a[1]);
            if l < 4.0 {
                continue;
            }
            let m = [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0];
            let mut nrm = [(c[1] - a[1]) / l, -(c[0] - a[0]) / l];
            if inside(&b.pts, [m[0] + nrm[0] * 0.3, m[1] + nrm[1] * 0.3]) {
                nrm = [-nrm[0], -nrm[1]];
            }
            // (the car's nose 5 cm through the wall, facing it)
            let d = CAR_PIECES[0].1 - 0.05;
            let p = [m[0] + nrm[0] * d, m[1] + nrm[1] * d];
            let g = t.top(p[0], p[1]);
            if (g - t.top(m[0] + nrm[0] * 0.5, m[1] + nrm[1] * 0.5)).abs() > 0.3
                || (b.floor - g).abs() > 0.5
            {
                continue;
            }
            tried += 1;
            spots += &format!("{} {} {}\n", p[0], p[1], (nrm[1]).atan2(-nrm[0]));
            car.reset(Vector3::new(p[0], g, p[1]), (nrm[1]).atan2(-nrm[0]));
            let kin = CarKin::of(&car);
            let mut out = Vec::new();
            static_contacts(&kin, &layout, &mut out);
            let f: Vector3<f64> = out.iter().map(|c| c.force).sum();
            if f.x * nrm[0] + f.z * nrm[1] > 0.0 {
                pushed += 1;
            } else {
                println!("not pushed at {p:?}: {} contacts, force {f:?}", out.len());
            }
            let mut st = ContactState::default();
            let t0 = Instant::now();
            for _ in 0..1000 {
                resolve(&kin, &layout, &mut st, &mut out);
            }
            cost += t0.elapsed().as_secs_f64() * 1e6 / 1000.0;
            n += 1;
        }
        if let Ok(f) = std::env::var("OW_SPOTS") {
            std::fs::write(f, &spots).unwrap();
        }
        // In the open: the start, nothing near.
        let s = road.scene.start;
        car.reset(Vector3::new(s[0], t.top(s[0], s[1]), s[1]), s[2]);
        let kin = CarKin::of(&car);
        let (mut st, mut out) = (ContactState::default(), Vec::new());
        let t0 = Instant::now();
        for _ in 0..1000 {
            resolve(&kin, &layout, &mut st, &mut out);
        }
        let open = t0.elapsed().as_secs_f64() * 1e6 / 1000.0;
        // Moving: 30 m/s from the start along its heading, 3 cm a tick, 1000 ticks.
        let (mut st, mut kins) = (ContactState::default(), Vec::new());
        for i in 0..1000 {
            let d = 0.03 * i as f64;
            let (x, z) = (s[0] + d * s[2].cos(), s[1] - d * s[2].sin());
            car.reset(Vector3::new(x, t.top(x, z), z), s[2]);
            kins.push(CarKin::of(&car));
        }
        let t0 = Instant::now();
        for kin in &kins {
            resolve(kin, &layout, &mut st, &mut out);
        }
        let moving = t0.elapsed().as_secs_f64() * 1e6 / 1000.0;
        println!("house walls: {pushed} of {tried} pushed out; one tick of contact {:.1} us at a wall, {open:.1} us at the start, {moving:.1} us moving from it at 30 m/s", cost / n.max(1) as f64);
        assert!(pushed * 10 >= tried * 9, "{pushed} of {tried}");
    }
}

/// The roadster driven at a kerb of the one world, square on at walking pace with a
/// little throttle: whether it gets over, kerb by kerb.
#[cfg(test)]
mod one_world_kerbs {
    use crate::shaping::RawInput;
    use crate::sim::Sim;
    use m7_physics::nalgebra::Vector3;

    #[test]
    #[ignore]
    fn one_world_kerbs() {
        let mut sim = Sim::new();
        sim.set_scene(crate::scene::SceneId::Busa).expect("busa");
        let road = sim.road.clone().expect("road");
        let t = road.terrain.clone();
        let s = road.scene.start;
        let mut kerbs: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
        let r = 400.0;
        t.solids(s[0] - r, s[0] + r, s[1] - r, s[1] + r, |m| {
            if kerbs.len() >= 12 || m.tri.give.is_some() {
                return;
            }
            let q = m.corners();
            let (y0, y1) = (
                q.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min),
                q.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max),
            );
            if !(0.08..0.25).contains(&(y1 - y0)) {
                return;
            }
            let (mut a, mut b, mut l) = ([0.0; 2], [0.0; 2], -1.0);
            for (i, k) in [(0, 1), (1, 2), (2, 0)] {
                let d = (q[i][0] - q[k][0]).hypot(q[i][2] - q[k][2]);
                if d > l {
                    (a, b, l) = ([q[i][0], q[i][2]], [q[k][0], q[k][2]], d);
                }
            }
            if l < 3.0 {
                return;
            }
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if kerbs
                .iter()
                .any(|k| (k.0[0] - m[0]).hypot(k.0[1] - m[1]) < 30.0)
            {
                return;
            }
            let nl = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let at = |d: f64| t.top(m[0] + nl[0] * d, m[1] + nl[1] * d);
            // (low side flat for 5 m, the kerb's top on the other)
            for sd in [1.0, -1.0] {
                let low: Vec<f64> = [0.3, 1.5, 3.0, 5.0].iter().map(|d| at(sd * d)).collect();
                let high = at(-sd * 0.3);
                if low.iter().all(|h| (h - y0).abs() < 0.04) && (high - y1).abs() < 0.04 {
                    kerbs.push((m, [nl[0] * sd, nl[1] * sd], y1 - y0));
                }
            }
        });
        let mut over = 0;
        for (m, n, h) in &kerbs {
            let p = [m[0] + n[0] * 5.0, m[1] + n[1] * 5.0];
            let yaw = (n[1]).atan2(-n[0]);
            sim.teleport(0, p, yaw);
            sim.cars[0]
                .car
                .set_motion(Vector3::new(8.0 / 3.6, 0.0, 0.0), Vector3::zeros());
            let raw = RawInput {
                throttle: 0.25,
                direct_pedals: true,
                direct_steer: true,
                ..Default::default()
            };
            for _ in 0..(4.0 / crate::sim::DT) as usize {
                sim.tick(&raw);
            }
            let c = sim.cars[0].car.chassis_pose().translation;
            let past = -((c.x - m[0]) * n[0] + (c.z - m[1]) * n[1]);
            let kmh = sim.cars[0].car.velocity().norm() * 3.6;
            println!("kerb {h:.2} m at {m:?}: centre {past:+.2} m past it, {kmh:.1} km/h");
            if past > 0.5 {
                over += 1;
            }
        }
        println!("over {over} of {} kerbs", kerbs.len());
    }
}

/// (trial: `OW_DEBUG` set, the contacts of every tick printed)
fn ow_debug() -> bool {
    static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *F.get_or_init(|| std::env::var("OW_DEBUG").is_ok())
}
