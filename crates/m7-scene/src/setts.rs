//! Stone setts laid in fans: which stone lies at a place and how high its top is.
//!
//! One description of a paving of small granite setts, read by the terrain (the height a
//! tyre meets), by the picture (the pattern drawn on stone streets) and by the sound (the
//! pitch of the stones' rumble). A place is (d, s): metres across and along the paving;
//! who lays the paving on a street or a square says what d and s are there
//! (`SceneTerrain::sett_place`).
//!
//! # The laying
//!
//! Fans in bays `FAN_CHORD` wide across the paving. In a bay every row of stones is the
//! same arc of a circle (its chord the bay's width, its rise `FAN_RISE`), one row
//! `PITCH` further along than the one before, so rows meet their neighbours' in a cusp on
//! the bays' edges. Along a row the stones are cut at places of their own (each row has
//! its own stagger, each cut its own shift), so no joint runs on through the rows.
//!
//! # Figures and their basis
//!
//! - `PITCH` 0.10 m, a stone of 0.09 m: the published size class of small setts (8 to
//!   10 cm), with its joint.
//! - `JOINT` 0.010 m: published joint widths for small setts, 6 to 10 mm; in the look
//!   reference a joint is about a ninth of a pitch, by proportion.
//! - `FAN_CHORD` 1.2 m, `FAN_RISE` 0.25 m: published laying dimensions of segmental fans
//!   (three fans across 3 to 4 m, rise 24 to 27 cm).
//! - `JOINT_DEPTH` 0.006 m: **estimate** from the look reference (joints filled to just
//!   under the stones' tops).
//! - `CROWN` 0.003 m: **estimate** (cleft tops, worn round).
//! - `ARRIS` 0.006 m: **estimate** (a stone's edge worn to a quarter circle as deep as the
//!   joint; a fifth of a small stone's side at most).
//! - `LIPPING` 0.002 m: **estimate** of how far neighbouring stones' tops stand apart; no
//!   laying tolerance has been read yet.
//! - `FELT_OVER` 0.033 m: the spacing of a tyre's contact rays (`m7-physics`, `car.rs`),
//!   a figure of the model, not of the paving.
//!
//! # Simplifications
//!
//! - Rows are the same arc moved along, not circles about one centre, so a row is thinner
//!   towards a bay's edge (0.07 m at the cusp), as hand-laid fans are, by the arc's slope
//!   rather than by a mason's choice of stones.
//! - A stone's sides within a row lie along the street, not square to the arc.
//! - A stone's top is a paraboloid and its level one figure: no tilt, no cleft texture.
//! - The pattern repeats every `TILE` (four bays, 48 rows): the same 2,456 stones again.

use std::sync::OnceLock;

/// Row spacing along the paving [m], and the width of a joint [m].
pub const PITCH: f64 = 0.10;
pub const JOINT: f64 = 0.010;
/// A fan's bay: its width across the paving [m] and the rise of its rows' arc [m].
pub const FAN_CHORD: f64 = 1.2;
pub const FAN_RISE: f64 = 0.25;
/// Depth of the joints' bed below the stones' tops [m] (estimate).
pub const JOINT_DEPTH: f64 = 0.006;
/// How far a stone's top falls from its middle to its edge [m] (estimate).
pub const CROWN: f64 = 0.003;
/// Width of a stone's rounded edge [m] (estimate).
pub const ARRIS: f64 = 0.006;
/// The most two neighbouring stones' tops stand apart [m] (estimate).
pub const LIPPING: f64 = 0.002;
/// Bays and rows in one period of the pattern, and the period [m].
pub const BAYS: i64 = 4;
pub const ROWS: i64 = 48;
pub const TILE: [f64; 2] = [BAYS as f64 * FAN_CHORD, ROWS as f64 * PITCH];
/// A tyre's contact rays stand this far apart [m]: `felt` is `height` averaged over it.
pub const FELT_OVER: f64 = 0.033;

/// Stones a row is cut into across one bay (the arc's length over `PITCH`).
const CUTS: i64 = 13;
/// How far a cut is shifted from its even place, as a share of a stone's length.
const CUT_SHIFT: f64 = 0.12;

/// The stone at a place: its cell (bay, row, stone along the row), two seeds in 0..1 for
/// its tone, and how far the surface lies below the level of this stone's top there [m]
/// (0 at its middle, `JOINT_DEPTH` in a joint).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stone {
    pub cell: [i64; 3],
    pub tone: [f64; 2],
    pub below: f64,
}

/// Radius of the rows' arc [m], from its chord and rise.
#[inline]
fn radius() -> f64 {
    (FAN_CHORD * FAN_CHORD / 4.0 + FAN_RISE * FAN_RISE) / (2.0 * FAN_RISE)
}

/// How far along the paving a row's arc lies at `d` across, against the bays' edges [m]:
/// 0 on a bay's edge, `FAN_RISE` at its middle.
#[inline]
pub fn arc(d: f64) -> f64 {
    let u = d.rem_euclid(FAN_CHORD) - FAN_CHORD / 2.0;
    let r = radius();
    (r * r - u * u).sqrt() - (r - FAN_RISE)
}

/// A number in 0..1 of a cell and a salt (an integer hash of our own: multiply, shift, xor).
#[inline]
fn seed(bay: i64, row: i64, k: i64, salt: u64) -> f64 {
    let mut h = (bay.rem_euclid(BAYS) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (row.rem_euclid(ROWS) as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ ((k + 64) as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^= h >> 32;
    h = h.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^= h >> 29;
    h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 32;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// The `k`-th cut of a row across its bay, as a place across the bay from its middle [m].
/// Rows take turns starting on a whole stone and on one and a half (the long stones lie
/// at the bays' edges, where a row is thinnest); cuts before the first and after the last
/// are the bay's edges.
#[inline]
fn cut(bay: i64, row: i64, k: i64) -> f64 {
    let half = row.rem_euclid(2) == 1;
    if k < 1 {
        return -FAN_CHORD / 2.0;
    }
    if k > CUTS - if half { 2 } else { 1 } {
        return FAN_CHORD / 2.0;
    }
    let r = radius();
    let len = 2.0 * r * (FAN_CHORD / (2.0 * r)).asin();
    let shift = (seed(bay, row, k, 1) - 0.5) * 2.0 * CUT_SHIFT;
    let along = (k as f64 + if half { 0.5 } else { 0.0 } + shift) / CUTS as f64 - 0.5;
    r * (along * len / r).sin()
}

/// The stone at (d across, s along) [m], and the share of the way from its top down to
/// the joints' bed there (0 on the stone, 1 in a joint).
fn lay(d: f64, s: f64) -> (Stone, f64) {
    let bay = (d / FAN_CHORD).floor() as i64;
    let u = d - (bay as f64 + 0.5) * FAN_CHORD;
    let r = radius();
    let cos = (1.0 - u * u / (r * r)).sqrt();
    let v = s - (r * cos - (r - FAN_RISE));
    let row = (v / PITCH).floor() as i64;
    let fv = v - row as f64 * PITCH;
    // The stone along the row: the cuts on both sides of u.
    let len = 2.0 * r * (FAN_CHORD / (2.0 * r)).asin();
    let half = row.rem_euclid(2) == 1;
    let at = ((u / r).asin() * r / len + 0.5) * CUTS as f64 - if half { 0.5 } else { 0.0 };
    let mut k = at.floor() as i64;
    if u < cut(bay, row, k) {
        k -= 1;
    } else if u >= cut(bay, row, k + 1) {
        k += 1;
    }
    let k = k.clamp(0, CUTS - if half { 2 } else { 1 });
    let (u0, u1) = (cut(bay, row, k), cut(bay, row, k + 1));
    // Distance to the nearest joint's middle: the rows' joints square to the arc, the cuts
    // across the paving.
    let g = (fv.min(PITCH - fv) * cos).min((u - u0).min(u1 - u));
    let (nu, nv) = (2.0 * (u - u0) / (u1 - u0) - 1.0, 2.0 * fv / PITCH - 1.0);
    let top = CROWN * (nu * nu + nv * nv).min(1.0);
    // The rounded edge: a quarter circle from the joint's bed up to the top.
    // (a small stone's is narrower: a fifth of its smaller side at most).
    let side = ((u1 - u0).min(PITCH * cos) - JOINT).max(0.0);
    let t = ((g - JOINT / 2.0) / ARRIS.min(side / 5.0).max(1e-6)).clamp(0.0, 1.0);
    let w = 1.0 - (1.0 - (1.0 - t) * (1.0 - t)).sqrt();
    let stone = Stone {
        cell: [bay, row, k],
        tone: [seed(bay, row, k, 2), seed(bay, row, k, 3)],
        below: top + (JOINT_DEPTH - top) * w,
    };
    (stone, w)
}

/// The stone at (d across, s along) [m].
pub fn stone(d: f64, s: f64) -> Stone {
    lay(d, s).0
}

/// Height of the surface against the level the stones' tops are laid to [m]: each stone
/// stands up to half of `LIPPING` above or below it; the joints' bed is level.
pub fn height(d: f64, s: f64) -> f64 {
    let (st, w) = lay(d, s);
    let lip = (seed(st.cell[0], st.cell[1], st.cell[2], 4) - 0.5) * LIPPING;
    -st.below + lip * (1.0 - w)
}

/// Samples of the felt tile across one period, each way (a 6.25 mm grid).
const FELT_N: usize = 768;
/// `height` is sampled this many times finer and averaged over `FELT_OVER`.
const FELT_FINE: usize = 2;

fn felt_tile() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| {
        let n = FELT_N * FELT_FINE;
        let step = TILE[0] / n as f64;
        debug_assert!((TILE[0] - TILE[1]).abs() < 1e-12);
        let fine: Vec<f64> = (0..n * n).map(|i| height((i % n) as f64 * step, (i / n) as f64 * step)).collect();
        // A box of `FELT_OVER` about each sample, each way: every fine sample weighs by the
        // share of its own cell the box covers.
        let half = FELT_OVER / 2.0 / step;
        let reach = (half + 0.5).ceil() as i64;
        let weights: Vec<f64> = (-reach..=reach)
            .map(|k| ((k as f64 + 0.5).min(half) - (k as f64 - 0.5).max(-half)).max(0.0) / (2.0 * half))
            .collect();
        let blur = |src: &[f64], stride: usize, other: usize| -> Vec<f64> {
            let mut out = vec![0.0; n * n];
            for line in 0..n {
                for i in 0..n {
                    let mut sum = 0.0;
                    for (k, w) in weights.iter().enumerate() {
                        let at = (i + n + k - reach as usize) % n;
                        sum += w * src[line * other + at * stride];
                    }
                    out[line * other + i * stride] = sum;
                }
            }
            out
        };
        let a = blur(&fine, 1, n);
        let b = blur(&a, n, 1);
        (0..FELT_N * FELT_N).map(|i| b[(i / FELT_N) * FELT_FINE * n + (i % FELT_N) * FELT_FINE] as f32).collect()
    })
}

/// Samples of the felt tile per metre, each way.
pub const FELT_PER_M: f64 = FELT_N as f64 / TILE[0];

/// `height` averaged over `FELT_OVER` each way: what a tyre's contact rays, that far
/// apart, resolve of the stones (their joints would otherwise fall between the rays or on
/// them by chance). From a tile of one period made once, on a 6.25 mm grid.
#[inline]
pub fn felt(d: f64, s: f64) -> f64 {
    felt_samples(d * FELT_PER_M, s * FELT_PER_M)
}

/// `felt` at a place given in the tile's samples (metres times `FELT_PER_M`). (The tyres
/// read this some 1,600 times a physics step: no division and no library call in it.
/// The whole part is taken by conversion, one less below a negative: `floor` is a
/// library call where the processor's own rounding is not assumed, as on an x86-64 build
/// for any processor.)
#[inline]
pub fn felt_samples(a: f64, b: f64) -> f64 {
    let t = felt_tile();
    let whole = |v: f64| {
        let w = v as i64;
        w - (w as f64 > v) as i64
    };
    let (ai, bi) = (whole(a), whole(b));
    let (af, bf) = (ai as f64, bi as f64);
    let (i, j) = (ai.rem_euclid(FELT_N as i64) as usize, bi.rem_euclid(FELT_N as i64) as usize);
    let (fa, fb) = (a - af, b - bf);
    let (i1, j1) = (if i + 1 == FELT_N { 0 } else { i + 1 }, if j + 1 == FELT_N { 0 } else { j + 1 });
    let p = |i: usize, j: usize| t[j * FELT_N + i] as f64;
    (p(i, j) * (1.0 - fa) + p(i1, j) * fa) * (1.0 - fb) + (p(i, j1) * (1.0 - fa) + p(i1, j1) * fa) * fb
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a point lies in a joint (the surface at the joints' bed).
    fn in_joint(d: f64, s: f64) -> bool {
        stone(d, s).below >= JOINT_DEPTH - 1e-9
    }

    #[test]
    fn every_point_has_one_stone() {
        // Along lines on a 5 mm grid over two tiles: the stone changes only across a joint,
        // and a joint always lies between two stones.
        let n = (2.0 * TILE[0] / 0.005) as usize;
        let mut changes = 0;
        for line in 0..n {
            for along in [false, true] {
                let at = |i: usize| {
                    let (a, b) = (line as f64 * 0.005 + 0.0013, i as f64 * 0.001);
                    if along { (a, b) } else { (b, a) }
                };
                if line % 40 != 0 {
                    continue;
                }
                let mut last = stone(at(0).0, at(0).1).cell;
                let mut joint_since = false;
                for i in 1..(2.0 * TILE[1] / 0.001) as usize {
                    let (d, s) = at(i);
                    let st = stone(d, s);
                    assert!(st.below >= 0.0 && st.below <= JOINT_DEPTH + 1e-12, "below {} at {d},{s}", st.below);
                    assert!(st.tone.iter().all(|t| (0.0..1.0).contains(t)));
                    if in_joint(d, s) {
                        joint_since = true;
                    }
                    if st.cell != last {
                        assert!(joint_since, "stone changed with no joint at {d},{s}");
                        changes += 1;
                        last = st.cell;
                        joint_since = in_joint(d, s);
                    } else if !in_joint(d, s) {
                        joint_since = false;
                    }
                }
            }
        }
        assert!(changes > 2000, "only {changes} stones crossed");
    }

    #[test]
    fn joints_as_stated() {
        // Across rows near a fan's middle (where rows lie square to the street): the joint
        // between two rows is JOINT wide, measured along the street.
        let (mut seen, mut lo, mut hi) = (0, f64::MAX, 0.0f64);
        let mut i = 0u64;
        while seen < 2000 {
            i += 1;
            let bay = (i % 4) as f64;
            let d = (bay + 0.5) * FAN_CHORD + ((i * 37 % 100) as f64 - 50.0) * 0.001;
            let row = (i * 13 % 48) as f64;
            let s0 = FAN_RISE + row * PITCH;
            // From one row's middle to the next: one joint is crossed.
            let step = 0.00025;
            let mid = |k: f64| s0 + (k + 0.5) * PITCH - (FAN_RISE - arc(d));
            if in_joint(d, mid(0.0)) || in_joint(d, mid(1.0)) {
                continue;
            }
            let mut w = 0.0;
            let mut s = mid(0.0);
            while s < mid(1.0) {
                if in_joint(d, s) {
                    w += step;
                }
                s += step;
            }
            lo = lo.min(w);
            hi = hi.max(w);
            seen += 1;
        }
        println!("joint width across rows: {:.2} to {:.2} mm", lo * 1e3, hi * 1e3);
        assert!(lo > JOINT - 0.003 && hi < JOINT + 0.003, "{lo} {hi}");
    }

    #[test]
    fn tile_repeats() {
        let mut k = 0x1234_5678_9abc_def1u64;
        let mut rnd = || {
            k ^= k << 13;
            k ^= k >> 7;
            k ^= k << 17;
            (k >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..10_000 {
            let (d, s) = (rnd() * 20.0 - 10.0, rnd() * 20.0 - 10.0);
            let a = stone(d, s);
            for (b, shift) in [(stone(d + TILE[0], s), [BAYS, 0]), (stone(d, s + TILE[1]), [0, ROWS])] {
                assert_eq!([a.cell[0] + shift[0], a.cell[1] + shift[1], a.cell[2]], b.cell, "at {d},{s}");
                assert_eq!(a.tone, b.tone);
                assert!((a.below - b.below).abs() < 1e-9, "at {d},{s}: {} {}", a.below, b.below);
            }
            assert!((height(d, s) - height(d + TILE[0], s + TILE[1])).abs() < 1e-9);
            assert!((felt(d, s) - felt(d - TILE[0], s + 3.0 * TILE[1])).abs() < 1e-6);
        }
    }

    #[test]
    fn lipping_within_bound() {
        // The level of a stone's top (its lipping) at its middle, against its neighbours'.
        let mut seen = std::collections::HashMap::new();
        let n = (TILE[0] / 0.005) as usize;
        for i in 0..n {
            for j in 0..n {
                let (d, s) = (i as f64 * 0.005, j as f64 * 0.005);
                let st = stone(d, s);
                let lip = height(d, s) + st.below;
                if st.below < JOINT_DEPTH - 1e-9 {
                    assert!(lip.abs() <= LIPPING / 2.0 + 1e-12);
                    // The stone's own level shows where it is highest.
                    let e = seen.entry(st.cell).or_insert((st.below, lip));
                    if st.below < e.0 {
                        *e = (st.below, lip);
                    }
                } else {
                    assert!(lip.abs() < 1e-8, "the joints' bed is level");
                }
            }
        }
        let levels: Vec<f64> = seen.values().map(|e| e.1).collect();
        let worst = levels.iter().fold(0.0f64, |m, l| m.max(*l)) - levels.iter().fold(0.0f64, |m, l| m.min(*l));
        println!("{} stones in a tile, lipping up to {:.2} mm", seen.len(), worst * 1e3);
        assert!(seen.len() > 2000 && worst > LIPPING * 0.9);
    }

    #[test]
    fn height_is_continuous() {
        // No step in the surface: 0.2 mm apart it differs by less than the arris' steepest
        // slope allows (the joint's depth over a tenth of the arris).
        for i in 0..200_000 {
            let (d, s) = (i as f64 * 0.000_2, i as f64 * 0.000_137 + 0.3);
            let a = height(d, s);
            for (dd, ds) in [(0.0002, 0.0), (0.0, 0.0002)] {
                let b = height(d + dd, s + ds);
                assert!((a - b).abs() < 0.0012, "step of {} mm at {d},{s}", (a - b) * 1e3);
            }
        }
    }

    #[test]
    fn felt_is_the_height_averaged() {
        // What the tyre's rays resolve: against the plain average of `height` over the
        // rays' spacing, at points of the tile.
        let mut worst = 0.0f64;
        for i in 0..400 {
            let (d, s) = (i as f64 * 0.0531 + 0.007, i as f64 * 0.0377 + 0.011);
            let (mut sum, n) = (0.0, 33);
            for a in 0..n {
                for b in 0..n {
                    let o = |k: usize| ((k as f64 + 0.5) / n as f64 - 0.5) * FELT_OVER;
                    sum += height(d + o(a), s + o(b));
                }
            }
            worst = worst.max((felt(d, s) - sum / (n * n) as f64).abs());
        }
        println!("felt against the plain average: within {:.3} mm", worst * 1e3);
        assert!(worst < 0.000_25, "{worst}");
    }

    /// The whole part by conversion gives `felt_samples` what `floor` gave, to the bit,
    /// either side of zero and on whole numbers.
    #[test]
    fn felt_samples_whole_part_is_the_floor() {
        let by_floor = |a: f64, b: f64| {
            let t = felt_tile();
            let (af, bf) = (a.floor(), b.floor());
            let (i, j) = ((af as i64).rem_euclid(FELT_N as i64) as usize, (bf as i64).rem_euclid(FELT_N as i64) as usize);
            let (fa, fb) = (a - af, b - bf);
            let (i1, j1) = (if i + 1 == FELT_N { 0 } else { i + 1 }, if j + 1 == FELT_N { 0 } else { j + 1 });
            let p = |i: usize, j: usize| t[j * FELT_N + i] as f64;
            (p(i, j) * (1.0 - fa) + p(i1, j) * fa) * (1.0 - fb) + (p(i, j1) * (1.0 - fa) + p(i1, j1) * fa) * fb
        };
        let mut x = 0x5E77u64;
        let mut next = || {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        for k in 0..200_000 {
            let (mut a, mut b) = ((next() - 0.5) * 4.0e5, (next() - 0.5) * 4.0e5);
            if k % 7 == 0 {
                (a, b) = (a.round(), b.trunc());
            }
            assert_eq!(felt_samples(a, b).to_bits(), by_floor(a, b).to_bits(), "at ({a}, {b})");
        }
        for (a, b) in [(0.0, 0.0), (-0.0, 0.0), (-1.0, -768.0), (767.999, -0.001), (-1e-12, 1e-12)] {
            assert_eq!(felt_samples(a, b), by_floor(a, b), "at ({a}, {b})");
        }
    }

    #[test]
    fn felt_is_smooth_and_small() {
        let t0 = std::time::Instant::now();
        felt(0.0, 0.0);
        println!("the felt tile is made in {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
        let (mut lo, mut hi, mut step) = (f64::MAX, f64::MIN, 0.0f64);
        let n = (TILE[0] / 0.005) as usize;
        let (mut sum, mut sq) = (0.0, 0.0);
        for i in 0..n {
            for j in 0..n {
                let (d, s) = (i as f64 * 0.005, j as f64 * 0.005);
                let f = felt(d, s);
                lo = lo.min(f);
                hi = hi.max(f);
                sum += f;
                sq += f * f;
                step = step.max((felt(d + 0.005, s) - f).abs()).max((felt(d, s + 0.005) - f).abs());
            }
        }
        let m = sum / (n * n) as f64;
        let rms = (sq / (n * n) as f64 - m * m).sqrt();
        println!(
            "felt: {:.2} to {:.2} mm (peak to peak {:.2} mm, rms {:.2} mm), steepest {:.2} mm per 5 mm",
            lo * 1e3,
            hi * 1e3,
            (hi - lo) * 1e3,
            rms * 1e3,
            step * 1e3
        );
        // Regression bands around the figures the geometry gives (printed above).
        assert!(hi - lo > 0.002 && hi - lo < 0.008, "peak to peak {}", hi - lo);
        assert!(step < 0.0015, "step {step}");
        assert!(rms > 0.0004 && rms < 0.002, "rms {rms}");
    }
}
