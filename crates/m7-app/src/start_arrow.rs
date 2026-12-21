//! The way to the challenges: while no run is under way, a small gold arrow at the
//! screen's edge points to a challenge's start that is out of view (behind, to a side,
//! beyond the screen), with its name and its distance; one in view but far off has a
//! small gold pin over its flag instead. Both fade once the start is in view and near
//! (its flag then plainly seen), and while a run is under way. Drawn in egui on the run
//! HUD's background layer (the same font, panel and gold), so it shows on the touch
//! layer and in the browser as on the PC; it takes no input.
//!
//! The starts are the world's `world::StartSpot`s (one a start marker drawn: the lot's
//! challenges, the coast road's run on its scene).

use crate::challenges::Place;
use crate::run_hud::{lay, GOLD, PANEL, SMALL, TEXT};
use crate::world::StartSpot;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use egui::{pos2, vec2, Pos2, Rect, Vec2 as EVec2};

pub struct StartArrowPlugin;

impl Plugin for StartArrowPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            start_arrow_ui.after(crate::run_hud::run_hud_ui),
        );
    }
}

/// The most starts pointed to at once, the nearest first. Design choice: two, so on the
/// lot both its challenges are found from anywhere on it, without a fan of arrows where
/// more starts lie about.
pub const MAX_SHOWN: usize = 2;
/// A start farther than this from the car gets no arrow [m]. Design choice (the brief's
/// figure): about two minutes' drive on the coast road; beyond it the arrow would only
/// point across the scene.
pub const FAR_M: f64 = 2000.0;
/// A start in view and nearer than this gets no arrow or pin [m]: its flag is then
/// plainly seen. Basis: the 9 m pole (`world::POLE_H`) at 60 m stands over 8 degrees
/// high, about a sixth of the chase camera's view; a design choice.
pub const NEAR_M: f64 = 60.0;
/// ... and it fades in over this much farther [m] (a design choice: about two seconds'
/// driving at town speed, so it does not blink at the threshold).
pub const NEAR_BAND_M: f64 = 40.0;
/// Within this of a start's middle the car is at it [m]: nothing points there, in view
/// or not. Basis: the 6 m start box's corner is 4.2 m out, and a car beside it a few
/// metres more.
pub const HERE_M: f64 = 15.0;
/// How quickly an arrow comes and goes [s from nothing to full] (a design choice: as
/// the start markers' own 0.4 s, a little quicker).
const FADE_S: f32 = 0.3;
/// The arrow's frame inside the screen [pt and parts of the height]: its sides this far
/// in (as the run HUD's lap list), its top under the minimap (a quarter of the height
/// under the top line) and its bottom over the dials' panel (both shares of the screen's height, set by eye on the 1600x900
/// pictures and the iPad's layout).
const EDGE: f32 = 36.0;
const FRAME_TOP: f32 = 0.36;
const FRAME_BOTTOM: f32 = 0.7;
/// The arrow's length and its width at the back [pt] (a design choice: as big as the
/// HUD's 16 pt text, so it is seen in the corner of the eye).
const ARROW_LEN: f32 = 18.0;
const ARROW_W: f32 = 16.0;

/// A start to point to: its place and its distance from the car [m].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub place: Place,
    pub dist: f64,
}

/// The starts to point to from the car at `car` (world x, z), nearest first: at most
/// `MAX_SHOWN`, none farther than `FAR_M`, none the car is at (`HERE_M`), none while a
/// run is under way (`running`).
pub fn targets(spots: &[StartSpot], car: [f64; 2], running: bool) -> Vec<Target> {
    if running {
        return Vec::new();
    }
    let mut v: Vec<Target> = spots
        .iter()
        .map(|s| Target {
            place: s.place,
            dist: (s.at[0] - car[0]).hypot(s.at[2] - car[1]),
        })
        .filter(|t| t.dist > HERE_M && t.dist <= FAR_M)
        .collect();
    v.sort_by(|a, b| a.dist.total_cmp(&b.dist));
    v.truncate(MAX_SHOWN);
    v
}

/// How strongly a start `dist` metres off is pointed to (0..1): in full while out of
/// view, and in view fading out from `NEAR_M + NEAR_BAND_M` to nothing at `NEAR_M`.
pub fn strength(dist: f64, in_view: bool) -> f32 {
    if !in_view {
        return 1.0;
    }
    ((dist - NEAR_M) / NEAR_BAND_M).clamp(0.0, 1.0) as f32
}

/// The words beside the arrow: the place's name and the distance, in tens of metres
/// under a kilometre, in tenths of a kilometre from there ("SCRUB LOOP 340 m",
/// "LAMPARE - CEFALÙ 1.2 km").
pub fn words(place: Place, dist: f64) -> String {
    let d = if dist < 995.0 {
        format!("{} m", ((dist / 10.0).round() * 10.0) as i64)
    } else {
        format!("{:.1} km", dist / 1000.0)
    };
    format!("{} {d}", place.label())
}

/// Where on `frame`'s edge a ray from its centre going `dir` (screen points, y down)
/// meets it.
pub fn on_edge(frame: Rect, dir: EVec2) -> Pos2 {
    let c = frame.center();
    let half = frame.size() / 2.0;
    let d = if dir.length_sq() < 1e-12 {
        vec2(0.0, 1.0)
    } else {
        dir.normalized()
    };
    // (The nearer of the side and the top or bottom the ray reaches.)
    let tx = if d.x.abs() > 1e-6 {
        half.x / d.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if d.y.abs() > 1e-6 {
        half.y / d.y.abs()
    } else {
        f32::INFINITY
    };
    c + d * tx.min(ty)
}

/// Where a start shows on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    /// In view, at this point (screen points).
    In(Pos2),
    /// Ahead but off the screen, this way from its middle (y down).
    Out(EVec2),
    /// Behind the camera, on this side (1 right, -1 left).
    Behind(f32),
}

/// Where a start at `at` (render space) shows on `screen` from the camera.
fn seen(cam: &Camera, cam_at: &GlobalTransform, at: Vec3, screen: Rect) -> Option<Seen> {
    let view = cam.logical_viewport_rect()?;
    // (Bevy's logical pixels to egui's points: the same unless egui is scaled.)
    let k = screen.width() / view.width().max(1.0);
    let local = cam_at.affine().inverse().transform_point3(at);
    if local.z >= 0.0 {
        return Some(Seen::Behind(if local.x >= 0.0 { 1.0 } else { -1.0 }));
    }
    let p = cam.world_to_viewport(cam_at, at).ok()?;
    let p = pos2(
        screen.left() + (p.x - view.min.x) * k,
        screen.top() + (p.y - view.min.y) * k,
    );
    Some(if screen.shrink(4.0).contains(p) {
        Seen::In(p)
    } else {
        Seen::Out(p - screen.center())
    })
}

/// Where the arrow for a start seen as `seen` goes: its tip and the way it points
/// (unit, y down). In view: over the start, pointing down at it (kept inside `pins`, the
/// screen less its edge and the pin's own room above it); ahead off the screen: on
/// `frame`'s edge, pointing out towards it; behind: at `frame`'s bottom corner on its
/// side, pointing out and down (never over the car, which the chase view keeps in the
/// middle).
pub fn arrow_at(frame: Rect, pins: Rect, seen: Seen) -> (Pos2, EVec2) {
    match seen {
        Seen::In(p) => (
            pos2(
                p.x.clamp(pins.left(), pins.right()),
                p.y.clamp(pins.top(), pins.bottom()),
            ),
            vec2(0.0, 1.0),
        ),
        Seen::Out(dir) => (on_edge(frame, dir), dir.normalized()),
        Seen::Behind(side) => {
            let x = if side > 0.0 {
                frame.right()
            } else {
                frame.left()
            };
            (pos2(x, frame.bottom()), vec2(side, 1.0).normalized())
        }
    }
}

/// Draws the arrows and pins for this frame.
#[allow(clippy::too_many_arguments)]
pub fn start_arrow_ui(
    mut contexts: EguiContexts,
    runs: Res<crate::course_run::Runs>,
    sim: Res<crate::SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    time: Res<Time<Real>>,
    spots: Query<&StartSpot>,
    cams: Query<(&Camera, &GlobalTransform), With<crate::camera::MainCamera>>,
    // Per place (`Place::ALL`'s order): how strongly it shows, eased, and where it was
    // last seen and how far (kept, so one that drops out of the list fades where it was).
    mut shown: Local<Vec<(f32, Option<(Seen, f64)>)>>,
) -> Result {
    use crate::courses::Phase;
    shown.resize(Place::ALL.len(), (0.0, None));
    let ctx = contexts.ctx_mut()?.clone();
    let screen = ctx.content_rect();
    let pose = sim.0.car.chassis_pose();
    let car = [pose.translation.x, pose.translation.z];
    let running = runs
        .run
        .as_ref()
        .is_some_and(|r| matches!(r.1.phase, Phase::Armed | Phase::Running));
    let spots: Vec<StartSpot> = spots.iter().copied().collect();
    // (Over a replay nothing: the car shown is a recorded one.)
    let list = if rewind.shown().is_some() {
        Vec::new()
    } else {
        targets(&spots, car, running)
    };
    let cam = cams.iter().next();
    // What each place wants now, and where.
    let mut want = vec![0.0f32; Place::ALL.len()];
    for t in &list {
        let Some(s) = spots.iter().find(|s| s.place == t.place) else {
            continue;
        };
        let at = crate::origin::to_render(s.aim[0], s.aim[1], s.aim[2]);
        let Some(on) = cam.and_then(|(c, g)| seen(c, g, at, screen)) else {
            continue;
        };
        want[t.place as usize] = strength(t.dist, matches!(on, Seen::In(_)));
        shown[t.place as usize].1 = Some((on, t.dist));
    }
    let dt = time.delta_secs();
    for (s, w) in shown.iter_mut().zip(&want) {
        s.0 += (w - s.0).clamp(-dt / FADE_S, dt / FADE_S);
    }
    let frame = Rect::from_min_max(
        pos2(
            screen.left() + EDGE,
            screen.top() + FRAME_TOP * screen.height(),
        ),
        pos2(
            screen.right() - EDGE,
            screen.top() + FRAME_BOTTOM * screen.height(),
        ),
    );
    let layer = egui::LayerId::new(egui::Order::Background, egui::Id::new("start_arrow"));
    let painter = ctx.layer_painter(layer);
    // What is drawn already: a second arrow that would cover it moves up past it.
    let mut taken: Vec<Rect> = Vec::new();
    // (Nearest first, so the nearest keeps its place.)
    let mut order: Vec<Place> = Place::ALL.to_vec();
    order.sort_by(|a, b| {
        let d = |p: &Place| shown[*p as usize].1.map_or(f64::INFINITY, |s| s.1);
        d(a).total_cmp(&d(b))
    });
    for place in order {
        let (a, last) = shown[place as usize];
        let (Some((on, dist)), true) = (last, a > 0.01) else {
            continue;
        };
        let g = lay(&ctx, &words(place, dist), SMALL, TEXT.gamma_multiply(a));
        let pad = vec2(7.0, 4.0);
        let size = g.size() + 2.0 * pad;
        // (A pin's words stand over it: room for them under the screen's top.)
        let pins = Rect::from_min_max(
            pos2(
                screen.left() + EDGE,
                screen.top() + EDGE + ARROW_LEN + size.y,
            ),
            pos2(screen.right() - EDGE, screen.bottom() - EDGE),
        );
        let (mut tip, d) = arrow_at(frame, pins, on);
        // The words: over a pin; beside an arrow, on its inner side.
        let place_words = |tip: Pos2| -> Rect {
            let min = if matches!(on, Seen::In(_)) {
                pos2(tip.x - size.x / 2.0, tip.y - ARROW_LEN - 4.0 - size.y)
            } else {
                let back = tip - d * (ARROW_LEN + 6.0);
                pos2(
                    (back.x - size.x / 2.0 - d.x * size.x / 2.0)
                        .clamp(frame.left(), frame.right() - size.x),
                    (back.y - size.y / 2.0 - d.y * size.y / 2.0)
                        .clamp(frame.top(), frame.bottom() - size.y),
                )
            };
            Rect::from_min_size(min, size)
        };
        let mut r = place_words(tip);
        let mut whole = r.union(Rect::from_center_size(tip, EVec2::splat(ARROW_LEN * 2.0)));
        for _ in 0..MAX_SHOWN {
            if !taken.iter().any(|t| t.intersects(whole)) {
                break;
            }
            tip.y -= size.y + 6.0;
            r = place_words(tip);
            whole = r.union(Rect::from_center_size(tip, EVec2::splat(ARROW_LEN * 2.0)));
        }
        taken.push(whole);
        let side = vec2(-d.y, d.x) * (ARROW_W / 2.0);
        let base = tip - d * ARROW_LEN;
        let pts = vec![tip, base + side, base - side];
        painter.add(egui::Shape::convex_polygon(
            pts,
            GOLD.gamma_multiply(a),
            egui::Stroke::new(2.0, PANEL.gamma_multiply(a)),
        ));
        painter.rect_filled(r, 6.0, PANEL.gamma_multiply(a));
        painter.galley(r.min + pad, g, TEXT);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(place: Place, x: f64, z: f64) -> StartSpot {
        StartSpot {
            place,
            at: [x, 0.0, z],
            aim: [x, 8.0, z],
        }
    }

    /// The nearest two starts, nearest first; none the car is at, none past 2 km, none
    /// during a run.
    #[test]
    fn it_points_to_the_nearest_starts_within_reach() {
        let spots = [
            spot(Place::Circuit, 300.0, 0.0),
            spot(Place::Yard, 0.0, 120.0),
            spot(Place::Coast, 2500.0, 0.0),
        ];
        let t = targets(&spots, [0.0, 0.0], false);
        assert_eq!(
            t.iter().map(|t| t.place).collect::<Vec<_>>(),
            [Place::Yard, Place::Circuit]
        );
        assert!((t[0].dist - 120.0).abs() < 1e-9);
        assert!(targets(&spots, [0.0, 0.0], true).is_empty(), "during a run");
        // At the yard's box: only the loop is pointed to; the coast road too far.
        let t = targets(&spots, [0.0, 115.0], false);
        assert_eq!(
            t.iter().map(|t| t.place).collect::<Vec<_>>(),
            [Place::Circuit]
        );
        // Within 2 km of the coast start it is pointed to.
        let t = targets(&spots[2..], [600.0, 0.0], false);
        assert_eq!(t.len(), 1);
    }

    /// Out of view in full; in view fading out towards `NEAR_M`, gone inside it.
    #[test]
    fn it_fades_once_the_start_is_in_view_and_near() {
        assert_eq!(strength(30.0, false), 1.0);
        assert_eq!(strength(1500.0, false), 1.0);
        assert_eq!(strength(30.0, true), 0.0);
        assert_eq!(strength(NEAR_M, true), 0.0);
        assert!((strength(NEAR_M + NEAR_BAND_M / 2.0, true) - 0.5).abs() < 1e-6);
        assert_eq!(strength(500.0, true), 1.0);
    }

    #[test]
    fn its_words_give_the_name_and_the_distance() {
        assert_eq!(words(Place::Circuit, 337.0), "SCRUB LOOP 340 m");
        assert_eq!(words(Place::Yard, 994.0), "TEST YARD 990 m");
        assert_eq!(words(Place::Yard, 996.0), "TEST YARD 1.0 km");
        assert_eq!(words(Place::Coast, 1240.0), "LAMPARE - CEFALÙ 1.2 km");
    }

    /// The arrow sits where the way to the start leaves the frame.
    #[test]
    fn the_arrow_sits_on_the_frame_s_edge() {
        let f = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0));
        assert_eq!(on_edge(f, vec2(1.0, 0.0)), pos2(200.0, 50.0));
        assert_eq!(on_edge(f, vec2(0.0, 1.0)), pos2(100.0, 100.0));
        assert_eq!(on_edge(f, vec2(-1.0, -1.0)), pos2(50.0, 0.0));
        // (No way at all: straight down.)
        assert_eq!(on_edge(f, vec2(0.0, 0.0)), pos2(100.0, 100.0));
        // Behind: the bottom corner on its side, pointing out and down.
        let (tip, d) = arrow_at(f, f, Seen::Behind(-1.0));
        assert_eq!(tip, pos2(0.0, 100.0));
        assert!(d.x < 0.0 && d.y > 0.0);
        // In view: over it, pointing down, kept in the frame.
        assert_eq!(
            arrow_at(f, f, Seen::In(pos2(50.0, 300.0))),
            (pos2(50.0, 100.0), vec2(0.0, 1.0))
        );
    }
}
