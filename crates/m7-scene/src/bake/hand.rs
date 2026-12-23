//! The frame the hand-placed features are written in, and the bake's own.
//!
//! What was digitised by hand for a scene is in its own metres: the UTM grid about the
//! manifest's origin (`geo::LocalFrame::utm`), X east and Z south. That holds for the
//! landmarks' points of the feature file (`feature_file::Landmarks`), its parking rows, the
//! points and boxes written in `landmarks` and `cefalu`, and the old village's box in
//! `street`. A bake is not in those metres but in its level-5 cell's frame
//! (`geo::Tangent::cells`), some 90 km from its own middle; one in a frame of its own area
//! (format v10) is not either: its X is true east at its point, turned about half a degree
//! against the UTM grid at the coast road, and its metres are true ones, not the grid's; so
//! a point written in the scene's metres would land up to about 100 m off at the ends of
//! the road.
//!
//! [`HandFrame`] carries a point between the two: scene metres -> UTM -> latitude and
//! longitude -> the world frame, and back. Where the two frames are the same
//! every point, heading and record is returned untouched (the same bytes as before).
//!
//! The landmark code runs in the scene's metres throughout: it reads the bake's terrain
//! through [`Hand`], which takes its points in scene metres and answers in them, and what it
//! makes is carried into the bake's frame afterwards, point by point (`*_to_bake`). A box,
//! a grid of samples or a rectangle drawn there keeps its shape on the ground: each of its
//! points goes to its own place, so a rectangle comes out as the same rectangle on the
//! earth, turned with the frame (its sides change length by the grid's scale against true
//! metres, 0.3 parts in a thousand at the coast road). Headings (a ridge, a prop's yaw, a
//! road's normal) are turned by the frames' angle at their point.

use super::input::Way;
use super::line::P2;
use crate::format::{Building, Island, Line3, Paint, Place, Prop, RoadSample, Tree, Wall};
use crate::geo::LocalFrame;
use crate::terrain::{Hit, SceneTerrain, MAX_HITS};
use std::borrow::Cow;

/// The scene's own metres (`hand`) and the bake's frame (`bake`).
#[derive(Clone, Copy, Debug)]
pub struct HandFrame {
    hand: LocalFrame,
    bake: LocalFrame,
    same: bool,
}

impl HandFrame {
    pub fn new(hand: LocalFrame, bake: LocalFrame) -> HandFrame {
        HandFrame {
            hand,
            bake,
            same: hand == bake,
        }
    }

    /// A bake in the scene's own metres: nothing to carry.
    pub fn same(frame: LocalFrame) -> HandFrame {
        HandFrame::new(frame, frame)
    }

    pub fn is_same(&self) -> bool {
        self.same
    }

    /// A point in scene metres to the bake's frame.
    pub fn to_bake(&self, p: P2) -> P2 {
        if self.same {
            return p;
        }
        self.bake.to_local(self.hand.to_utm(p))
    }

    /// A point of the bake's frame to scene metres.
    pub fn to_hand(&self, p: P2) -> P2 {
        if self.same {
            return p;
        }
        self.hand.to_local(self.bake.to_utm(p))
    }

    /// A direction (radians from +X towards +Z) at `p` (scene metres) in the bake's frame.
    pub fn angle_to_bake(&self, p: P2, a: f64) -> f64 {
        if self.same {
            return a;
        }
        turn(|q| self.to_bake(q), p, a)
    }

    /// A direction (radians from +X towards +Z) at `p` (the bake's frame) in scene metres.
    pub fn angle_to_hand(&self, p: P2, a: f64) -> f64 {
        if self.same {
            return a;
        }
        turn(|q| self.to_hand(q), p, a)
    }

    /// A yaw (game convention: 0 = +X, positive towards -Z) at `p` (scene metres) in the
    /// bake's frame.
    pub fn yaw_to_bake(&self, p: P2, yaw: f64) -> f64 {
        if self.same {
            return yaw;
        }
        -self.angle_to_bake(p, -yaw)
    }

    /// A yaw at `p` (the bake's frame) in scene metres.
    pub fn yaw_to_hand(&self, p: P2, yaw: f64) -> f64 {
        if self.same {
            return yaw;
        }
        -self.angle_to_hand(p, -yaw)
    }

    pub fn pts_to_bake(&self, pts: &[P2]) -> Vec<P2> {
        pts.iter().map(|&p| self.to_bake(p)).collect()
    }

    pub fn pts_to_hand(&self, pts: &[P2]) -> Vec<P2> {
        pts.iter().map(|&p| self.to_hand(p)).collect()
    }

    // --- Records, both ways. In a plain bake each is returned as it is.

    fn building(&self, b: &mut Building, f: &dyn Fn(P2) -> P2, angle: &dyn Fn(P2, f64) -> f64) {
        let c = centre(&b.pts);
        b.ridge = angle(c, b.ridge);
        b.pts.iter_mut().for_each(|p| *p = f(*p));
    }

    pub fn buildings_to_bake(&self, v: &mut [Building]) {
        if !self.same {
            v.iter_mut().for_each(|b| {
                self.building(b, &|p| self.to_bake(p), &|p, a| self.angle_to_bake(p, a))
            });
        }
    }

    pub fn buildings_to_hand(&self, v: &mut [Building]) {
        if !self.same {
            v.iter_mut().for_each(|b| {
                self.building(b, &|p| self.to_hand(p), &|p, a| self.angle_to_hand(p, a))
            });
        }
    }

    pub fn walls_to_bake(&self, v: &mut [Wall]) {
        if !self.same {
            v.iter_mut()
                .for_each(|w| w.pts.iter_mut().for_each(|p| *p = self.to_bake(*p)));
        }
    }

    pub fn walls_to_hand(&self, v: &mut [Wall]) {
        if !self.same {
            v.iter_mut()
                .for_each(|w| w.pts.iter_mut().for_each(|p| *p = self.to_hand(*p)));
        }
    }

    pub fn islands_to_bake(&self, v: &mut [Island]) {
        if !self.same {
            v.iter_mut()
                .for_each(|i| i.pts.iter_mut().for_each(|p| *p = self.to_bake(*p)));
        }
    }

    pub fn islands_to_hand(&self, v: &mut [Island]) {
        if !self.same {
            v.iter_mut()
                .for_each(|i| i.pts.iter_mut().for_each(|p| *p = self.to_hand(*p)));
        }
    }

    pub fn paint_to_bake(&self, v: &mut [Paint]) {
        if !self.same {
            v.iter_mut()
                .for_each(|w| w.pts.iter_mut().for_each(|p| *p = self.to_bake(*p)));
        }
    }

    pub fn props_to_bake(&self, v: &mut [Prop]) {
        if !self.same {
            for pr in v.iter_mut() {
                let h = [pr.p[0], pr.p[2]];
                pr.yaw = self.yaw_to_bake(h, pr.yaw);
                let q = self.to_bake(h);
                pr.p = [q[0], pr.p[1], q[1]];
            }
        }
    }

    pub fn trees_to_bake(&self, v: &mut [Tree]) {
        if !self.same {
            for t in v.iter_mut() {
                let q = self.to_bake([t.p[0] as f64, t.p[2] as f64]);
                t.p = [q[0] as f32, t.p[1], q[1] as f32];
            }
        }
    }

    /// The trees as scene metres (a copy).
    pub fn trees_to_hand(&self, v: &[Tree]) -> Vec<Tree> {
        let mut v = v.to_vec();
        if !self.same {
            for t in v.iter_mut() {
                let q = self.to_hand([t.p[0] as f64, t.p[2] as f64]);
                t.p = [q[0] as f32, t.p[1], q[1] as f32];
            }
        }
        v
    }

    /// Runs `f` on the trees in scene metres: the trees there before keep their places
    /// (only what `f` changes in them besides the place is taken over: no round trip
    /// through single precision), the ones it adds are carried to the bake's frame.
    pub fn with_trees_in_hand<R>(
        &self,
        trees: &mut Vec<Tree>,
        f: impl FnOnce(&mut Vec<Tree>) -> R,
    ) -> R {
        if self.same {
            return f(trees);
        }
        let n = trees.len();
        let mut h = self.trees_to_hand(trees);
        let r = f(&mut h);
        for (t, ht) in trees.iter_mut().zip(&h) {
            *t = Tree { p: t.p, ..*ht };
        }
        let mut added = h.split_off(n);
        self.trees_to_bake(&mut added);
        trees.extend(added);
        r
    }

    /// The lines (x, y, z) as scene metres (borrowed when there is nothing to carry).
    pub fn lines_in_hand<'v>(&self, v: &'v [Line3]) -> Cow<'v, [Line3]> {
        if self.same {
            return Cow::Borrowed(v);
        }
        Cow::Owned(
            v.iter()
                .map(|l| Line3 {
                    pts: l
                        .pts
                        .iter()
                        .map(|p| {
                            let q = self.to_hand([p[0], p[2]]);
                            [q[0], p[1], q[1]]
                        })
                        .collect(),
                })
                .collect(),
        )
    }

    /// The walls as scene metres (borrowed when there is nothing to carry).
    pub fn walls_in_hand<'v>(&self, v: &'v [Wall]) -> Cow<'v, [Wall]> {
        if self.same {
            return Cow::Borrowed(v);
        }
        let mut w = v.to_vec();
        self.walls_to_hand(&mut w);
        Cow::Owned(w)
    }

    /// The buildings as scene metres (borrowed when there is nothing to carry).
    pub fn buildings_in_hand<'v>(&self, v: &'v [Building]) -> Cow<'v, [Building]> {
        if self.same {
            return Cow::Borrowed(v);
        }
        let mut b = v.to_vec();
        self.buildings_to_hand(&mut b);
        Cow::Owned(b)
    }

    pub fn places_to_bake(&self, v: &mut [Place]) {
        if !self.same {
            for pl in v.iter_mut() {
                pl.p = self.to_bake(pl.p);
                if let Some(s) = pl.start.as_mut() {
                    let q = self.to_bake([s[0], s[1]]);
                    *s = [q[0], q[1], self.yaw_to_bake([s[0], s[1]], s[2])];
                }
            }
        }
    }

    pub fn ways_to_bake(&self, v: &mut [Way]) {
        if !self.same {
            v.iter_mut()
                .for_each(|w| w.pts.iter_mut().for_each(|p| *p = self.to_bake(*p)));
        }
    }
}

/// A direction `a` at `p` carried by `f`: the bearing of the image of a 1 m step along it.
fn turn(f: impl Fn(P2) -> P2, p: P2, a: f64) -> f64 {
    let (q0, q1) = (f(p), f([p[0] + a.cos(), p[1] + a.sin()]));
    (q1[1] - q0[1]).atan2(q1[0] - q0[0])
}

fn centre(pts: &[P2]) -> P2 {
    let n = pts.len().max(1) as f64;
    [
        pts.iter().map(|p| p[0]).sum::<f64>() / n,
        pts.iter().map(|p| p[1]).sum::<f64>() / n,
    ]
}

/// The bake's terrain seen from the scene's own metres: the same questions as
/// [`SceneTerrain`]'s, points given and returned in scene metres, headings turned.
pub struct Hand<'a> {
    pub t: &'a SceneTerrain,
    pub f: &'a HandFrame,
}

impl<'a> Hand<'a> {
    pub fn new(t: &'a SceneTerrain, f: &'a HandFrame) -> Hand<'a> {
        Hand { t, f }
    }

    fn at(&self, x: f64, z: f64) -> P2 {
        self.f.to_bake([x, z])
    }

    pub fn top(&self, x: f64, z: f64) -> f64 {
        let q = self.at(x, z);
        self.t.top(q[0], q[1])
    }

    pub fn formation_gap(&self, x: f64, z: f64) -> f64 {
        let q = self.at(x, z);
        self.t.formation_gap(q[0], q[1])
    }

    pub fn sea_level(&self) -> f64 {
        self.t.sea_level()
    }

    /// The roads at a point (their stations and lateral offsets: lengths, the same in
    /// both frames to the grid's scale).
    pub fn hits(&self, x: f64, z: f64) -> [Option<Hit>; MAX_HITS] {
        let q = self.at(x, z);
        self.t.hits(q[0], q[1])
    }

    pub fn road_count(&self) -> usize {
        self.t.road_count()
    }

    /// (s, lateral offset, heading) as `SceneTerrain::nearest_on`, the heading in scene
    /// metres.
    pub fn nearest_on(&self, ri: usize, x: f64, z: f64) -> Option<(f64, f64, f64)> {
        let q = self.at(x, z);
        self.t
            .nearest_on(ri, q[0], q[1])
            .map(|(s, d, yaw)| (s, d, self.f.yaw_to_hand(q, yaw)))
    }

    pub fn nearest_section(&self, x: f64, z: f64) -> Option<(usize, f64, f64, f64)> {
        let q = self.at(x, z);
        self.t
            .nearest_section(q[0], q[1])
            .map(|(ri, s, d, yaw)| (ri, s, d, self.f.yaw_to_hand(q, yaw)))
    }

    /// The plan point of road `road` at (s, d).
    pub fn road_xy(&self, road: usize, s: f64, d: f64) -> P2 {
        self.road_point(road, s, d).0
    }

    /// (point, heading, level) as `SceneTerrain::road_point`, point and heading in scene
    /// metres.
    pub fn road_point(&self, road: usize, s: f64, d: f64) -> (P2, f64, f64) {
        let (p, yaw, y) = self.t.road_point(road, s, d);
        (self.f.to_hand(p), self.f.yaw_to_hand(p, yaw), y)
    }

    /// A road's samples, their points and normals in scene metres.
    pub fn samples(&self, road: usize) -> Cow<'a, [RoadSample]> {
        let ss = self.t.samples(road);
        if self.f.is_same() {
            return Cow::Borrowed(ss);
        }
        Cow::Owned(
            ss.iter()
                .map(|s| {
                    let a = self.f.angle_to_hand(s.p, s.n[1].atan2(s.n[0]));
                    RoadSample {
                        p: self.f.to_hand(s.p),
                        n: [a.cos(), a.sin()],
                        ..*s
                    }
                })
                .collect(),
        )
    }

    /// Whether `p` lies on the terrain grid, `margin` in from its edges.
    pub fn reaches(&self, p: P2, margin: f64) -> bool {
        let g = self.t.grid();
        let q = self.f.to_bake(p);
        q[0] > g.x0 + margin
            && q[0] < g.x_max() - margin
            && q[1] > g.z0 + margin
            && q[1] < g.z_max() - margin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coast() -> HandFrame {
        // (the coast road's scene metres and its world frame, as `m7-bake --world tusa-cefalu`)
        let hand = LocalFrame::utm([424250.78983527434, 4208385.456292882], 33);
        HandFrame::new(hand, LocalFrame::tangent(38.02, 14.137, 33))
    }

    #[test]
    fn same_frame_is_untouched() {
        let f = HandFrame::same(LocalFrame::utm([424250.79, 4208385.46], 33));
        for p in [[9939.0, 1085.5], [-10002.3, -2291.0], [0.1, -0.2]] {
            assert_eq!(f.to_bake(p), p);
            assert_eq!(f.to_hand(p), p);
            assert_eq!(f.angle_to_bake(p, 0.3), 0.3);
            assert_eq!(f.yaw_to_bake(p, -1.2), -1.2);
        }
    }

    #[test]
    fn coast_road_round_trip_and_turn() {
        let f = coast();
        for p in [[9939.0, 1085.5], [-10002.3, -2291.0], [6338.8, 653.0]] {
            let q = f.to_bake(p);
            let r = f.to_hand(q);
            assert!(
                (r[0] - p[0]).abs() < 1e-6 && (r[1] - p[1]).abs() < 1e-6,
                "{p:?} -> {q:?} -> {r:?}"
            );
            // (the same place on the earth)
            let a = f.hand.local_to_latlon(p);
            let b = f.bake.local_to_latlon(q);
            assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
        }
        // The grid is turned about half a degree against true north there (the meridian
        // convergence at 14.137 E, 0.86 degrees west of zone 33's central meridian, 38 N:
        // 0.863 sin 38.02 = 0.53 degrees), and a 10 km point lands about 93 m off.
        let p = [10000.0, 0.0];
        let turned = f.angle_to_bake(p, 0.0).to_degrees();
        assert!((turned.abs() - 0.53).abs() < 0.02, "{turned}");
        let q = f.to_bake(p);
        let off = (q[0] - p[0]).hypot(q[1] - p[1]);
        assert!((85.0..100.0).contains(&off), "{off}");
        // Yaw and angle agree (yaw = -angle).
        assert!((f.yaw_to_bake(p, 0.4) + f.angle_to_bake(p, -0.4)).abs() < 1e-12);
    }
}
