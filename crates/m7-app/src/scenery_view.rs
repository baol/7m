//! What is left of the road scenes' scenery view: its mesh layers, the 2-D polygon helpers
//! the junction view uses, and the board lettering (`glyph`, `text_cols`). (The buildings
//! and walls are taken out of the one world trial until they can be put in the world
//! properly.)

use bevy::prelude::*;

/// Mesh layers (after the road view's terrain 0, road 1, rails 2, trees 3).
pub(crate) const LAYER_BUILDINGS: u8 = 4;
pub(crate) const LAYER_WALLS: u8 = 5;
/// Masonry faces of walls: drawn near the car only and casting no shadow (the plain face
/// 2 cm behind them, in `LAYER_WALLS`, casts the wall's shadow and shows beyond).
pub(crate) const LAYER_MASONRY: u8 = 14;

type P2 = [f64; 2];

// ---------------------------------------------------------------------------------------
// 2-D polygon helpers (rings counter-clockwise seen from above, not closed)
// ---------------------------------------------------------------------------------------

/// Twice the signed area (positive: counter-clockwise from above, i.e. +X towards -Z).
pub(crate) fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1])
}

pub(crate) fn area2(pts: &[P2]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| pts[i][1] * pts[(i + 1) % n][0] - pts[i][0] * pts[(i + 1) % n][1])
        .sum()
}

/// Sutherland-Hodgman: the part of a ring where `a x + b z + c <= 0`.
pub(crate) fn clip(pts: &[P2], h: [f64; 3]) -> Vec<P2> {
    let f = |p: P2| h[0] * p[0] + h[1] * p[1] + h[2];
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            out.push(p);
        }
        if (fp <= 0.0) != (fq <= 0.0) {
            let t = fp / (fp - fq);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-7);
    if out.len() > 1
        && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) < 1e-7
    {
        out.pop();
    }
    out
}

/// Ear-clipping triangulation of a simple ring (either orientation); falls back to a fan.
pub(crate) fn triangulate(pts: &[P2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let sign = if area2(pts) >= 0.0 { 1.0 } else { -1.0 };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut found = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if sign * orient(a, b, c) <= 1e-12 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                if j == ia || j == ib || j == ic {
                    return false;
                }
                let p = pts[j];
                sign * orient(a, b, p) >= 0.0
                    && sign * orient(b, c, p) >= 0.0
                    && sign * orient(c, a, p) >= 0.0
            });
            if blocked {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(k);
            found = true;
            break;
        }
        if !found {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    } else {
        for k in 1..idx.len().saturating_sub(1) {
            out.push([idx[0], idx[k], idx[k + 1]]);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// Buildings
// ---------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------
// Walls
// ---------------------------------------------------------------------------------------

/// The drawn top of wall `w` at its point `i`.

// ---------------------------------------------------------------------------------------
// Sign lettering: a 5 x 7 pixel font (capitals, digits, ' - . %), runs of pixels as quads
// ---------------------------------------------------------------------------------------

/// Rows top to bottom, bit 4 = leftmost pixel.
pub(crate) fn glyph(c: char) -> Option<[u8; 7]> {
    let c = match c {
        'à' | 'á' | 'À' => 'A',
        'è' | 'é' | 'È' | 'É' => 'E',
        'ì' | 'í' => 'I',
        'ò' | 'ó' => 'O',
        'ù' | 'ú' | 'Ù' => 'U',
        c => c.to_ascii_uppercase(),
    };
    Some(match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '\'' | '’' => [0x04, 0x04, 0x08, 0, 0, 0, 0],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        _ => return None,
    })
}

/// Width of `s` in font pixels (6 per character, less the last gap).
pub(crate) fn text_cols(s: &str) -> usize {
    (s.chars().count() * 6).saturating_sub(1)
}

// ---------------------------------------------------------------------------------------
// Props (Italian road signs, milestones)
// ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_covers_town_names() {
        for n in [
            "Cefalù",
            "Castel di Tusa",
            "Sant'Ambrogio",
            "Finale",
            "Pollina",
            "Milianni",
            "110",
            "Camping Lo Scoglio",
            "Torre Selichente",
        ] {
            assert!(n.chars().all(|c| c == ' ' || glyph(c).is_some()), "{n}");
        }
        assert_eq!(text_cols("50"), 11);
    }

    #[test]
    fn triangulates_concave_rings() {
        // An L-shaped footprint (counter-clockwise from above: +X towards -Z).
        let l = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, -4.0],
            [4.0, -4.0],
            [4.0, -10.0],
            [0.0, -10.0],
        ];
        assert!(area2(&l) > 0.0);
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let a: f64 = tris
            .iter()
            .map(|t| 0.5 * orient(l[t[0]], l[t[1]], l[t[2]]))
            .sum();
        assert!((a - 64.0).abs() < 1e-9, "area {a}");
        // Clip at x <= 5.
        let c = clip(&l, [1.0, 0.0, -5.0]);
        assert!((0.5 * area2(&c) - 44.0).abs() < 1e-9, "{}", 0.5 * area2(&c));
    }
}
