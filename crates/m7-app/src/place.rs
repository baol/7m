//! The places a chunk of the scene is cut in, so that near a car it can be drawn finely and
//! farther off coarsely: a tree of three sizes, the whole chunk (256 m, or an S2 cell of
//! level 15), its quarters, and theirs, the bricks (`SIDE` a side: 64 m, or level 17). A view
//! (`choice`) draws a brick in the near detail when the car it follows is near it, and what
//! is left of the chunk in the mid detail: in bricks close by, so that what lies beside the
//! picture is not drawn with it, and farther off in the largest places that hold no near brick,
//! so that what is far costs one draw a chunk (`Chosen`).
//!
//! Each thing stands in one brick, the same in both details; the ground is cut along the
//! bricks' borders, with skirts under them that reach below either detail beside them.

use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use std::collections::BTreeMap;

/// How finely a place is drawn. What each builds: `road_view::low_geometry`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Detail {
    Near,
    Mid,
}

/// A chunk's bricks a side. 64 m, from the counts of 2026-12-23 (`docs/design.md`): the
/// largest that keeps `low` under its target of triangles with `high`'s detail at 50 m.
pub const SIDE: usize = 1 << LEVELS;
/// Halvings from the chunk to its bricks.
pub const LEVELS: u8 = 2;

/// A box on the ground [x0, x1, z0, z1] [m].
pub type Area = [f64; 4];

/// A place in one detail, on the entities that draw it.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Place {
    pub detail: Detail,
    pub area: Area,
    /// The places it is part of, the smallest first (none for a whole chunk).
    pub within: Vec<Area>,
}

impl Place {
    /// A whole chunk over `area`, in the mid detail.
    pub fn whole(area: Area) -> Place {
        Place { detail: Detail::Mid, area, within: Vec::new() }
    }
}

/// Mid places within this distance of the car are drawn in their bricks [m]: fewer triangles
/// outside the picture for more draws. From the counts of 2026-12-24 (`docs/design.md`); less
/// than `stream::CUT_AHEAD` beyond the near detail, so that the bricks are there.
pub const OPEN: f64 = 150.0;

/// The bricks a view draws near, and the places it draws in smaller ones (by their boxes,
/// whole metres). Taken from the places there are: a chunk not cut yet stays whole.
#[derive(Default, Debug)]
pub struct Chosen {
    near: HashSet<[i32; 4]>,
    open: HashSet<[i32; 4]>,
}

fn key(a: &Area) -> [i32; 4] {
    a.map(|v| v.round() as i32)
}

impl Chosen {
    /// `near(brick's box, whether it was near)`; `open(box)`: whether a mid place is drawn in
    /// smaller ones though it holds no near brick.
    pub fn next<'a>(&self, places: impl Iterator<Item = &'a Place>, near: impl Fn(Area, bool) -> bool, open: impl Fn(Area) -> bool) -> Chosen {
        let mut out = Chosen::default();
        for p in places {
            let Some(up) = p.within.first() else { continue };
            let split = match p.detail {
                Detail::Near => {
                    let near = near(p.area, self.near.contains(&key(&p.area)));
                    if near {
                        out.near.insert(key(&p.area));
                    }
                    near
                }
                Detail::Mid => open(*up),
            };
            if split {
                out.open.extend(p.within.iter().map(key));
            }
        }
        out
    }

    /// Whether the view draws `p`: over every spot exactly one place answers yes.
    pub fn shows(&self, p: &Place) -> bool {
        let near = self.near.contains(&key(&p.area));
        match p.detail {
            Detail::Near => near,
            Detail::Mid => !near && !self.open.contains(&key(&p.area)) && p.within.first().is_none_or(|a| self.open.contains(&key(a))),
        }
    }
}

/// The places below a chunk with what is drawn in each, given what each brick holds near and
/// mid, by its number (x, z) in the chunk. `area(levels, i, k)`: the box of the chunk's place
/// (i, k) so many halvings down.
pub fn tree<T: Clone>(area: impl Fn(u8, u32, u32) -> Area, near: BTreeMap<(u32, u32), Vec<T>>, mid: BTreeMap<(u32, u32), Vec<T>>) -> Vec<(Place, Vec<T>)> {
    let place = |detail, levels: u8, i: u32, k: u32| Place {
        detail,
        area: area(levels, i, k),
        within: (0..levels).rev().map(|l| area(l, i >> (levels - l), k >> (levels - l))).collect(),
    };
    let mut out: Vec<(Place, Vec<T>)> = near.into_iter().map(|((i, k), t)| (place(Detail::Near, LEVELS, i, k), t)).collect();
    for levels in 1..=LEVELS {
        let mut at: BTreeMap<(u32, u32), Vec<T>> = BTreeMap::new();
        for ((i, k), t) in &mid {
            at.entry((i >> (LEVELS - levels), k >> (LEVELS - levels))).or_default().extend(t.iter().cloned());
        }
        out.extend(at.into_iter().map(|((i, k), t)| (place(Detail::Mid, levels, i, k), t)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every brick is in the tree near, mid, and in its quarter's mid.
    #[test]
    fn the_tree_holds_every_brick_in_each_size() {
        let area = |l: u8, i: u32, k: u32| {
            let s = 256.0 / (1 << l) as f64;
            [i as f64 * s, (i + 1) as f64 * s, k as f64 * s, (k + 1) as f64 * s]
        };
        let bricks: BTreeMap<(u32, u32), Vec<u32>> = (0..16).map(|n| ((n % 4, n / 4), vec![n])).collect();
        let t = tree(area, bricks.clone(), bricks);
        assert_eq!(t.len(), 16 + 4 + 16);
        for (p, held) in &t {
            for n in held {
                let c = [(n % 4) as f64 * 64.0 + 32.0, (n / 4) as f64 * 64.0 + 32.0];
                for a in p.within.iter().chain([&p.area]) {
                    assert!(c[0] > a[0] && c[0] < a[1] && c[1] > a[2] && c[1] < a[3]);
                }
            }
            assert_eq!(held.len(), if p.within.len() == 1 { 4 } else { 1 });
            assert_eq!(p.within.last(), Some(&[0.0, 256.0, 0.0, 256.0]));
        }
    }
}
