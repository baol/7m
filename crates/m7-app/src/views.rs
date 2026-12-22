//! The views: one for each player, one for now. A view is its 3D camera (`MainCamera`),
//! which carries which view it is (`ViewId`), the car it follows (`Follows`), its camera
//! state (`camera::CamState`), the image it draws into (`camera::SceneView`) and what its
//! minimap shows (`minimap::MinimapMode`). What belongs to a view beside it carries the
//! same `ViewId`: its HUD camera, its map's camera and marker, its painted sky, and every
//! part of its HUD that a system writes. A reader names the view it means or goes over
//! them all (`Views`); what belongs to the window and needs a view (the touch layer, the
//! run cards, the globe, the notes) takes the first (`ViewId::FIRST`).
//!
//! Every view draws the one world. What one view must not see of another's (the painted
//! sky round another's camera, the marker sized for another's map) is on a render layer of
//! its own (`eye_layer`, `map_layer`).

use crate::camera::{CamState, HudCamera, MainCamera};
use bevy::camera::Viewport;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

/// The most views the window is split into.
pub const MAX: usize = 4;

/// Which view an entity is, or belongs to: 0 is player 1's.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ViewId(pub usize);

impl ViewId {
    /// Player 1's view.
    pub const FIRST: ViewId = ViewId(0);
}

/// The car a view follows: its place in `Sim::cars`. On the view's 3D camera.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Follows {
    pub car: usize,
}

/// A view as the run starts it.
pub struct Start {
    pub car: usize,
    pub cam: CamState,
}

/// The views the run starts with, taken by `camera::spawn_views`.
#[derive(Resource)]
pub struct StartViews(pub Vec<Start>);

impl StartViews {
    /// `n` views of car 0 (`--views N`). The first has `cam`; to tell the others from it,
    /// view `k` starts `k` camera modes on (and without `--eye`'s fixed place).
    pub fn of_one_car(n: usize, cam: CamState) -> StartViews {
        let mut mode = cam.mode;
        let others: Vec<Start> = (1..n.clamp(1, MAX))
            .map(|_| {
                mode = mode.next();
                let mut cam = cam.clone();
                cam.mode = mode;
                cam.car_eye = None;
                Start { car: 0, cam }
            })
            .collect();
        let mut all = vec![Start { car: 0, cam }];
        all.extend(others);
        StartViews(all)
    }
}

/// The views and the car each follows.
#[derive(SystemParam)]
pub struct Views<'w, 's> {
    q: Query<'w, 's, (&'static ViewId, &'static Follows), With<MainCamera>>,
}

impl Views<'_, '_> {
    /// Each view with the car it follows.
    pub fn iter(&self) -> impl Iterator<Item = (ViewId, usize)> + '_ {
        self.q.iter().map(|(v, f)| (*v, f.car))
    }

    /// The car view `v` follows (`None`: no such view).
    pub fn car(&self, v: ViewId) -> Option<usize> {
        self.iter().find(|(id, _)| *id == v).map(|(_, car)| car)
    }
}

/// Something a system remembers for each view, at its default until first asked for.
pub struct PerView<T>(Vec<T>);

impl<T> Default for PerView<T> {
    fn default() -> Self {
        PerView(Vec::new())
    }
}

impl<T: Default> PerView<T> {
    pub fn of(&mut self, v: ViewId) -> &mut T {
        if self.0.len() <= v.0 {
            self.0.resize_with(v.0 + 1, T::default);
        }
        &mut self.0[v.0]
    }
}

/// The HUD cameras: each one's viewport is its view's rectangle in the window.
pub type HudCams<'w, 's> = Query<'w, 's, (&'static ViewId, &'static Camera), With<HudCamera>>;

/// View `v`'s HUD camera.
pub fn hud_camera<'a>(cams: &'a HudCams, v: ViewId) -> Option<&'a Camera> {
    cams.iter().find(|(id, _)| **id == v).map(|(_, c)| c)
}

/// The view under the point `at` of the window [physical pixels] (off them all: the first).
pub fn under(cams: &HudCams, at: Vec2) -> ViewId {
    cams.iter()
        .find(|(_, c)| {
            c.physical_viewport_rect().is_some_and(|r| {
                let (min, max) = (r.min.as_vec2(), r.max.as_vec2());
                at.cmpge(min).all() && at.cmplt(max).all()
            })
        })
        .map_or(ViewId::FIRST, |(v, _)| *v)
}

/// The window's point `at` counted from view `v`'s corner, as its HUD is laid out
/// [physical pixels].
pub fn in_view(cams: &HudCams, v: ViewId, at: Vec2) -> Vec2 {
    let corner = hud_camera(cams, v)
        .and_then(|c| c.viewport.as_ref())
        .map_or(Vec2::ZERO, |p| p.physical_position.as_vec2());
    at - corner
}

/// View `k`'s rectangle of `n` in an area of `size` pixels: one the whole, two one above
/// the other (each keeps a wide view of the road), three and four a quarter each, row by
/// row (of three, the last quarter is left empty). They meet without a gap or an overlap
/// whatever the size: the first of two takes the odd pixel.
pub fn rect(size: UVec2, n: usize, k: usize) -> URect {
    let mid = UVec2::new(size.x.div_ceil(2), size.y.div_ceil(2));
    let (cols, rows) = match n {
        0 | 1 => (1, 1),
        2 => (1, 2),
        _ => (2, 2),
    };
    let span = |i: usize, parts: usize, mid: u32, end: u32| match (parts, i) {
        (1, _) => (0, end),
        (_, 0) => (0, mid),
        _ => (mid, end),
    };
    let (x0, x1) = span(k % cols, cols, mid.x, size.x);
    let (y0, y1) = span(k / cols, rows, mid.y, size.y);
    URect::new(x0, y0, x1, y1)
}

/// The pixels view `px` large may be drawn at, of the quality's `cap` shared by views of
/// `all` pixels together, by area.
pub fn share(cap: Option<u64>, px: u64, all: u64) -> Option<u64> {
    cap.map(|c| (c as u128 * px as u128 / all.max(1) as u128) as u64)
}

/// Lay the views out in the window less `below` physical pixels at its foot (the telemetry
/// panel; a window too low for it keeps its whole height): each HUD camera's viewport
/// (`None`: the whole window), which `camera::fit_view` gives the 3D view.
pub fn lay_out(cams: &mut Query<(&ViewId, &mut Camera), With<HudCamera>>, below: u32) {
    let n = cams.iter().count();
    for (v, mut cam) in cams.iter_mut() {
        let want = cam.physical_target_size().and_then(|size| {
            let above =
                (below > 0 && size.y > below + 64).then(|| UVec2::new(size.x, size.y - below));
            let r = rect(above.unwrap_or(size), n, v.0);
            // (No viewport for the whole window, nor for a window too small to split.)
            let whole = above.is_none() && n < 2;
            (!whole && !r.is_empty()).then(|| (r.min, r.size()))
        });
        let have = cam
            .viewport
            .as_ref()
            .map(|p| (p.physical_position, p.physical_size));
        if have != want {
            cam.viewport = want.map(|(p, s)| Viewport {
                physical_position: p,
                physical_size: s,
                ..default()
            });
        }
    }
}

/// The render layer only view `v`'s 3D camera sees beside the world's (0): its painted sky.
/// (The others: 1 and 3 to 5 the views' maps, `map_layer`; 2 all the maps',
/// `minimap::MAP_LAYER`, and the globe's, `globe::LAYER`.)
pub fn eye_layer(v: ViewId) -> usize {
    6 + v.0
}

/// The render layer only view `v`'s map sees beside the world's map layer
/// (`minimap::MAP_LAYER`, 2): what is sized for its span (its car's marker, the dots) and
/// its painted sky.
pub fn map_layer(v: ViewId) -> usize {
    match v.0 {
        0 => 1,
        k => 2 + k,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [UVec2; 6] = [
        UVec2::new(1600, 900),
        UVec2::new(1601, 901),
        UVec2::new(1600, 595),
        UVec2::new(1279, 720),
        UVec2::new(3, 5),
        UVec2::new(2, 2),
    ];

    /// Every pixel of the area is one view's, but for the empty quarter of three.
    #[test]
    fn views_tile_the_area_to_the_pixel() {
        for size in SIZES {
            for n in 1..=MAX {
                let r: Vec<URect> = (0..n).map(|k| rect(size, n, k)).collect();
                let area = |r: &URect| r.width() as u64 * r.height() as u64;
                let mut sum: u64 = r.iter().map(area).sum();
                if n == 3 {
                    sum += area(&rect(size, 4, 3));
                }
                assert_eq!(sum, size.x as u64 * size.y as u64, "{size} in {n}");
                for (i, a) in r.iter().enumerate() {
                    assert!(
                        !a.is_empty() && a.max.cmple(size).all(),
                        "{size} in {n}: {a:?}"
                    );
                    for b in &r[i + 1..] {
                        assert!(a.intersect(*b).is_empty(), "{size} in {n}: {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn views_lie_where_the_players_look_for_them() {
        let s = UVec2::new(1601, 901);
        assert_eq!(rect(s, 1, 0), URect::new(0, 0, 1601, 901));
        assert_eq!(rect(s, 2, 0), URect::new(0, 0, 1601, 451));
        assert_eq!(rect(s, 2, 1), URect::new(0, 451, 1601, 901));
        for n in [3, 4] {
            assert_eq!(rect(s, n, 0), URect::new(0, 0, 801, 451));
            assert_eq!(rect(s, n, 1), URect::new(801, 0, 1601, 451));
            assert_eq!(rect(s, n, 2), URect::new(0, 451, 801, 901));
        }
        assert_eq!(rect(s, 4, 3), URect::new(801, 451, 1601, 901));
    }

    /// Views together draw no more pixels than one view may; one view alone has the whole
    /// cap; without a cap, or under it, none is scaled down.
    #[test]
    fn the_pixel_cap_is_shared_by_area() {
        let px = |s: UVec2| s.x as u64 * s.y as u64;
        let cap = 1280 * 720;
        for size in SIZES {
            for n in 1..=MAX {
                let full: Vec<UVec2> = (0..n).map(|k| rect(size, n, k).size()).collect();
                let all: u64 = full.iter().map(|s| px(*s)).sum();
                let drawn: u64 = full
                    .iter()
                    .map(|s| px(crate::camera::view_size(*s, share(Some(cap), px(*s), all))))
                    .sum();
                assert!(drawn <= cap, "{size} in {n}: {drawn}");
                if all <= cap {
                    assert_eq!(drawn, all, "{size} in {n}: scaled under the cap");
                }
            }
        }
        assert_eq!(share(Some(cap), 1_440_000, 1_440_000), Some(cap));
        assert_eq!(share(None, 10, 20), None);
    }

    /// No layer is two views', the world's (0), the maps' (`minimap::MAP_LAYER`) or the
    /// globe's. The maps and the globe share theirs, a known overlap (`globe::LAYER` says
    /// what it shows).
    #[test]
    fn every_view_has_layers_of_its_own() {
        assert_eq!(crate::globe::LAYER, crate::minimap::MAP_LAYER);
        let mut all = vec![0, crate::minimap::MAP_LAYER];
        for v in (0..MAX).map(ViewId) {
            all.extend([eye_layer(v), map_layer(v)]);
        }
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    /// `--views N`: the first view as the run asked, each other one camera mode on.
    #[test]
    fn started_views_differ_by_their_camera_mode() {
        use crate::camera::CamMode;
        let mut cam = CamState::default();
        cam.mode = CamMode::Orbit;
        cam.top_height = 260.0;
        cam.car_eye = Some((Vec3::ZERO, Vec3::X, 60.0));
        let v = StartViews::of_one_car(4, cam).0;
        let modes: Vec<CamMode> = v.iter().map(|s| s.cam.mode).collect();
        assert_eq!(
            modes,
            [
                CamMode::Orbit,
                CamMode::TopDown,
                CamMode::Chase,
                CamMode::Cockpit
            ]
        );
        assert!(v.iter().all(|s| s.car == 0 && s.cam.top_height == 260.0));
        assert!(v[0].cam.car_eye.is_some() && v[1..].iter().all(|s| s.cam.car_eye.is_none()));
        assert_eq!(StartViews::of_one_car(1, CamState::default()).0.len(), 1);
    }

    /// One view has the whole window, and what the telemetry panel leaves of it; two halve
    /// that. A window too low for the panel keeps its height; one too small to split has
    /// no viewport cut from it.
    #[test]
    fn views_are_laid_out_over_the_panel() {
        use bevy::ecs::system::RunSystemOnce;
        let laid = |window: UVec2, n: usize, below: u32| -> Vec<Option<(UVec2, UVec2)>> {
            let mut w = World::new();
            for k in 0..n {
                let mut camera = Camera::default();
                camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
                    physical_size: window,
                    scale_factor: 1.0,
                });
                w.spawn((HudCamera, ViewId(k), camera));
            }
            // (Twice: with the panel there first, so that what it cut is given back.)
            for b in [300, below] {
                w.run_system_once(
                    move |mut cams: Query<(&ViewId, &mut Camera), With<HudCamera>>| {
                        lay_out(&mut cams, b)
                    },
                )
                .unwrap();
            }
            let mut v: Vec<(usize, Option<(UVec2, UVec2)>)> = w
                .query::<(&ViewId, &Camera)>()
                .iter(&w)
                .map(|(v, c)| {
                    let p = c.viewport.as_ref();
                    (v.0, p.map(|p| (p.physical_position, p.physical_size)))
                })
                .collect();
            v.sort_by_key(|v| v.0);
            v.into_iter().map(|v| v.1).collect()
        };
        let at = |x, y, w, h| Some((UVec2::new(x, y), UVec2::new(w, h)));
        let s = UVec2::new(1601, 901);
        assert_eq!(laid(s, 1, 0), [None]);
        assert_eq!(laid(s, 1, 300), [at(0, 0, 1601, 601)]);
        assert_eq!(laid(s, 2, 0), [at(0, 0, 1601, 451), at(0, 451, 1601, 450)]);
        assert_eq!(
            laid(s, 2, 300),
            [at(0, 0, 1601, 301), at(0, 301, 1601, 300)]
        );
        // Too low for the panel (64 px are kept over it).
        let low = UVec2::new(1600, 364);
        assert_eq!(laid(low, 1, 300), [None]);
        assert_eq!(
            laid(low, 2, 300),
            [at(0, 0, 1600, 182), at(0, 182, 1600, 182)]
        );
        // One pixel high: the second view has nothing.
        let line = UVec2::new(1600, 1);
        assert_eq!(laid(line, 2, 0), [at(0, 0, 1600, 1), None]);
    }

    /// The pointer's view and its place in it: half-open rectangles, off them all the first.
    #[test]
    fn the_pointer_is_in_one_view() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        let size = UVec2::new(1601, 901);
        for k in 0..3 {
            let r = rect(size, 3, k);
            let camera = Camera {
                viewport: Some(Viewport {
                    physical_position: r.min,
                    physical_size: r.size(),
                    ..default()
                }),
                ..default()
            };
            w.spawn((HudCamera, ViewId(k), camera));
        }
        w.run_system_once(|cams: HudCams| {
            let at = |x: f32, y: f32| {
                let p = Vec2::new(x, y);
                let v = under(&cams, p);
                (v.0, in_view(&cams, v, p))
            };
            assert_eq!(at(800.5, 450.5), (0, Vec2::new(800.5, 450.5)));
            assert_eq!(at(801.0, 10.0), (1, Vec2::new(0.0, 10.0)));
            assert_eq!(at(20.0, 451.0), (2, Vec2::new(20.0, 0.0)));
            assert_eq!(at(1200.0, 700.0).0, 0, "the empty quarter");
        })
        .unwrap();
    }

    #[test]
    fn what_a_view_remembers_is_its_own() {
        let mut m = PerView::<u32>::default();
        *m.of(ViewId(2)) = 7;
        assert_eq!((*m.of(ViewId(0)), *m.of(ViewId(2))), (0, 7));
    }
}
