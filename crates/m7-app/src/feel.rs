//! What the ground under each tyre is, for the tyre sound (`audio`) and the marks the
//! tyres leave (`effects`). Look and sound only: nothing here feeds the physics.
//!
//! A wheel's ground comes from a pure query of the world at the contact point the physics
//! reported for the wheel in its last step (`WheelTelemetry::contact`): on a road scene the
//! scene's own surface classification (`SceneTerrain::surface_at`), and its wetness; in the lot the
//! lot's asphalt. The physics state is read, never written, and the
//! queries allocate nothing.
//!
//! A wheel crossing from one ground to another does not switch its sound at once: each
//! wheel keeps a mix of weights over the kinds (`Mix`), eased towards the ground under it
//! with a time constant of `CROSSFADE_S`. The weights stay a convex combination (each in
//! 0..1, summing to 1).

use m7_scene::{Cover, Surface};

/// The kinds of ground a tyre can tell apart by ear and by the mark it leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feel {
    /// Asphalt, concrete, paint, setts, pavements, paved yards: the tyre's own rubber on a
    /// hard, fine surface (a smooth rolling roar, the squeal, black rubber marks).
    Rubber,
    /// Bare rock: hard and rough (a rough roar and a drumming, half the squeal, faint
    /// scuffs).
    Rock,
    /// Railway ballast: loose coarse stone (a loud coarse roar and clicks, faint scuffs).
    Ballast,
    /// Gravel, shingle and the road's verges (a louder roar,
    /// a dense crunch of stones, stones thrown; lines of pushed-aside stones).
    Gravel,
    /// Grass and grassed loam (a soft low rumble, flattened
    /// grass).
    Grass,
    /// Earth under scrub, woods and orchards (a dull rumble, clods, a brown print).
    Earth,
    /// Clay (a dull rumble, clods and a sticky suck, a dark print).
    Clay,
    /// Dry sand (a low rumble, a rush of thrown sand, a pale disturbed line).
    Sand,
    /// Wet sand (lower and softer, a dark wet print).
    WetSand,
    /// Mud (sucks and slaps, a dark wet rut).
    Mud,
}

pub const FEELS: usize = 10;

impl Feel {
    pub const ALL: [Feel; FEELS] = [
        Feel::Rubber,
        Feel::Rock,
        Feel::Ballast,
        Feel::Gravel,
        Feel::Grass,
        Feel::Earth,
        Feel::Clay,
        Feel::Sand,
        Feel::WetSand,
        Feel::Mud,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The share of the tyre's own rubber noise (squeal, scrub, wheelspin howl) on this
    /// ground: all of it on asphalt and concrete, half on bare rock (rough stone breaks
    /// the stick-slip up; a choice), none on loose or soft ground, where the surface
    /// gives way before the rubber can stick and slip.
    pub fn rubber(self) -> f32 {
        match self {
            Feel::Rubber => 1.0,
            Feel::Rock => 0.5,
            _ => 0.0,
        }
    }
}

/// A road scene's surface, wet or dry, as a `Feel`.
pub fn of_surface(s: Surface, wet: bool) -> Feel {
    match s {
        Surface::Asphalt
        | Surface::Paint
        | Surface::Island
        | Surface::Stone
        | Surface::Pavement
        | Surface::Ground(Cover::Paved) => Feel::Rubber,
        // The verge: the road's packed gravel and earth shoulder.
        Surface::Verge => Feel::Gravel,
        Surface::Ground(c) => match c {
            // (A car in the sea is on the beach's wet edge as far as the ear can tell.)
            Cover::Sea => Feel::WetSand,
            Cover::Sand => {
                if wet {
                    Feel::WetSand
                } else {
                    Feel::Sand
                }
            }
            Cover::Grass => Feel::Grass,
            Cover::Scrub | Cover::Trees | Cover::Orchard => Feel::Earth,
            Cover::Rock => Feel::Rock,
            Cover::Paved => Feel::Rubber,
            Cover::Ballast => Feel::Ballast,
            Cover::Wetland => {
                if wet {
                    Feel::Mud
                } else {
                    Feel::Clay
                }
            }
            Cover::Gravel => Feel::Gravel,
        },
    }
}

/// The ground at world (x, z) for a point at height `y` (a tyre's contact point).
pub fn at(sim: &crate::sim::Sim, x: f64, z: f64, y: f64) -> Feel {
    if !(x.is_finite() && z.is_finite()) {
        return Feel::Rubber;
    }
    #[cfg(test)]
    if let Some((a, b, x0)) = FORCE.with(|c| c.get()) {
        return if x < x0 { a } else { b };
    }
    match &sim.road {
        Some(road) => {
            let t = &road.terrain;
            let y = if y.is_finite() { y } else { f64::INFINITY };
            of_surface(
                t.surface_at(x, z, y),
                t.moisture() == m7_physics::Moisture::Wet,
            )
        }
        // (The lot: asphalt.)
        None => Feel::Rubber,
    }
}

#[cfg(test)]
thread_local! {
    /// Tests (the sound lab): every wheel on the first ground west of the world x given,
    /// on the second east of it, wherever it is.
    pub static FORCE: std::cell::Cell<Option<(Feel, Feel, f64)>> =
        const { std::cell::Cell::new(None) };
}

/// Time constant of a wheel's crossfade from one ground to the next [s] (a choice: long
/// enough that a wheel running along a border does not flutter, short enough that the
/// change follows the wheel; a tyre's contact patch, 10-20 cm long, crosses a border in
/// about 10-60 ms at 10-60 km/h).
pub const CROSSFADE_S: f32 = 0.06;

/// One wheel's weights over the kinds of ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub w: [f32; FEELS],
}

impl Mix {
    /// All of one kind.
    pub fn pure(f: Feel) -> Mix {
        let mut w = [0.0; FEELS];
        w[f.index()] = 1.0;
        Mix { w }
    }

    /// Ease towards `f` over `dt` [s]. A convex step: the weights stay in 0..1 and sum to
    /// 1 (up to rounding, renormalised).
    pub fn step(&mut self, f: Feel, dt: f32) {
        let k = if dt.is_finite() && dt > 0.0 {
            1.0 - (-dt / CROSSFADE_S).exp()
        } else {
            0.0
        };
        let mut sum = 0.0;
        for (i, w) in self.w.iter_mut().enumerate() {
            let target = if i == f.index() { 1.0 } else { 0.0 };
            *w += (target - *w) * k;
            *w = w.clamp(0.0, 1.0);
            sum += *w;
        }
        if sum > 0.0 {
            for w in &mut self.w {
                *w /= sum;
            }
        } else {
            *self = Mix::pure(f);
        }
    }

    /// The share of the rubber's own noise (`Feel::rubber`, weighted).
    pub fn rubber(&self) -> f32 {
        Feel::ALL
            .iter()
            .zip(&self.w)
            .map(|(f, w)| f.rubber() * w)
            .sum::<f32>()
            .clamp(0.0, 1.0)
    }
}

impl Default for Mix {
    fn default() -> Self {
        Mix::pure(Feel::Rubber)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    /// Each material's feel, and a car standing on it: all four wheels have it (the test
    /// ground says it, `FORCE`; the query of a scene is `at_on_a_road_scene`'s), and the
    /// firm ones carry the car.
    #[test]
    fn each_material_has_its_feel() {
        let mut sim = Sim::new();
        for (key, grade, want) in [
            ("asphalt", 0.0, Feel::Rubber),
            ("gravel", 0.0, Feel::Gravel),
            ("loam", 0.0, Feel::Grass),
            ("wet-sand", 0.0, Feel::WetSand),
            ("dry-sand", 0.0, Feel::Sand),
            ("clay", 0.0, Feel::Clay),
            ("mud", 0.0, Feel::Mud),
            ("deep-mud", 0.0, Feel::Mud),
            ("asphalt", 0.2, Feel::Rubber),
            ("dry-sand", 0.2, Feel::Sand),
        ] {
            let _sounding = crate::test_ground::stand(&mut sim, key, -12.0, grade);
            // (On the brakes: the grades.)
            let hold = crate::shaping::RawInput {
                brake: 1.0,
                direct_pedals: true,
                ..Default::default()
            };
            for _ in 0..1500 {
                sim.tick(&hold);
            }
            let t = sim.cars[0].car.telemetry();
            for (i, w) in t.wheels.iter().enumerate() {
                let f = at(&sim, w.contact.x, w.contact.z, w.contact.y);
                assert_eq!(f, want, "{key}: wheel {i} at {:?}", w.contact);
                if crate::test_ground::material(key).0.soil.is_none() {
                    assert!(w.fz > 500.0, "{key}: wheel {i} carries {} N", w.fz);
                }
            }
        }
        // The lot's asphalt, and a place that is none.
        assert_eq!(at(&sim, -50.0, 0.0, 0.0), Feel::Rubber);
        assert_eq!(at(&sim, f64::NAN, 0.0, 0.0), Feel::Rubber);
    }

    /// The query of a road scene: rubber on the carriageway, gravel on its verge, along the
    /// coast road wherever it lies on open ground.
    #[test]
    fn at_on_a_road_scene() {
        let mut sim = Sim::new();
        if sim.set_scene(crate::scene::SceneId::TusaCefalu).is_err() {
            eprintln!("*** SKIPPED: tusa-cefalu not found, nothing checked ***");
            return;
        }
        let t = sim.road.as_ref().unwrap().terrain.clone();
        let (mut road, mut verge, mut n) = (0, 0, 0);
        for a in t.samples(0).iter().step_by(400).filter(|a| t.structure_at(0, a.s).is_none()) {
            let feel = |d: f64| {
                let p = t.road_xy(0, a.s, d);
                at(&sim, p[0], p[1], t.design_y(0, a.s, d))
            };
            n += 1;
            road += (feel(0.0) == Feel::Rubber) as usize;
            verge += (feel(a.hw[1] + 0.5 * a.verge) == Feel::Gravel) as usize;
        }
        // (at a junction another road's asphalt lies where the verge would)
        assert!(n > 20 && road == n && verge * 2 > n, "{n} places: rubber on {road}, gravel beside {verge}");
    }

    #[test]
    fn scene_surfaces() {
        assert_eq!(of_surface(Surface::Asphalt, false), Feel::Rubber);
        assert_eq!(of_surface(Surface::Paint, true), Feel::Rubber);
        assert_eq!(of_surface(Surface::Verge, false), Feel::Gravel);
        assert_eq!(of_surface(Surface::Ground(Cover::Sand), false), Feel::Sand);
        assert_eq!(
            of_surface(Surface::Ground(Cover::Sand), true),
            Feel::WetSand
        );
        assert_eq!(
            of_surface(Surface::Ground(Cover::Grass), false),
            Feel::Grass
        );
        assert_eq!(
            of_surface(Surface::Ground(Cover::Wetland), false),
            Feel::Clay
        );
        assert_eq!(of_surface(Surface::Ground(Cover::Wetland), true), Feel::Mud);
        assert_eq!(of_surface(Surface::Ground(Cover::Rock), false), Feel::Rock);
        assert_eq!(
            of_surface(Surface::Ground(Cover::Ballast), false),
            Feel::Ballast
        );
        assert_eq!(
            of_surface(Surface::Ground(Cover::Orchard), false),
            Feel::Earth
        );
    }

    /// A crossfade: the weights move smoothly and monotonically from one kind to the
    /// next, stay in 0..1 and sum to 1, and arrive in a few time constants.
    #[test]
    fn crossfade_is_smooth_and_bounded() {
        let mut m = Mix::pure(Feel::Rubber);
        assert_eq!(m.rubber(), 1.0);
        let dt = 1.0 / 60.0;
        let mut last = (1.0f32, 0.0f32);
        for k in 0..60 {
            m.step(Feel::Sand, dt);
            let (r, s) = (m.w[Feel::Rubber.index()], m.w[Feel::Sand.index()]);
            let sum: f32 = m.w.iter().sum();
            assert!((sum - 1.0).abs() < 1e-5, "{k}: sum {sum}");
            assert!(m.w.iter().all(|w| (0.0..=1.0).contains(w)));
            assert!(r <= last.0 && s >= last.1, "{k}: not monotonic");
            // No jump: one frame moves at most dt / CROSSFADE_S of the way.
            assert!(
                s - last.1 <= dt / CROSSFADE_S + 1e-6,
                "{k}: step {}",
                s - last.1
            );
            last = (r, s);
            if k == 3 {
                // After 4 frames (67 ms, about one time constant) part way.
                assert!(s > 0.5 && s < 0.8, "{s}");
            }
        }
        assert!(last.1 > 0.999, "{}", last.1);
        assert!(m.rubber() < 1e-3);
        // Rock keeps half the rubber; garbage time steps change nothing.
        let mut m = Mix::pure(Feel::Rock);
        assert_eq!(m.rubber(), 0.5);
        let before = m;
        m.step(Feel::Mud, f32::NAN);
        m.step(Feel::Mud, -1.0);
        assert_eq!(m, before);
        // Back and forth across a border every frame: bounded, never a jump.
        let mut m = Mix::pure(Feel::Gravel);
        for k in 0..600 {
            let f = if k % 2 == 0 {
                Feel::Grass
            } else {
                Feel::Gravel
            };
            let prev = m;
            m.step(f, dt);
            for (a, b) in prev.w.iter().zip(&m.w) {
                assert!((a - b).abs() <= dt / CROSSFADE_S + 1e-6);
            }
            assert!((m.w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
    }
}
