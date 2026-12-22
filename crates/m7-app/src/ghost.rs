//! The ghost: the best timed run recorded, kept, and driven again beside the driver.
//!
//! While the clock of a timed run goes the car is recorded (`Recording`): its body, its
//! wheels and its steering, `RATE_HZ` times a second. A run that finishes and counts
//! (`course_run::Runs::finished`) is kept when it is faster than the ghost there is for the
//! same place, car and, on the coast road, set-up (`Key`): one file each, in `ghosts/`
//! beside the best times. Poses are kept, not inputs, so a ghost is drawn the same on every
//! machine.

use crate::course_run::Runs;
use crate::courses::{tenths, Phase};
use crate::rewind::{slerp, Pose, View, JUMP_M};
use crate::sim_car::SimCar;
use crate::SimRes;
use bevy::math::{Quat, Vec3};
use bevy::prelude::*;
use std::sync::Arc;

/// Recorded frames a second (a choice): between two of them a car braking at 1 g is drawn
/// 1.4 mm from where it was (a t^2 / 8); a wheel's hop is smoothed.
const RATE_HZ: f64 = 30.0;
/// The units kept: times [s], lengths [m], quaternion and direction parts, angles [rad].
const UNIT_T: f64 = 1.0e-3;
const UNIT_M: f64 = 1.0e-4;
const UNIT_Q: f64 = 1.0 / 32767.0;
const UNIT_A: f64 = 1.0e-3;
/// The numbers of a frame: the time, the body's place (3) and turn (4), the wheels
/// (`WHEEL` each), the steering.
const N: usize = 1 + 3 + 4 + 4 * WHEEL + 1;
/// A wheel in the body's frame: its centre (3), its axle's direction forward and up (its
/// part to the right follows), how far it has rolled (it turns more than half round
/// between two frames, so the whole angle is kept).
const WHEEL: usize = 6;
/// The file's format; another one is not read.
const FORMAT: u64 = 1;

/// One moment of a run, in the units above.
type Frame = [i32; N];

/// What a ghost is the best of.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Key {
    pub place: String,
    pub car: String,
    /// The set-up where records are kept by it (the coast road), else empty.
    pub class: String,
    /// The course's version: a changed course has no ghost yet.
    pub course: String,
}

impl Key {
    fn file(&self) -> std::path::PathBuf {
        let mut h = crate::road_course::Fnv::default();
        h.str(&self.class);
        h.str(&self.course);
        let name = format!("{}-{}-{}.json", self.place, self.car, h.hex());
        crate::paths::dirs().data.join("ghosts").join(name)
    }
}

/// A recorded run.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ghost {
    pub car: String,
    /// The car's paint and its tyre's radius and width [m] where they are drawn as fitted.
    pub paint: usize,
    pub tyre: Option<(f32, f32)>,
    pub driver: Option<String>,
    /// The run's time with its penalties [s].
    pub total: f64,
    frames: Vec<Frame>,
}

/// A run being recorded.
struct Recording {
    /// The start it began at [s of simulation]: another one is another run or lap.
    t0: f64,
    ghost: Ghost,
    /// How far each wheel has rolled [rad], and when that was [s].
    roll: [f64; 4],
    at: f64,
}

/// The part of a wheel's turn in the body's frame that is its rolling: (the axle, the angle
/// about it).
fn axle_and_roll(q: Quat) -> (Vec3, f64) {
    let axle = q * Vec3::Z;
    let r = Quat::from_rotation_arc(Vec3::Z, axle).inverse() * q;
    (axle, 2.0 * (r.z as f64).atan2(r.w as f64))
}

impl Recording {
    fn new(car: &SimCar, t0: f64) -> Recording {
        Recording {
            t0,
            ghost: Ghost {
                car: car.kind.key().into(),
                paint: car.kind.paint(),
                tyre: car.kind.def().drawn_tyre.map(|f| f(car.car.params())),
                ..default()
            },
            roll: [0.0; 4],
            at: t0,
        }
    }

    /// The car as it is at `now` [s of simulation]. The rolling is followed on every call,
    /// a frame kept at `RATE_HZ`, and at the run's `end`.
    fn take(&mut self, car: &SimCar, now: f64, end: bool) {
        let unit = |v: f64, u: f64| (v / u).round() as i32;
        let body = car.car.chassis_pose();
        let q = |r: &m7_physics::nalgebra::UnitQuaternion<f64>| {
            Quat::from_xyzw(r.i as f32, r.j as f32, r.k as f32, r.w as f32)
        };
        let mut f = [0; N];
        for i in 0..4 {
            let w = body.inverse() * car.car.wheel_pose(i);
            let (axle, angle) = axle_and_roll(q(&w.rotation));
            // Rolled on by about its speed's worth: the turn nearest to that which gives
            // this angle. (Rolling forward is negative about the axle.)
            let spin = car.car.telemetry().wheels[i].spin_speed;
            let guess = self.roll[i] - spin * (now - self.at);
            let round = std::f64::consts::TAU;
            self.roll[i] = angle + ((guess - angle) / round).round() * round;
            let p = w.translation.vector;
            let part = [
                unit(p.x, UNIT_M),
                unit(p.y, UNIT_M),
                unit(p.z, UNIT_M),
                unit(axle.x as f64, UNIT_Q),
                unit(axle.y as f64, UNIT_Q),
                unit(self.roll[i], UNIT_A),
            ];
            f[8 + i * WHEEL..][..WHEEL].copy_from_slice(&part);
        }
        self.at = now;
        let t = now - self.t0;
        let last = self.ghost.frames.last();
        if !end && last.is_some_and(|l| t < l[0] as f64 * UNIT_T + 0.9 / RATE_HZ) {
            return;
        }
        f[0] = unit(t, UNIT_T);
        let p = body.translation.vector;
        for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
            f[1 + k] = unit(v, UNIT_M);
        }
        for (k, v) in q(&body.rotation).to_array().into_iter().enumerate() {
            f[4 + k] = unit(v as f64, UNIT_Q);
        }
        f[N - 1] = unit(car.controls.steer, UNIT_Q);
        self.ghost.frames.push(f);
    }
}

impl Ghost {
    /// The car `t` seconds after its start, for the render origin `o`; None past its finish.
    pub fn view(&self, t: f64, o: [f64; 2]) -> Option<View> {
        let time = |f: &Frame| f[0] as f64 * UNIT_T;
        if t > time(self.frames.last()?) {
            return None;
        }
        let i = self.frames.partition_point(|f| time(f) <= t).max(1) - 1;
        let a = &self.frames[i];
        let b = self.frames.get(i + 1).unwrap_or(a);
        let dt = time(b) - time(a);
        let far = (1..4)
            .map(|k| ((b[k] - a[k]) as f64 * UNIT_M).powi(2))
            .sum::<f64>()
            .sqrt();
        // (Put down elsewhere by a reset, faster than any car of ours drives: not a path.)
        let jump = far > JUMP_M as f64 + 100.0 * dt;
        let s = if jump || dt <= 0.0 {
            0.0
        } else {
            ((t - time(a)) / dt).clamp(0.0, 1.0)
        };
        let mix = |k: usize, u: f64| (a[k] as f64 + (b[k] - a[k]) as f64 * s) * u;
        let turn = |f: &Frame| {
            Quat::from_array(std::array::from_fn(|k| (f[4 + k] as f64 * UNIT_Q) as f32)).normalize()
        };
        let world = std::array::from_fn(|k| mix(1 + k, UNIT_M));
        let body = Pose {
            p: crate::rewind::render(world, o),
            q: slerp(turn(a), turn(b), s as f32),
        };
        let wheels = std::array::from_fn(|i| {
            let k = 8 + i * WHEEL;
            let p = Vec3::from_array(std::array::from_fn(|j| mix(k + j, UNIT_M) as f32));
            let (x, y) = (mix(k + 3, UNIT_Q) as f32, mix(k + 4, UNIT_Q) as f32);
            let axle = Vec3::new(x, y, (1.0 - x * x - y * y).max(0.0).sqrt());
            let roll = mix(k + 5, UNIT_A) % std::f64::consts::TAU;
            Pose {
                p: body.p + body.q * p,
                q: body.q
                    * Quat::from_rotation_arc(Vec3::Z, axle)
                    * Quat::from_rotation_z(roll as f32),
            }
        });
        let mut ch = [0.0; crate::rewind::NCH];
        ch[crate::rewind::ch::STEER] = mix(N - 1, UNIT_Q) as f32;
        Some(View {
            chassis: body,
            world,
            vel: Vec3::ZERO,
            wheels,
            links: Default::default(),
            ch,
            sliding: false,
        })
    }

    /// The file: what it is in words, the frames as differences from one to the next,
    /// compressed, as text (the browser's storage holds text alone).
    fn to_json(&self) -> String {
        let mut bytes = Vec::new();
        let mut last = [0i32; N];
        for f in &self.frames {
            for (v, l) in f.iter().zip(&mut last) {
                let d = v.wrapping_sub(*l);
                // (small either way: the sign in the lowest bit, seven bits to a byte)
                let mut z = ((d << 1) ^ (d >> 31)) as u32;
                while z >= 0x80 {
                    bytes.push(z as u8 | 0x80);
                    z >>= 7;
                }
                bytes.push(z as u8);
                *l = *v;
            }
        }
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 6);
        serde_json::json!({
            "format": FORMAT,
            "car": self.car,
            "paint": self.paint,
            "tyre": self.tyre.map(|(r, w)| [r, w]),
            "driver": self.driver,
            "total_s": self.total,
            "frames": to_base64(&packed),
        })
        .to_string()
    }

    fn from_json(text: &str) -> Option<Ghost> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        if v["format"].as_u64() != Some(FORMAT) {
            return None;
        }
        let packed = from_base64(v["frames"].as_str()?)?;
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).ok()?;
        let mut bytes = bytes.into_iter();
        let mut frames = Vec::new();
        let mut last = [0i32; N];
        while !bytes.as_slice().is_empty() {
            for l in &mut last {
                let (mut z, mut shift) = (0u32, 0);
                loop {
                    let b = bytes.next()?;
                    z |= ((b & 0x7f) as u32).checked_shl(shift)?;
                    shift += 7;
                    if b < 0x80 {
                        break;
                    }
                }
                *l = l.wrapping_add((z >> 1) as i32 ^ -((z & 1) as i32));
            }
            frames.push(last);
        }
        let size = |k: usize| v["tyre"][k].as_f64().map(|x| x as f32);
        Some(Ghost {
            car: v["car"].as_str()?.into(),
            paint: v["paint"].as_u64()? as usize,
            tyre: size(0).zip(size(1)),
            driver: v["driver"].as_str().map(String::from),
            total: v["total_s"].as_f64()?,
            frames,
        })
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base 64 without padding.
fn to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for k in 0..=c.len() {
            out.push(BASE64[(n >> (18 - 6 * k)) as usize & 63] as char);
        }
    }
    out
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for c in text.as_bytes().chunks(4) {
        let mut n = 0u32;
        for b in c {
            n = n << 6 | BASE64.iter().position(|x| x == b)? as u32;
        }
        n <<= 6 * (4 - c.len());
        out.extend_from_slice(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

/// The recorder and the ghost to race.
#[derive(Resource, Default)]
pub struct Ghosts {
    /// Kept in files (game runs; not tool runs).
    persist: bool,
    recording: Option<Recording>,
    /// The ghost of `key`, if there is one.
    best: Option<Arc<Ghost>>,
    key: Option<Key>,
    phase: Option<Phase>,
}

impl Ghosts {
    /// The ghost for `key` brought in, if it is another than the one here.
    fn fetch(&mut self, key: Option<Key>) {
        if self.key == key {
            return;
        }
        let text = key
            .as_ref()
            .filter(|_| self.persist)
            .and_then(|k| crate::store::read_to_string(&k.file()).ok());
        self.best = text.and_then(|t| Ghost::from_json(&t)).map(Arc::new);
        self.key = key;
    }

    /// The run recorded finished and counts: kept if no ghost of its key is as fast (as the
    /// clock shows it).
    fn keep(&mut self, key: Key, total: f64, driver: Option<String>) {
        let Some(r) = self.recording.take() else {
            return;
        };
        self.fetch(Some(key));
        let beaten = |g: &Arc<Ghost>| tenths(total) < tenths(g.total);
        if !self.best.as_ref().is_none_or(beaten) {
            return;
        }
        let ghost = Arc::new(Ghost {
            total,
            driver,
            ..r.ghost
        });
        self.best = Some(ghost.clone());
        let Some(path) = self.key.as_ref().map(Key::file).filter(|_| self.persist) else {
            return;
        };
        // (Beside the frame: a coast run is some megabytes to pack.)
        let save = async move {
            if let Some(d) = path.parent() {
                let _ = crate::store::create_dir_all(d);
            }
            if let Err(e) = crate::store::write(&path, &ghost.to_json()) {
                warn!("cannot save {}: {e}", path.display());
            }
        };
        bevy::tasks::IoTaskPool::get().spawn(save).detach();
    }
}

/// The run followed: recorded while its clock goes, kept when it finishes and counts, and
/// the ghost of the place and car brought in before the start.
fn follow(mut ghosts: ResMut<Ghosts>, mut runs: ResMut<Runs>, sim: Res<SimRes>) {
    let (g, car) = (&mut *ghosts, &sim.0.cars[0]);
    let now = sim.0.ticks as f64 * crate::sim::DT;
    if let Some((key, total, driver)) = runs.finished.take() {
        if let Some(r) = g.recording.as_mut() {
            r.take(car, now, true);
        }
        g.keep(key, total, driver);
    }
    let run = runs.run.as_ref().map(|r| &r.1);
    let phase = run.map(|r| r.phase);
    if phase != g.phase {
        g.phase = phase;
        g.fetch(runs.ghost_key(&sim.0));
    }
    let Some(run) = run.filter(|r| r.phase == Phase::Running) else {
        g.recording = None;
        return;
    };
    if g.recording.as_ref().is_none_or(|r| r.t0 != run.t0) {
        g.recording = Some(Recording::new(car, run.t0));
    }
    if let Some(r) = g.recording.as_mut().filter(|r| now > r.at) {
        r.take(car, now, false);
    }
}

pub struct GhostPlugin {
    pub persist: bool,
}

impl Plugin for GhostPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Ghosts {
            persist: self.persist,
            ..default()
        })
        .add_systems(
            Update,
            follow
                .in_set(crate::Stage::Physics)
                .after(crate::course_run::update_runs),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::rewind::render;

    /// A car driven off the lot's start with some steering: recorded at 60 looks a second,
    /// and its poses [s, world place, body, wheels] at every look.
    #[allow(clippy::type_complexity)]
    fn drive(kind: CarKind, seconds: f64) -> (Ghost, Vec<(f64, [f64; 3], Quat, [Pose; 4])>) {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, kind);
        for _ in 0..500 {
            sim.tick(&Default::default());
        }
        let t0 = sim.ticks as f64 * crate::sim::DT;
        let mut r = Recording::new(&sim.cars[0], t0);
        let mut seen = Vec::new();
        for look in 0..(seconds * 60.0) as u32 {
            let raw = crate::shaping::RawInput {
                throttle: 1.0,
                steer: (look as f64 * 0.02).sin() * 0.4,
                ..Default::default()
            };
            sim.advance(1.0 / 60.0, &raw);
            let now = sim.ticks as f64 * crate::sim::DT;
            r.take(&sim.cars[0], now, false);
            let pose = |p: &m7_physics::nalgebra::Isometry3<f64>| {
                let (v, q) = (p.translation.vector, p.rotation);
                Pose {
                    p: render([v.x, v.y, v.z], [0.0; 2]),
                    q: Quat::from_xyzw(q.i as f32, q.j as f32, q.k as f32, q.w as f32),
                }
            };
            let car = &sim.cars[0].car;
            let v = car.chassis_pose().translation.vector;
            let body = pose(&car.chassis_pose()).q;
            let wheels = std::array::from_fn(|i| pose(&car.wheel_pose(i)));
            seen.push((now - t0, [v.x, v.y, v.z], body, wheels));
        }
        (r.ghost, seen)
    }

    /// The ghost is where the car was, at the frames kept and between them, also once its
    /// wheels turn more than half round from one frame to the next.
    #[test]
    fn a_ghost_goes_where_the_car_went() {
        for kind in CarKind::ALL {
            let (g, seen) = drive(kind, 12.0);
            assert!(g.frames.len() < seen.len() * 6 / 10, "{kind:?}: 30 a second");
            for (t, at, body, wheels) in &seen[..seen.len() - 2] {
                let v = g.view(*t, [0.0; 2]).unwrap();
                let off = v.chassis.p.distance(render(*at, [0.0; 2]));
                assert!(off < 0.01, "{kind:?} {t:.2} s: {off} m off");
                assert!(v.chassis.q.angle_between(*body) < 0.01, "{kind:?} {t:.2} s");
                for (i, (a, b)) in v.wheels.iter().zip(wheels).enumerate() {
                    assert!(a.p.distance(b.p) < 0.02, "{kind:?} {t:.2} s, wheel {i}");
                    let turn = a.q.angle_between(b.q);
                    assert!(turn < 0.15, "{kind:?} {t:.2} s, wheel {i}: {turn} rad off");
                }
            }
            assert!(g.view(13.0, [0.0; 2]).is_none(), "gone past its finish");
        }
    }

    /// The file gives back the run bit for bit and is small; a damaged one, or another
    /// format's, is no ghost.
    #[test]
    fn a_ghost_survives_its_file() {
        let (mut g, _) = drive(CarKind::CupHatchback, 20.0);
        g.driver = Some("Ann \"é\"".into());
        g.total = 20.0;
        let text = g.to_json();
        assert_eq!(Ghost::from_json(&text), Some(g));
        println!("a ghost's file: {} bytes a second", text.len() / 20);
        assert!(text.len() < 20 * 3000, "{} bytes", text.len());
        assert_eq!(Ghost::from_json(&text[..text.len() / 2]), None);
        assert_eq!(Ghost::from_json(&text.replace("\"frames\":\"", "\"frames\":\"AAAA")), None);
        assert_eq!(Ghost::from_json(&text.replace("\"format\":1", "\"format\":2")), None);
        for n in 0..20u8 {
            let bytes: Vec<u8> = (0..n).map(|k| k.wrapping_mul(83)).collect();
            assert_eq!(from_base64(&to_base64(&bytes)).unwrap(), bytes);
        }
    }

    /// A reset's jump on the way is not driven through.
    #[test]
    fn a_ghost_jumps_where_the_car_was_put_down() {
        let at = |t: i32, x: i32| {
            let mut f = [0; N];
            (f[0], f[1], f[7]) = (t, x, 32767);
            f
        };
        let g = Ghost {
            frames: vec![at(0, 0), at(1000, 200_000), at(1033, 900_000)],
            ..default()
        };
        let x = |t: f64| g.view(t, [0.0; 2]).unwrap().chassis.p.x;
        assert_eq!((x(0.5), x(1.02), x(1.033)), (10.0, 20.0, 90.0));
    }

    /// A finished run is kept when it beats the ghost there is, a slower one or a tie not.
    #[test]
    fn the_faster_run_is_the_ghost() {
        let car = SimCar::new(CarKind::Roadster, crate::sim::Sim::new().terrain.clone());
        let mut g = Ghosts::default();
        let key = |car: &str| Key { car: car.into(), ..default() };
        let mut finish = |k: &str, total: f64| {
            g.recording = Some(Recording::new(&car, 0.0));
            g.keep(key(k), total, None);
            g.best.as_ref().map(|b| b.total)
        };
        assert_eq!(finish("a", 60.0), Some(60.0));
        assert_eq!(finish("a", 61.0), Some(60.0));
        assert_eq!(finish("a", 59.98), Some(60.0), "the same on the clock");
        assert_eq!(finish("a", 58.0), Some(58.0));
        assert_eq!(finish("b", 90.0), Some(90.0), "another car's");
    }
}
