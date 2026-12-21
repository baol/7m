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
/// A start farther than this from the car gets no arrow or pin [m]: they show only in
/// the start's vicinity. Basis: the owner's figure, half the lot's width
/// (`layout::LOT_HALF_X`), so on the lot only the box you are by is pointed to, and on
/// the coast road it shows only in the last stretch before the box; a design choice.
pub const FAR_M: f64 = 100.0;
/// ... and it fades in over this much nearer [m], so it does not pop in at the edge of
/// the range (a design choice: a fifth of the range, about a second and a half at town
/// speed).
pub const FAR_BAND_M: f64 = 20.0;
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
/// The arrows' band inside the 3D view [pt and parts of its height]: its sides this far
/// in (as the run HUD's lap list), its top under the minimap (a quarter of the height
/// under the top line) and its bottom over the dials' panel (both shares of the view's
/// height, set by eye on the 1600x900 pictures and the iPad's layout).
const EDGE: f32 = 36.0;
const FRAME_TOP: f32 = 0.36;
const FRAME_BOTTOM: f32 = 0.7;
/// The arrow's length and its width at the back [pt] (a design choice: as big as the
/// HUD's 16 pt text, so it is seen in the corner of the eye).
const ARROW_LEN: f32 = 18.0;
const ARROW_W: f32 = 16.0;
/// The gap kept between the band and a touch control beside it [pt] (a design choice:
/// as the run HUD's gap between its parts).
const GAP: f32 = 6.0;
/// The narrowest band the arrows are drawn in [pt]: the longest words (about 26
/// characters of the 13 pt font, some 210 pt with the panel's padding) and an arrow
/// either side. Narrower (a minimised or tiny window), nothing is drawn.
const MIN_FRAME_W: f32 = 250.0;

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

/// How strongly a start `dist` metres off is pointed to (0..1): fading in from nothing
/// at `FAR_M` to full at `FAR_M - FAR_BAND_M`; then in full while out of view, and in
/// view fading out from `NEAR_M + NEAR_BAND_M` to nothing at `NEAR_M`.
pub fn strength(dist: f64, in_view: bool) -> f32 {
    let reach = ((FAR_M - dist) / FAR_BAND_M).clamp(0.0, 1.0);
    let near = if in_view {
        ((dist - NEAR_M) / NEAR_BAND_M).clamp(0.0, 1.0)
    } else {
        1.0
    };
    (reach * near) as f32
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
    /// Ahead but out of view (off the screen, or down behind the dials' panel), this way
    /// from the view's middle (y down).
    Out(EVec2),
    /// Behind the camera, on this side (1 right, -1 left).
    Behind(f32),
}

/// `v` kept between `lo` and `hi`, never panicking: `lo` wins where the two cross (a
/// screen too small for what is kept in it).
fn fit(v: f32, lo: f32, hi: f32) -> f32 {
    v.min(hi).max(lo)
}

/// The rectangles the arrows are laid out in, on a screen whose 3D view covers `view`
/// (points; the egui screen, less the telemetry panel when it is open), clear of `avoid`
/// (the touch layer's buttons and pedals):
/// - `frame`, the band the edge arrows run round: `EDGE` in from the view's sides,
///   from `FRAME_TOP` to `FRAME_BOTTOM` of its height, narrowed past any of `avoid`
///   reaching into that band;
/// - `sight`, where a start counts as in view: the view down to `FRAME_BOTTOM` (under it
///   are the dials, the pedals' bars and the bottom-right panel, where no pin goes).
///
/// `None` on a view too small for an arrow and its words (a minimised window).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frames {
    pub frame: Rect,
    pub sight: Rect,
}

pub fn frames(view: Rect, avoid: &[Rect]) -> Option<Frames> {
    let h = view.height();
    let mut frame = Rect::from_min_max(
        pos2(view.left() + EDGE, view.top() + FRAME_TOP * h),
        pos2(view.right() - EDGE, view.top() + FRAME_BOTTOM * h),
    );
    for a in avoid {
        if a.bottom() < frame.top() || a.top() > frame.bottom() {
            continue;
        }
        if a.center().x > view.center().x {
            frame.max.x = frame.max.x.min(a.left() - GAP);
        } else {
            frame.min.x = frame.min.x.max(a.right() + GAP);
        }
    }
    let sight = Rect::from_min_max(
        pos2(view.left() + 4.0, view.top() + 4.0),
        pos2(view.right() - 4.0, view.top() + FRAME_BOTTOM * h),
    );
    // (Room for the widest words seen beside an arrow, about 26 characters at 13 pt, and
    // an arrow's length above and below.)
    let ok = frame.width() >= MIN_FRAME_W && frame.height() >= 2.0 * ARROW_LEN;
    ok.then_some(Frames { frame, sight })
}

/// A start seen by the camera: `local` its place in the camera's frame (x right, y up,
/// looking down -z), `ndc` its place on the camera's picture (-1..1 across and up),
/// `view` the 3D view on the screen and `sight` the part of it that counts as in view.
pub fn classify(local: Vec3, ndc: Option<Vec2>, view: Rect, sight: Rect) -> Option<Seen> {
    if local.z >= 0.0 {
        return Some(Seen::Behind(if local.x >= 0.0 { 1.0 } else { -1.0 }));
    }
    let n = ndc?;
    let p = pos2(
        view.left() + (n.x + 1.0) / 2.0 * view.width(),
        view.top() + (1.0 - n.y) / 2.0 * view.height(),
    );
    Some(if sight.contains(p) {
        Seen::In(p)
    } else {
        Seen::Out(p - view.center())
    })
}

/// Where the arrow for a start seen as `seen` goes: its tip and the way it points
/// (unit, y down). In view: over the start, pointing down at it (kept inside `pins`, the
/// view less its edge and the pin's own room above it); ahead out of view: on `frame`'s
/// edge, pointing out towards it; behind: at `frame`'s bottom corner on its side,
/// pointing out and down (never over the car, which the chase view keeps in the middle).
pub fn arrow_at(frame: Rect, pins: Rect, seen: Seen) -> (Pos2, EVec2) {
    match seen {
        Seen::In(p) => (
            pos2(
                fit(p.x, pins.left(), pins.right()),
                fit(p.y, pins.top(), pins.bottom()),
            ),
            vec2(0.0, 1.0),
        ),
        Seen::Out(dir) => (
            on_edge(frame, dir),
            if dir.length_sq() < 1e-12 {
                vec2(0.0, 1.0)
            } else {
                dir.normalized()
            },
        ),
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

/// An arrow as laid out: its tip, the way it points and its words' panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    pub tip: Pos2,
    pub dir: EVec2,
    pub words: Rect,
}

/// Lays out the arrows for starts seen as `items` (each with its words' panel's size),
/// nearest first, in `f` on a view `view`: each where `arrow_at` puts it, its words over
/// a pin or beside an arrow on its inner side, moved up past one already laid out that
/// it would cover. A pin over one of `avoid` (the touch controls) goes up until it is
/// clear of it. `None` for one that does not fit (its words wider than the room, or a
/// pin with no room left above a control).
pub fn lay_out(
    f: Frames,
    view: Rect,
    avoid: &[Rect],
    items: &[(Seen, EVec2)],
) -> Vec<Option<Laid>> {
    let mut taken: Vec<Rect> = Vec::new();
    items
        .iter()
        .map(|&(on, size)| {
            let pins = Rect::from_min_max(
                pos2(view.left() + EDGE, view.top() + EDGE + ARROW_LEN + size.y),
                pos2(view.right() - EDGE, f.sight.bottom()),
            );
            let room = match on {
                Seen::In(_) => pins.width() >= size.x && pins.height() > 0.0,
                _ => f.frame.width() >= size.x && f.frame.height() >= size.y,
            };
            if !room {
                return None;
            }
            let (mut tip, d) = arrow_at(f.frame, pins, on);
            let words = |tip: Pos2| -> Rect {
                let min = if matches!(on, Seen::In(_)) {
                    pos2(tip.x - size.x / 2.0, tip.y - ARROW_LEN - 4.0 - size.y)
                } else {
                    let back = tip - d * (ARROW_LEN + 6.0);
                    pos2(
                        fit(
                            back.x - size.x / 2.0 - d.x * size.x / 2.0,
                            f.frame.left(),
                            f.frame.right() - size.x,
                        ),
                        fit(
                            back.y - size.y / 2.0 - d.y * size.y / 2.0,
                            f.frame.top(),
                            f.frame.bottom() - size.y,
                        ),
                    )
                };
                Rect::from_min_size(min, size)
            };
            let whole = |tip: Pos2| {
                words(tip).union(Rect::from_center_size(tip, EVec2::splat(ARROW_LEN * 2.0)))
            };
            if matches!(on, Seen::In(_)) {
                // (Controls are fewer than ten: each pass clears one, or rests.)
                for _ in 0..=avoid.len() {
                    let Some(a) = avoid.iter().find(|a| a.intersects(whole(tip))) else {
                        break;
                    };
                    tip.y = a.top() - ARROW_LEN - GAP;
                }
                if tip.y < pins.top() || avoid.iter().any(|a| a.intersects(whole(tip))) {
                    return None;
                }
            }
            for _ in 0..MAX_SHOWN {
                if !taken.iter().any(|t| t.intersects(whole(tip))) {
                    break;
                }
                tip.y -= size.y + 6.0;
            }
            taken.push(whole(tip));
            Some(Laid {
                tip,
                dir: d,
                words: words(tip),
            })
        })
        .collect()
}

/// The touch layer's controls in `l` (laid out on the 3D view, its top left at `origin`)
/// as screen rectangles: pedals, shift buttons, handbrake, corner buttons and ROOF.
pub fn touch_controls(l: &crate::touch::TouchLayout, origin: Pos2) -> Vec<Rect> {
    [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake]
        .into_iter()
        .chain(l.buttons.iter().map(|b| b.1))
        .chain(l.roof)
        .map(|r| {
            Rect::from_min_max(pos2(r.min.x, r.min.y), pos2(r.max.x, r.max.y))
                .translate(origin.to_vec2())
        })
        .filter(|r| r.is_positive())
        .collect()
}

/// How strongly an arrow shows after `dt` seconds going from `shown` towards `want`
/// (both 0..1): at most `dt / FADE_S` of the way.
pub fn ease(shown: f32, want: f32, dt: f32) -> f32 {
    shown + (want - shown).clamp(-dt / FADE_S, dt / FADE_S)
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
    hud: Query<&Camera, With<crate::camera::HudCamera>>,
    touch: Option<Res<crate::touch_view::TouchMode>>,
    // Per place (`Place::ALL`'s order): how strongly it shows, eased, and where it was
    // last seen and how far (kept, so one that drops out of the list fades where it was).
    mut shown: Local<Vec<(f32, Option<(Seen, f64)>)>>,
) -> Result {
    use crate::courses::Phase;
    shown.resize(Place::ALL.len(), (0.0, None));
    let ctx = contexts.ctx_mut()?.clone();
    let screen = ctx.content_rect();
    // The 3D view on the screen: the HUD camera's viewport (it ends above the telemetry
    // panel), in Bevy's logical pixels, which are egui's points unless egui is scaled.
    let view = hud
        .iter()
        .next()
        .and_then(|c| c.logical_viewport_rect())
        .map_or(screen, |r| {
            Rect::from_min_max(pos2(r.min.x, r.min.y), pos2(r.max.x, r.max.y))
        })
        .intersect(screen);
    // (On the touch layer its buttons and pedals are kept clear: the live layout, laid
    // on the HUD camera's viewport, ROOF button included.)
    let avoid: Vec<Rect> = touch
        .as_ref()
        .filter(|t| t.enabled && t.visible)
        .map_or(Vec::new(), |t| touch_controls(&t.layout, view.min));
    let Some(f) = frames(view, &avoid) else {
        return Ok(());
    };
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
        let Some(on) = cam.and_then(|(c, g)| {
            let local = g.affine().inverse().transform_point3(at);
            let ndc = c.world_to_ndc(g, at).map(|n| n.truncate());
            classify(local, ndc, view, f.sight)
        }) else {
            continue;
        };
        want[t.place as usize] = strength(t.dist, matches!(on, Seen::In(_)));
        shown[t.place as usize].1 = Some((on, t.dist));
    }
    let dt = time.delta_secs();
    for (s, w) in shown.iter_mut().zip(&want) {
        s.0 = ease(s.0, *w, dt);
    }
    // Nearest first, so the nearest keeps its place.
    let mut order: Vec<Place> = Place::ALL
        .into_iter()
        .filter(|p| shown[*p as usize].0 > 0.01 && shown[*p as usize].1.is_some())
        .collect();
    order.sort_by(|a, b| {
        let d = |p: &Place| shown[*p as usize].1.map_or(f64::INFINITY, |s| s.1);
        d(a).total_cmp(&d(b))
    });
    let pad = vec2(7.0, 4.0);
    let texts: Vec<_> = order
        .iter()
        .map(|p| {
            let (a, last) = shown[*p as usize];
            let dist = last.map_or(0.0, |l| l.1);
            lay(&ctx, &words(*p, dist), SMALL, TEXT.gamma_multiply(a))
        })
        .collect();
    let items: Vec<(Seen, EVec2)> = order
        .iter()
        .zip(&texts)
        .filter_map(|(p, g)| Some((shown[*p as usize].1?.0, g.size() + 2.0 * pad)))
        .collect();
    let laid = lay_out(f, view, &avoid, &items);
    let layer = egui::LayerId::new(egui::Order::Background, egui::Id::new("start_arrow"));
    let painter = ctx.layer_painter(layer);
    for ((p, g), l) in order.iter().zip(texts).zip(laid) {
        let Some(l) = l else {
            continue;
        };
        let a = shown[*p as usize].0;
        let side = vec2(-l.dir.y, l.dir.x) * (ARROW_W / 2.0);
        let base = l.tip - l.dir * ARROW_LEN;
        painter.add(egui::Shape::convex_polygon(
            vec![l.tip, base + side, base - side],
            GOLD.gamma_multiply(a),
            egui::Stroke::new(2.0, PANEL.gamma_multiply(a)),
        ));
        painter.rect_filled(l.words, 6.0, PANEL.gamma_multiply(a));
        painter.galley(l.words.min + pad, g, TEXT);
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

    /// The nearest two starts, nearest first; none the car is at, none past `FAR_M`, none
    /// during a run.
    #[test]
    fn it_points_to_the_nearest_starts_within_reach() {
        let spots = [
            spot(Place::Circuit, 70.0, 0.0),
            spot(Place::Yard, 0.0, 60.0),
            spot(Place::Coast, 130.0, 0.0),
        ];
        let t = targets(&spots, [0.0, 0.0], false);
        assert_eq!(
            t.iter().map(|t| t.place).collect::<Vec<_>>(),
            [Place::Yard, Place::Circuit]
        );
        assert!((t[0].dist - 60.0).abs() < 1e-9);
        assert!(targets(&spots, [0.0, 0.0], true).is_empty(), "during a run");
        // At the yard's box: only the loop is pointed to; the coast road too far.
        let t = targets(&spots, [0.0, 55.0], false);
        assert_eq!(
            t.iter().map(|t| t.place).collect::<Vec<_>>(),
            [Place::Circuit]
        );
        // Within `FAR_M` of the coast start it is pointed to, not beyond.
        let t = targets(&spots[2..], [40.0, 0.0], false);
        assert_eq!(t.len(), 1);
        assert!(targets(&spots[2..], [20.0, 0.0], false).is_empty());
    }

    /// Out of view in full; in view fading out towards `NEAR_M`, gone inside it.
    #[test]
    fn it_fades_once_the_start_is_in_view_and_near() {
        assert_eq!(strength(30.0, false), 1.0);
        assert_eq!(strength(70.0, false), 1.0);
        assert_eq!(strength(30.0, true), 0.0);
        assert_eq!(strength(NEAR_M, true), 0.0);
        assert!((strength(NEAR_M + NEAR_BAND_M / 2.0, true) - 0.5).abs() < 1e-6);
        assert_eq!(strength(FAR_M - FAR_BAND_M, true), 0.5);
        // Only in the start's vicinity: fading in over the last band of the range.
        for in_view in [false, true] {
            assert_eq!(strength(FAR_M, in_view), 0.0);
            assert_eq!(strength(150.0, in_view), 0.0);
        }
        let mid = FAR_M - FAR_BAND_M / 2.0;
        assert!((strength(mid, false) - 0.5).abs() < 1e-6);
        // (In view both fades at once: half the range's, times the pin's at 90 m.)
        let pin = (mid - NEAR_M) / NEAR_BAND_M;
        assert!((strength(mid, true) as f64 - 0.5 * pin).abs() < 1e-6);
        assert_eq!(strength(FAR_M - FAR_BAND_M, false), 1.0);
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

    fn screen(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))
    }

    /// Every kind of arrow, a wide label each.
    fn all_kinds() -> Vec<(Seen, EVec2)> {
        let size = vec2(210.0, 22.0);
        vec![
            (Seen::In(pos2(5.0, 5.0)), size),
            (Seen::In(pos2(-50.0, 9000.0)), size),
            (Seen::Out(vec2(1.0, -0.2)), size),
            (Seen::Out(vec2(0.0, 0.0)), size),
            (Seen::Behind(1.0), size),
            (Seen::Behind(-1.0), size),
        ]
    }

    /// A tiny window, a narrow or a short one, or one minimised to nothing: no panic,
    /// and nothing drawn where the words do not fit.
    #[test]
    fn a_small_or_empty_window_draws_nothing_and_does_not_panic() {
        assert_eq!(frames(screen(0.0, 0.0), &[]), None);
        assert_eq!(frames(screen(1.0, 1.0), &[]), None);
        assert_eq!(frames(screen(200.0, 900.0), &[]), None, "narrow");
        assert_eq!(frames(screen(1600.0, 80.0), &[]), None, "short");
        for w in [0.0, 1.0, 37.0, 120.0, 250.0, 330.0, 800.0, 1600.0] {
            for h in [0.0, 1.0, 30.0, 110.0, 200.0, 900.0] {
                let v = screen(w, h);
                if let Some(f) = frames(v, &[]) {
                    for l in lay_out(f, v, &[], &all_kinds()).into_iter().flatten() {
                        assert!(l.tip.x.is_finite() && l.words.min.y.is_finite());
                    }
                }
                // (And bands too small, given by hand: laid out as nothing, no panic.)
                let f = Frames {
                    frame: Rect::from_min_size(pos2(10.0, 10.0), vec2(w / 8.0, h / 8.0)),
                    sight: Rect::from_min_size(pos2(4.0, 4.0), vec2(w / 8.0, h / 8.0)),
                };
                let laid = lay_out(f, v, &[], &all_kinds());
                if w <= 250.0 {
                    assert!(laid.iter().all(|l| l.is_none()), "{w}x{h}: {laid:?}");
                }
            }
        }
    }

    /// Two arrows the same way: the second moves up clear of the first.
    #[test]
    fn a_second_arrow_moves_clear_of_the_first() {
        let v = screen(1600.0, 900.0);
        let f = frames(v, &[]).unwrap();
        let size = vec2(160.0, 22.0);
        for on in [
            Seen::Behind(1.0),
            Seen::Out(vec2(1.0, 0.1)),
            Seen::In(pos2(800.0, 400.0)),
        ] {
            let laid = lay_out(f, v, &[], &[(on, size), (on, size)]);
            let (a, b) = (laid[0].unwrap(), laid[1].unwrap());
            assert!(!a.words.intersects(b.words), "{on:?}: {a:?} {b:?}");
            assert!(b.tip.y < a.tip.y, "{on:?}: the second above");
        }
        // An arrow's words stay in the band.
        let a = lay_out(f, v, &[], &[(Seen::Out(vec2(1.0, 0.0)), size)])[0].unwrap();
        assert!(f.frame.expand(1.0).contains_rect(a.words), "{a:?}");
    }

    /// In view only above the dials: lower down it counts as out of view; behind the
    /// camera on its side.
    #[test]
    fn in_view_is_the_view_above_the_dials() {
        let v = screen(1600.0, 900.0);
        let f = frames(v, &[]).unwrap();
        let ahead = Vec3::new(0.0, 0.0, -10.0);
        assert_eq!(
            classify(ahead, Some(Vec2::new(0.0, 0.0)), v, f.sight),
            Some(Seen::In(pos2(800.0, 450.0)))
        );
        // (Low on the picture, where the dials are.)
        let low = classify(ahead, Some(Vec2::new(0.0, -0.8)), v, f.sight);
        assert!(matches!(low, Some(Seen::Out(d)) if d.y > 0.0), "{low:?}");
        // (Off to the right.)
        let right = classify(ahead, Some(Vec2::new(1.4, 0.0)), v, f.sight);
        assert!(
            matches!(right, Some(Seen::Out(d)) if d.x > 0.0),
            "{right:?}"
        );
        assert_eq!(
            classify(Vec3::new(-3.0, 0.0, 5.0), None, v, f.sight),
            Some(Seen::Behind(-1.0))
        );
    }

    /// The touch layer's controls in the band narrow it from their side.
    #[test]
    fn the_band_keeps_clear_of_the_touch_controls() {
        let v = screen(1180.0, 820.0);
        let pedals = Rect::from_min_max(pos2(1000.0, 380.0), pos2(1150.0, 800.0));
        let corner = Rect::from_min_max(pos2(20.0, 20.0), pos2(80.0, 80.0));
        let f = frames(v, &[pedals, corner]).unwrap();
        assert!(f.frame.right() <= pedals.left() - GAP);
        assert_eq!(f.frame.left(), EDGE, "the corner button is above the band");
    }

    /// The fade goes a share of the way a frame, and no further than it is asked.
    #[test]
    fn the_fade_eases_in_and_out() {
        assert!((ease(0.0, 1.0, 0.1) - 0.1 / FADE_S).abs() < 1e-6);
        assert_eq!(ease(0.9, 1.0, 1.0), 1.0);
        assert_eq!(ease(0.05, 0.0, 1.0), 0.0);
        assert_eq!(ease(0.5, 0.5, 0.016), 0.5);
    }

    /// The controls avoided are the live layout's, ROOF included (a car with a control of
    /// its own), moved onto the view; the band keeps clear of the ROOF button too.
    #[test]
    fn the_touch_controls_include_the_roof_button() {
        use crate::touch::{layout, Insets};
        let size = Vec2::new(1180.0, 820.0);
        let plain = touch_controls(&layout(size, Insets::default(), false), pos2(0.0, 0.0));
        let l = layout(size, Insets::default(), true);
        let roof = l.roof.expect("a ROOF button");
        let with = touch_controls(&l, pos2(0.0, 0.0));
        assert_eq!(with.len(), plain.len() + 1);
        let r = Rect::from_min_max(pos2(roof.min.x, roof.min.y), pos2(roof.max.x, roof.max.y));
        assert!(with.contains(&r));
        let moved = touch_controls(&l, pos2(0.0, 30.0));
        assert!(moved.contains(&r.translate(vec2(0.0, 30.0))));
        let v = screen(size.x, size.y);
        let f = frames(v, &with).unwrap();
        for a in &with {
            let in_band = a.bottom() >= f.frame.top() && a.top() <= f.frame.bottom();
            assert!(
                !in_band || !f.frame.intersects(*a),
                "{a:?} in {:?}",
                f.frame
            );
        }
    }

    /// A pin over a touch control goes up clear of it; with no room above, none.
    #[test]
    fn pins_keep_clear_of_the_touch_controls() {
        let v = screen(1600.0, 900.0);
        let f = frames(v, &[]).unwrap();
        let size = vec2(160.0, 22.0);
        let button = Rect::from_min_max(pos2(700.0, 380.0), pos2(900.0, 460.0));
        let on = Seen::In(pos2(800.0, 420.0));
        let l = lay_out(f, v, &[button], &[(on, size)])[0].unwrap();
        assert!(!l.words.intersects(button));
        assert!(l.tip.y < button.top(), "{l:?}");
        let tall = Rect::from_min_max(pos2(700.0, 0.0), pos2(900.0, 900.0));
        assert_eq!(lay_out(f, v, &[tall], &[(on, size)])[0], None);
        // (A pin elsewhere stays where it is.)
        let away = Seen::In(pos2(300.0, 420.0));
        let l = lay_out(f, v, &[button], &[(away, size)])[0].unwrap();
        assert_eq!(l.tip, pos2(300.0, 420.0));
    }
}
