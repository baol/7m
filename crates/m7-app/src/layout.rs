//! Parking-lot layout as plain data (no Bevy): obstacles for contact, cone start positions,
//! paint, islands, parked cars. World coordinates: X forward (east), Y up, Z right (south).
//! 2D positions below are `[x, z]` on the ground plane.
//!
//! Raised ground (island blocks, kerb strips, speed bumps, a loading platform) is data in
//! `ground`; `terrain()` builds the one height field shared by the physics, the cones and
//! the renderer.

use m7_physics::{BumpProfile, Composite, Edge, Feature};

/// Half extents of the lot (200 × 120 m).
pub const LOT_HALF_X: f64 = 100.0;
pub const LOT_HALF_Z: f64 = 60.0;

/// Bay geometry.
pub const BAY_WIDTH: f64 = 2.6;
pub const BAY_DEPTH: f64 = 5.0;

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// Vertical cylinder.
    Circle { c: [f64; 2], r: f64 },
    /// Axis-aligned box on the ground.
    Aabb { c: [f64; 2], half: [f64; 2] },
    /// Thick line (guard rail, barrier, wall, building side): points within `r` of the
    /// segment a-b, between the world heights `y[0]` and `y[1]` (a car piece outside that
    /// range passes over or under it; `UNBOUNDED` for any height).
    Segment {
        a: [f64; 2],
        b: [f64; 2],
        r: f64,
        y: [f64; 2],
    },
}

/// Height range of an obstacle that stands at every height.
pub const UNBOUNDED: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];

#[cfg(test)]
pub use m7_scene::one_world::RAIL_BEAM;
/// Height range of a concrete end barrier above its base [m] (some slack below the base
/// for a base height a little off the car's ground).
#[cfg(test)]
pub const BARRIER_Y: [f64; 2] = [-0.5, 1.3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleKind {
    Wall,
    Pole,
    /// Shrub on an island (solid, like a pole).
    Shrub,
    ParkedCar,
    /// A guard rail's face in the world (it bends, see `contact`); never an obstacle of a
    /// layout.
    Rail,
    /// Road scene: concrete barrier (New-Jersey profile, end barriers; rigid).
    Barrier,
}

/// What a piece of raised ground is (for drawing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundKind {
    /// Grass island with square concrete kerb faces.
    Island,
    /// Mountable (dropped) kerb ramp up onto an island.
    DroppedKerb,
    /// Low red/white chamfered kerb strip.
    KerbStrip,
    /// Speed bump (yellow/black).
    SpeedBump,
    /// Loading platform and its access ramp.
    Platform,
    PlatformRamp,
}

#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub kind: GroundKind,
    pub feature: Feature,
}

/// Square kerb face: full height over 12 mm.
pub const SQUARE: Edge = Edge::Square { width: 0.012 };
/// Long-island and small-island kerb heights [m].
pub const ISLAND_H: f64 = 0.10;
pub const SMALL_ISLAND_H: f64 = 0.12;

#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub shape: Shape,
    pub kind: ObstacleKind,
}

/// A vehicle parked nose-in in a bay of the lot: one of the real-road scenes' parked
/// vehicles (`vehicles`), standing on its collider's box.
#[derive(Clone, Copy, Debug)]
pub struct ParkedCar {
    /// The bay's spot as first laid out: the collider's centre moved across the bay by up
    /// to 0.15 m (where the self-test aims and looks for free bays; kept so its lines stay
    /// as recorded).
    pub c: [f64; 2],
    /// Heading of the parked car's nose, radians about Y (0 = +X).
    pub yaw: f64,
    pub kind: crate::vehicles::VehicleKind,
    /// Palette colour (`vehicles::PALETTE`).
    pub colour: usize,
    /// Where the vehicle's footprint centre stands: its tail on the aisle end of the
    /// collider's box (`PARKED_HALF`), so the end a car can reach from the aisle is where
    /// the box's is (`lot_vehicle`).
    pub at: [f64; 2],
}

/// Half extents of a parked car's collider in the lot (across the bay, along it) [m]:
/// the box the stand-in car had, kept so the obstacles (and the self-test and replays
/// that drive into them) do not change. The kinds parked here fit it (`lot_vehicle`).
pub const PARKED_HALF: [f64; 2] = [0.92, 2.12];

/// The vehicle kinds parked in the lot and their shares: the real-road scenes' parked
/// kinds whose footprint fits the collider box (`PARKED_HALF`, 1.84 x 4.24 m): the van
/// (1.72 x 4.28 m) and the saloon (1.70 x 4.27 m) flush with the box's aisle end and 3
/// to 4 cm past its far end, the sports saloon (1.59 x 3.86 m) flush at the aisle end and
/// 0.38 m short of the far end; the far end lies against the kerb or wall (0.24 m and
/// more away from the longest body), where nothing can drive. The
/// hatchback and the city car are left out: 0.85 m and more short of the box. The box's
/// sides stand 6 to 12 cm beyond the bodies (the mirrors). Shares as the scenes' parked
/// mix of these three kinds: the outcome stated at `parking::KIND_TRY` (of all parked
/// vehicles 20 % saloons, 15 % vans, 10 % sports saloons), scaled to sum to one.
pub const LOT_KINDS: [(crate::vehicles::VehicleKind, f64); 3] = [
    (crate::vehicles::VehicleKind::Saloon, 0.45),
    (crate::vehicles::VehicleKind::Van, 0.33),
    (crate::vehicles::VehicleKind::SportSaloon, 0.22),
];

/// The kind and colour of the `n`-th parked car of the lot, from its own hash (the lot's
/// random sequence is left as it was): the van in the classic colours, the others in any.
pub fn lot_vehicle(n: usize) -> (crate::vehicles::VehicleKind, usize) {
    use crate::vehicles::{VehicleKind, CLASSIC_COLOURS, PALETTE};
    let u = crate::road_view::hash(n as i64, 0x107) as f64;
    let mut acc = 0.0;
    let kind = LOT_KINDS
        .iter()
        .find(|(_, share)| {
            acc += share;
            u < acc
        })
        .map_or(VehicleKind::Saloon, |k| k.0);
    let colours = if kind == VehicleKind::Van {
        CLASSIC_COLOURS
    } else {
        PALETTE.len()
    };
    let v = crate::road_view::hash(n as i64, 0x2c1);
    (kind, ((v * colours as f32) as usize).min(colours - 1))
}

#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub c: [f64; 2],
    /// Direction the arrow points, radians about Y (0 = +X).
    pub yaw: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub obstacles: Vec<Obstacle>,
    /// Painted line segments (start, end), drawn 0.12 m wide.
    pub lines: Vec<([f64; 2], [f64; 2])>,
    pub arrows: Vec<Arrow>,
    /// Kerbed islands (centre, half extents, height).
    pub islands: Vec<([f64; 2], [f64; 2], f64)>,
    /// Raised ground features (islands included).
    pub ground: Vec<Ground>,
    /// Light poles (position, base radius, standing on an island).
    pub poles: Vec<([f64; 2], f64, bool)>,
    /// Shrubs on the islands (position).
    pub shrubs: Vec<[f64; 2]>,
    pub parked: Vec<ParkedCar>,
    pub cones: Vec<[f64; 2]>,
    /// Slalom cone positions are the first `slalom_cones` entries of `cones`.
    pub slalom_cones: usize,
    /// The lot's own cones are the first `lot_cones` entries of `cones` (the yard's
    /// follow; the circuit has none).
    pub lot_cones: usize,
    pub circle_centre: [f64; 2],
    pub circle_radius: f64,
    pub spawn: ([f64; 2], f64),
    /// Named start points for `--at NAME` (name, position (x, z) [m], yaw [rad] as `spawn`'s,
    /// not `--at X,Z,YAW`'s degrees): the scene's own list, which `--help` and `--at`'s
    /// error message show. In the lot: the Scrub Loop's; a road
    /// scene's places are its own (`Sim::place_at`), and `sim::start_names` lists the lot's only.
    pub starts: Vec<(String, [f64; 2], f64)>,
    /// Wall thickness and height (for drawing).
    pub wall_thickness: f64,
    /// The one world whose standing faces the body meets (a road scene's; `contact`).
    pub world: Option<std::sync::Arc<m7_scene::SceneTerrain>>,
}

/// The lot's rows of bays: (z of the bay mouth, z of the bay back, x range).
pub fn bay_rows() -> Vec<(f64, f64, f64, f64)> {
    let hz = LOT_HALF_Z;
    let mut rows: Vec<(f64, f64, f64, f64)> = Vec::new();
    for s in [-1.0, 1.0] {
        // Along the wall.
        rows.push((s * (hz - 0.3 - BAY_DEPTH), s * (hz - 0.3), -91.0, 91.0));
        // Either side of the long island.
        rows.push((s * 41.5, s * 36.5, -68.9, 68.9));
        rows.push((s * 28.5, s * 33.5, -68.9, 68.9));
    }
    rows
}

impl Layout {
    pub fn parking_lot() -> Layout {
        let mut l = Layout {
            wall_thickness: 0.6,
            ..Default::default()
        };
        let (hx, hz, t) = (LOT_HALF_X, LOT_HALF_Z, l.wall_thickness);

        // Perimeter walls (low concrete).
        for (c, half) in [
            ([0.0, hz + t / 2.0], [hx + t, t / 2.0]),
            ([0.0, -hz - t / 2.0], [hx + t, t / 2.0]),
            ([hx + t / 2.0, 0.0], [t / 2.0, hz + t]),
            ([-hx - t / 2.0, 0.0], [t / 2.0, hz + t]),
        ] {
            l.obstacles.push(Obstacle {
                shape: Shape::Aabb { c, half },
                kind: ObstacleKind::Wall,
            });
        }

        // Deterministic pseudo-random sequence for parked cars.
        let mut seed: u64 = 0x5EED_CA7E;
        let mut rnd = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64) / ((1u64 << 31) as f64)
        };

        for (mouth, back, x0, x1) in bay_rows() {
            let n = ((x1 - x0) / BAY_WIDTH).round() as usize;
            for k in 0..=n {
                let x = x0 + k as f64 * BAY_WIDTH;
                l.lines.push(([x, mouth], [x, back]));
            }
            // Back line only where there is no island or wall.
            // Parked cars in some bays.
            for k in 0..n {
                if rnd() < 0.16 {
                    let x = x0 + (k as f64 + 0.5) * BAY_WIDTH;
                    let dir = (back - mouth).signum();
                    let zc = mouth + dir * (BAY_DEPTH / 2.0 + 0.1);
                    // Nose into the bay.
                    let yaw = if dir > 0.0 {
                        -std::f64::consts::FRAC_PI_2
                    } else {
                        std::f64::consts::FRAC_PI_2
                    };
                    // (The stand-in's colour draw, kept so the sequence after it does
                    // not change; the kind and colour come from `lot_vehicle`.)
                    let _ = rnd();
                    let (kind, colour) = lot_vehicle(l.parked.len());
                    let len = crate::vehicles::spec(kind).length as f64;
                    let tail = zc - dir * PARKED_HALF[1];
                    l.parked.push(ParkedCar {
                        c: [x + (rnd() - 0.5) * 0.3, zc],
                        yaw,
                        kind,
                        colour,
                        at: [x, tail + dir * 0.5 * len],
                    });
                    l.obstacles.push(Obstacle {
                        shape: Shape::Aabb {
                            c: [x, zc],
                            half: PARKED_HALF,
                        },
                        kind: ObstacleKind::ParkedCar,
                    });
                }
            }
        }

        // Long kerbed islands between the back-to-back bay rows (raised 100 mm, square
        // kerbs), with light poles and shrubs on top, and a dropped kerb at one end each.
        for s in [-1.0, 1.0] {
            let c = [0.0, s * 35.0];
            let half = [70.0, 1.5];
            l.add_island(c, half, ISLAND_H);
            for k in 0..7 {
                l.add_pole([-60.0 + 20.0 * k as f64, c[1]], true);
            }
            for k in 0..6 {
                let p = [-50.0 + 20.0 * k as f64, c[1]];
                l.shrubs.push(p);
                l.obstacles.push(Obstacle {
                    shape: Shape::Circle { c: p, r: 0.45 },
                    kind: ObstacleKind::Shrub,
                });
            }
            // Dropped kerb (0.25 m chamfer ramp, 2.4 m wide): east end of the north island,
            // west end of the south island.
            let (x_end, yaw) = if s > 0.0 {
                (70.0 + 0.105, std::f64::consts::PI)
            } else {
                (-70.0 - 0.105, 0.0)
            };
            l.ground.push(Ground {
                kind: GroundKind::DroppedKerb,
                feature: Feature::Ramp {
                    x: x_end,
                    z: c[1],
                    half_x: 0.155,
                    half_z: 1.2,
                    yaw,
                    height: ISLAND_H,
                },
            });
            // Small square islands (120 mm) at the ends of the central area.
            for x in [-88.0, 88.0] {
                let c = [x, s * 18.0];
                l.add_island(c, [3.0, 3.0], SMALL_ISLAND_H);
                l.add_pole(c, true);
            }
        }

        // Low red/white kerb strips (45 mm, 60 mm chamfers) either side of the open area.
        for s in [-1.0, 1.0] {
            l.ground.push(Ground {
                kind: GroundKind::KerbStrip,
                feature: Feature::Block {
                    x: 21.0,
                    z: s * 10.5,
                    half_x: 7.0,
                    half_z: 0.45,
                    yaw: 0.0,
                    height: 0.045,
                    edge: Edge::Chamfer { width: 0.06 },
                },
            });
        }
        // Speed bumps across the lanes (sine, 60 mm, 0.9 m long, full lane width).
        for (x, zc, hz) in [(-20.0, 48.2, 6.2), (20.0, -48.2, 6.2), (-45.0, -20.3, 8.0)] {
            l.ground.push(Ground {
                kind: GroundKind::SpeedBump,
                feature: Feature::Bump {
                    x,
                    z: zc,
                    half_x: 0.45,
                    half_z: hz,
                    yaw: 0.0,
                    height: 0.06,
                    profile: BumpProfile::Sine,
                    side: 0.3,
                },
            });
        }
        // Loading platform (150 mm, square sides) with a 3 m ramp up its west side.
        l.ground.push(Ground {
            kind: GroundKind::Platform,
            feature: Feature::Block {
                x: 17.0,
                z: -6.0,
                half_x: 5.0,
                half_z: 3.0,
                yaw: 0.0,
                height: 0.15,
                edge: SQUARE,
            },
        });
        l.ground.push(Ground {
            kind: GroundKind::PlatformRamp,
            feature: Feature::Ramp {
                x: 10.52,
                z: -6.0,
                half_x: 1.5,
                half_z: 3.0,
                yaw: 0.0,
                height: 0.15,
            },
        });
        // Free-standing poles (on a concrete bollard base) in the open area.
        for x in [-30.0, 30.0, 75.0] {
            for s in [-1.0, 1.0] {
                l.add_pole([x, s * 20.0], false);
            }
        }

        // Lane arrows (one-way loop around the lot).
        for k in 0..6 {
            let x = -75.0 + 30.0 * k as f64;
            l.arrows.push(Arrow {
                c: [x, 48.0],
                yaw: std::f64::consts::PI,
            });
            l.arrows.push(Arrow {
                c: [x, -48.0],
                yaw: 0.0,
            });
        }
        for k in 0..4 {
            let x = -60.0 + 40.0 * k as f64;
            l.arrows.push(Arrow {
                c: [x, 26.0],
                yaw: 0.0,
            });
            l.arrows.push(Arrow {
                c: [x, -26.0],
                yaw: std::f64::consts::PI,
            });
        }

        // Central area markings: start box and a dashed centre line.
        l.lines.push(([-84.0, -3.0], [-84.0, 3.0]));
        l.lines.push(([-76.0, -3.0], [-76.0, 3.0]));
        l.lines.push(([-84.0, -3.0], [-76.0, -3.0]));
        l.lines.push(([-84.0, 3.0], [-76.0, 3.0]));

        // Cone slalom along the centre line.
        for k in 0..7 {
            l.cones.push([-55.0 + 10.0 * k as f64, 0.0]);
        }
        l.slalom_cones = l.cones.len();
        // Cone circle for donuts.
        l.circle_centre = [50.0, 0.0];
        l.circle_radius = 10.0;
        for k in 0..16 {
            let a = k as f64 / 16.0 * std::f64::consts::TAU;
            l.cones.push([
                l.circle_centre[0] + l.circle_radius * a.cos(),
                l.circle_centre[1] + l.circle_radius * a.sin(),
            ]);
        }

        l.spawn = ([-80.0, 0.0], 0.0);
        // The challenges' cones after the lot's: their courses' own, in the table's order
        // (`challenges`; `courses::courses` gives each its offset in this list).
        l.lot_cones = l.cones.len();
        for course in crate::courses::courses(l.lot_cones) {
            l.cones.extend(course.cones.iter().copied());
        }
        // The named start points (`--at`): each challenge's in the table's order
        // (`challenges`): the Scrub Loop's (`circuit`, `circuit-climb`, ...).
        for (_, ch) in crate::challenges::Place::lot() {
            l.starts.extend((ch.starts)());
        }
        l
    }

    fn add_island(&mut self, c: [f64; 2], half: [f64; 2], h: f64) {
        self.islands.push((c, half, h));
        self.ground.push(Ground {
            kind: GroundKind::Island,
            feature: Feature::Block {
                x: c[0],
                z: c[1],
                half_x: half[0],
                half_z: half[1],
                yaw: 0.0,
                height: h,
                edge: SQUARE,
            },
        });
    }

    fn add_pole(&mut self, c: [f64; 2], on_island: bool) {
        self.poles.push((c, 0.25, on_island));
        self.obstacles.push(Obstacle {
            shape: Shape::Circle { c, r: 0.25 },
            kind: ObstacleKind::Pole,
        });
    }

    /// The road surface: flat asphalt at Y = 0 plus every raised feature.
    pub fn terrain(&self) -> Composite {
        let f: Vec<Feature> = self.ground.iter().map(|g| g.feature).collect();
        Composite::new(0.0, &f)
    }

    /// The game's layout of a loaded road scene: the world (`m7_scene::one_world`), and on
    /// the coast road its start in the timed run's start box.
    pub fn road_scene(road: &crate::scene::RoadScene) -> Layout {
        let mut l = Layout::default();
        l.world = Some(road.terrain.clone());
        l.spawn = ([road.scene.start[0], road.scene.start[1]], road.scene.start[2]);
        if let Some(r) = crate::road_course::for_scene(road) {
            let (p, yaw, _) = crate::road_course::home(&road.terrain, &r);
            l.spawn = (p, yaw);
        }
        l
    }

    /// True if the ground point is inside the lot walls.
    pub fn inside(&self, p: [f64; 2]) -> bool {
        p[0].abs() < LOT_HALF_X && p[1].abs() < LOT_HALF_Z
    }
}

/// The bounds (x0, x1, z0, z1) of the place a ground spot is in: the Scrub Loop's when
/// inside it, else the lot's (between its walls' inner faces).
pub fn place_bounds(at: [f64; 2]) -> [f64; 4] {
    let inside = |b: [f64; 4]| at[0] >= b[0] && at[0] <= b[1] && at[1] >= b[2] && at[1] <= b[3];
    if inside(crate::circuit::BOUNDS) {
        crate::circuit::BOUNDS
    } else {
        [-LOT_HALF_X, LOT_HALF_X, -LOT_HALF_Z, LOT_HALF_Z]
    }
}

