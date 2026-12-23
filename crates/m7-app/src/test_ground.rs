//! Ground for the tests to stand a car on: one or two materials, level or on a steady
//! grade, and the script that drives it. What each material is (friction, soil,
//! sound) is the scenes' own table (`m7_scene::Surface::ground`, `feel::of_surface`).
//! And guard rails on flat ground, made by the one world from their lines (`rails`).

use crate::feel::Feel;
use crate::layout::{Layout, Obstacle};
use crate::shaping::RawInput;
use crate::sim::{Sim, DT};
use m7_physics::terrain::{Ground, Terrain};
use m7_physics::{Moisture, SoilKind};
use m7_scene::format::{CoverGrid, Grid, Line3, RoughSpec, Scene};
use m7_scene::{Cover, SceneTerrain, Surface};
use std::sync::Arc;

/// Depth of the mud over firm ground [m] (a choice: the depth the soil tests use for mud on
/// firm ground, `m7-physics/tests/soil.rs`; within reach of every car's tyres).
const MUD_DEPTH: f64 = 0.15;

/// A material by name: its physics ground and its sound.
pub fn material(key: &str) -> (Ground, Feel) {
    let of =
        |s: Surface, m: Moisture| (s.ground(m), crate::feel::of_surface(s, m == Moisture::Wet));
    let cover = |c: Cover, m: Moisture| of(Surface::Ground(c), m);
    match key {
        "asphalt" => of(Surface::Asphalt, Moisture::Dry),
        "gravel" => cover(Cover::Gravel, Moisture::Dry),
        // Grass grown on soft loam: the table's grass, giving way as its sandy loam does.
        "loam" => {
            let (g, feel) = cover(Cover::Grass, Moisture::Dry);
            (Ground::loose(g.mu_scale, SoilKind::SandyLoam.soil()), feel)
        }
        "wet-sand" => cover(Cover::Sand, Moisture::Wet),
        "dry-sand" => cover(Cover::Sand, Moisture::Dry),
        "clay" => cover(Cover::Wetland, Moisture::Dry),
        "deep-mud" => cover(Cover::Wetland, Moisture::Wet),
        // The same mud as a layer.
        "mud" => {
            let (g, feel) = cover(Cover::Wetland, Moisture::Wet);
            let soil = g.soil.map(|s| s.with_depth(MUD_DEPTH));
            (Ground { soil, ..g }, feel)
        }
        _ => panic!("no material {key}"),
    }
}

/// Where `stand` puts the car (x, z) [m]: far from the lot and all that stands on it.
const AT: [f64; 2] = [5000.0, 5000.0];

/// Two grounds meeting at x = `x0`, level at height 0 but for the west one's `grade` (rise
/// over run, from the border on).
pub struct Split {
    pub west: Ground,
    pub east: Ground,
    pub x0: f64,
    pub grade: f64,
}

impl Split {
    /// One flat ground everywhere.
    pub fn flat(ground: Ground) -> Split {
        Split {
            west: ground,
            east: ground,
            x0: 0.0,
            grade: 0.0,
        }
    }
}

impl Terrain for Split {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.grade * (self.x0 - x).max(0.0)
    }
    fn mu_scale(&self, x: f64, _z: f64) -> f64 {
        self.ground_near(x, 0.0, 0.0).mu_scale
    }
    fn flat_region(&self, _x0: f64, _x1: f64, _z0: f64, _z1: f64) -> Option<f64> {
        (self.grade == 0.0).then_some(0.0)
    }
    fn ground_near(&self, x: f64, _z: f64, _y: f64) -> Ground {
        if x < self.x0 {
            self.west
        } else {
            self.east
        }
    }
}

/// Every wheel sounds and marks as on the first ground west of x `x0`, as on the second
/// east of it (`feel::FORCE`), until dropped.
pub struct Sounding;

impl Sounding {
    pub fn on(west: Feel, east: Feel, x0: f64) -> Sounding {
        crate::feel::FORCE.with(|c| c.set(Some((west, east, x0))));
        Sounding
    }
}

impl Drop for Sounding {
    fn drop(&mut self) {
        crate::feel::FORCE.with(|c| c.set(None));
    }
}

/// Put `sim`'s car facing west on flat gravel, the ground of `key` beginning `run_up`
/// metres ahead (behind it where negative) and rising by `grade`. (A car that starts
/// from rest on dry sand digs in: it needs to roll on to it.)
pub fn stand(sim: &mut Sim, key: &str, run_up: f64, grade: f64) -> Sounding {
    let ((west, feel), (east, gravel)) = (material(key), material("gravel"));
    let x0 = AT[0] - run_up;
    sim.terrain = Arc::new(Split {
        west,
        east,
        x0,
        grade,
    });
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.teleport(0, AT, std::f64::consts::PI);
    sim.ticks = 0;
    Sounding::on(feel, gravel, x0)
}

/// A driver on soft ground: west from `stand` at up to 8 m/s (feathering the throttle
/// against wheelspin) for 5 s, then 4 s weaving 3 m either side on the throttle (the
/// tyres slide), then the brakes hard, then held still.
pub struct SoftDriver {
    feather: f64,
    /// The z it drives along: the car's own as it settles.
    lane: f64,
}

impl SoftDriver {
    pub fn new() -> SoftDriver {
        SoftDriver {
            feather: 1.0,
            lane: AT[1],
        }
    }

    /// One tick's input (`sim.ticks` counted from the start of the drive).
    pub fn input(&mut self, sim: &mut Sim) -> RawInput {
        let (gear, speed) = (
            sim.cars[0].car.telemetry().gear,
            sim.cars[0].car.telemetry().speed,
        );
        if gear == 1 && speed > 6.0 {
            sim.cars[0].queue_shift(true);
        }
        let t = sim.cars[0].car.telemetry();
        let time = sim.ticks as f64 * DT;
        let p = sim.cars[0].car.params();
        let rim = (0..4)
            .map(|k| {
                let r = if k < 2 {
                    p.tyre_front.radius
                } else {
                    p.tyre_rear.radius
                };
                t.wheels[k].spin_speed * r
            })
            .fold(f64::MIN, f64::max);
        let v = t.speed.max(0.0);
        let cg = sim.cars[0].car.cg_position();
        if sim.ticks < 100 {
            self.feather = 1.0;
            self.lane = cg.z;
        }
        // The fastest rim at most 25 % (plus 0.3 m/s) ahead of the car.
        self.feather = (self.feather + (1.25 * v + 0.3 - rim) * 2.0 * DT).clamp(0.2, 1.0);
        let aim_z = if (5.0..9.0).contains(&time) {
            self.lane + 3.0 * (std::f64::consts::TAU * (time - 5.0) / 2.0).sin()
        } else {
            self.lane
        };
        let local = sim.cars[0]
            .car
            .chassis_pose()
            .inverse_transform_point(&m7_physics::nalgebra::Point3::new(cg.x - 12.0, 0.0, aim_z));
        let steer = (3.0 * local.z.atan2(local.x.max(0.1))).clamp(-1.0, 1.0);
        let (throttle, brake) = if time < 9.0 {
            let want = if time < 5.0 { 8.0 } else { 10.0 };
            (
                ((want - v) * 0.5 + 0.3).clamp(0.0, 1.0).min(self.feather),
                0.0,
            )
        } else {
            (0.0, 0.9)
        };
        RawInput {
            steer,
            throttle,
            brake,
            direct_pedals: true,
            ..Default::default()
        }
    }
}

/// A straight guard rail's line from `a` to `b` (x, z) in pieces of `piece` m, its base at
/// height `base`.
pub fn line(a: [f64; 2], b: [f64; 2], piece: f64, base: f64) -> Vec<[f64; 3]> {
    let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / piece).round().max(1.0) as usize;
    (0..=n)
        .map(|k| {
            let u = k as f64 / n as f64;
            [a[0] + u * (b[0] - a[0]), base, a[1] + u * (b[1] - a[1])]
        })
        .collect()
}

/// The one world of a scene with flat ground at height 0 (1.2 km each way) and guard rails
/// along `lines`: no baked scene, and nobody else's (its rails bend for its own sim only).
pub fn rails(lines: &[Vec<[f64; 3]>]) -> Arc<SceneTerrain> {
    const HALF: f64 = 1200.0;
    const CELL: f64 = 8.0;
    let n = (2.0 * HALF / CELL) as usize + 1;
    Arc::new(SceneTerrain::new(&Scene {
        name: "rails".into(),
        title: String::new(),
        attribution: vec![],
        notes: vec![],
        zone: 33,
        origin_utm: [0.0; 2],
        origin_latlon: [0.0; 2],
        start: [0.0; 3],
        sea_level: -100.0,
        drawing: 0,
        waters: vec![],
        water: Default::default(),
        grid: Grid::dense(-HALF, -HALF, CELL, n, n, vec![0.0; n * n]),
        cover: CoverGrid::dense(-HALF, -HALF, CELL, n, n, vec![Cover::Paved as u8; n * n]),
        roads: vec![],
        rails: lines.iter().map(|l| Line3 { pts: l.clone() }).collect(),
        barriers: vec![],
        railway: vec![],
        minor: vec![],
        trees: vec![],
        structures: vec![],
        patches: vec![],
        islands: vec![],
        paint: vec![],
        buildings: vec![],
        walls: vec![],
        props: vec![],
        scenery: vec![],
        bridge_groups: vec![],
        places: vec![],
        panorama: Default::default(),
        rough: RoughSpec {
            seed: 1,
            gd0: 0.0,
            patches_per_km: 0.0,
        },
        world: Default::default(),
    }))
}

/// The world's heights with the grip of the flat test ground everywhere (`Composite`'s 1.0;
/// the scenes' yards have 0.9), so that a crash into a rail compares with one into a
/// barrier on flat ground.
struct Grip(Arc<SceneTerrain>);

impl Terrain for Grip {
    fn height(&self, x: f64, z: f64) -> f64 {
        self.0.height(x, z)
    }
    fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
        1.0
    }
    fn height_near(&self, x: f64, z: f64, y: f64) -> f64 {
        self.0.height_near(x, z, y)
    }
}

/// Put `sim` in the world `t` (`rails`), with `obstacles` standing on it; the cars are to
/// be put on it (`Car::set_terrain`).
pub fn on_rails(sim: &mut Sim, t: &Arc<SceneTerrain>, obstacles: Vec<Obstacle>) {
    sim.layout = Layout {
        obstacles,
        world: Some(t.clone()),
        ..Default::default()
    };
    sim.terrain = Arc::new(Grip(t.clone()));
    sim.cones.clear();
}

/// The most a rail of the world `t` is bent [m].
pub fn max_dent(t: &SceneTerrain) -> f64 {
    t.world()
        .rails
        .iter()
        .flat_map(|l| (0..l.len()).map(move |k| l.dent(k).abs()))
        .fold(0.0, f64::max)
}
