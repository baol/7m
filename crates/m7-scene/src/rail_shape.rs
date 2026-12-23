//! Shapes of the railway and its decks, kept from the old ground set for the picture: rail
//! and gauge sizes, mitred line normals, the rail decks' footprints and the stations'
//! tracks. Pure shapes: none of it fits anything to the ground.

use crate::format::{roof, scenery, Building, Scene, Scenery};

/// The rails' top above the bed's line [m].
pub const RAIL_TOP: f64 = crate::terrain::RAIL_TOP;
pub const RAIL_HALF_W: f64 = 0.04;

pub const GAUGE: f64 = 1.435;

pub const RAIL_OFF: f64 = 0.5 * GAUGE + RAIL_HALF_W;

/// Near a level crossing the bed is made in pieces this long, and where it reaches the
/// crossing road's asphalt its ballast and sleepers are cut across into pieces this wide
/// [m], so that where the bed leaves the road it rises to its own height within this of
/// the asphalt's edge (a choice, flagged: the road's crossfall leaves the asphalt up to
/// 13 cm under the rails' tops there; the smaller the piece, the steeper and closer to the
/// edge the rise, and the more triangles).
pub const XING_PIECE: f64 = 0.1;

/// At a level crossing the rails are flush with the road (the baker lays the road at the
/// rails' tops, `bake::railway`): every corner of the bed on the crossing road's asphalt
/// or within this of its edge [m] is held at or under the road there, and what is then
/// wholly at or under it is left out, so that over the asphalt the road alone is felt
/// (the rails' heads across it are a drawn mark, as paint is). Two pieces, so that every
/// piece reaching over the asphalt has all its corners held.
pub const XING_HOLD: f64 = 2.0 * XING_PIECE;

/// How far a railway bridge deck's parapet reaches in from the deck's edge [m] (the
/// picture's parapet, `structures_view::rail_bridge`: 0.35 m thick; kept, flagged).
pub const PARAPET: f64 = 0.35;

/// What a triangle of a slab is (`slab_segment`: `Part::Kerb`, `Part::Platform`; the
/// picture's colour). A paving triangle's third corner is the middle of its quad (the
/// picture's shade per quad).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlabFace {
    /// The strips along the slab's edges (`SlabLine::stone`): a kerb's kerbstones (and
    /// along a cut), a platform's pale edge.
    Stone,
    /// The paving between them.
    Paving,
    /// A long side's ramp, `FACE` wide inside the slab, down to its foot.
    Side,
    /// An end's ramp (the slab's ends, `FACE` beyond them; a cut across the slab, `FACE`
    /// inside what remains) and its corners.
    End,
}

/// A segment's left normal in plan (x, z), unit; zero for a segment without length.
fn normal(a: [f64; 3], b: [f64; 3]) -> [f64; 2] {
    let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
    let l = dx.hypot(dz);
    if l < 1e-9 {
        return [0.0, 0.0];
    }
    [-dz / l, dx / l]
}

/// Per point of a line, the vector (x, z) to offset its cross-section by: the segment's
/// unit normal at the ends, the mitre between two segments elsewhere (on the bisector,
/// scaled so that its component along either segment's normal is 1: the bed keeps its
/// width across both). A segment without length takes its neighbour's normal.
pub fn miters(pts: &[[f64; 3]]) -> Vec<[f64; 2]> {
    let n = pts.len();
    if n < 2 {
        return vec![[0.0, 0.0]; n];
    }
    let mut ns: Vec<[f64; 2]> = pts.windows(2).map(|w| normal(w[0], w[1])).collect();
    for i in 1..ns.len() {
        if ns[i] == [0.0, 0.0] {
            ns[i] = ns[i - 1];
        }
    }
    for i in (0..ns.len() - 1).rev() {
        if ns[i] == [0.0, 0.0] {
            ns[i] = ns[i + 1];
        }
    }
    (0..n)
        .map(|i| {
            if i == 0 {
                return ns[0];
            }
            if i == n - 1 {
                return ns[n - 2];
            }
            let (p, q) = (ns[i - 1], ns[i]);
            let c = 1.0 + p[0] * q[0] + p[1] * q[1];
            // (a turn of more than about 145 degrees: no mitre, the next segment's normal;
            // the scene's sharpest is 2 degrees)
            if c < 0.2 {
                return q;
            }
            [(p[0] + q[0]) / c, (p[1] + q[1]) / c]
        })
        .collect()
}

/// The railway's bridge decks (girder, arch and street decks) in plan: centre line and
/// half width.
pub fn rail_decks(scene: &Scene) -> Vec<(Vec<[f64; 2]>, f64)> {
    decks_of(&deck_records(scene))
}

/// The plans of deck records `recs` (`rail_decks`).
fn decks_of(recs: &[Scenery]) -> Vec<(Vec<[f64; 2]>, f64)> {
    recs.iter()
        .map(|s| (s.pts.iter().map(|p| [p[0], p[2]]).collect(), s.half))
        .collect()
}

/// Whether (x, z) lies on one of the railway's bridge decks (`rail_decks`, 1 m margin
/// across, not past its ends).
pub fn on_rail_deck(decks: &[(Vec<[f64; 2]>, f64)], x: f64, z: f64) -> bool {
    decks.iter().any(|(l, half)| {
        l.windows(2).any(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            if l2 < 1e-12 {
                return false;
            }
            let u = ((x - w[0][0]) * d[0] + (z - w[0][1]) * d[1]) / l2;
            (0.0..=1.0).contains(&u)
                && (x - w[0][0] - u * d[0]).hypot(z - w[0][1] - u * d[1]) < half + 1.0
        })
    })
}

/// Where along p(f), f in 0..1, the deck test `on` changes, approached from the side
/// that is on it: (last f on the deck, first f off it), by halving (24 times).
fn deck_edge(on: &dyn Fn(f64) -> bool, start_on: bool) -> (f64, f64) {
    let (mut lo, mut hi) = if start_on {
        (0.0f64, 1.0f64)
    } else {
        (1.0, 0.0)
    };
    for _ in 0..24 {
        let m = 0.5 * (lo + hi);
        if on(m) {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo, hi)
}

/// The part of segment a-b off the railway's bridge decks that has a bank (its centre
/// line): (from, to) as fractions along it, and where a segment running onto a deck is
/// cut, the cut's fraction (the bank stops `DECK_GAP` short of the deck's reach). `None`
/// when the whole segment is on a deck or both its ends are.
pub fn bank_span(
    decks: &[(Vec<[f64; 2]>, f64)],
    a: [f64; 3],
    b: [f64; 3],
) -> Option<(f64, f64, Option<f64>)> {
    let on = |f: f64| {
        let p = lerp3(a, b, f);
        on_rail_deck(decks, p[0], p[2])
    };
    match (on(0.0), on(1.0)) {
        (false, false) => Some((0.0, 1.0, None)),
        (true, true) => None,
        (a_on, _) => {
            let (lo, hi) = deck_edge(&on, a_on);
            let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2))
                .sqrt()
                .max(1e-6);
            let c = (hi + (hi - lo).signum() * DECK_GAP / len).clamp(0.0, 1.0);
            Some(if a_on {
                (c, 1.0, Some(c))
            } else {
                (0.0, c, Some(c))
            })
        }
    }
}

/// A station building (the baker gives `building=train_station` a hipped roof and the
/// stations' ochre, `bake::features::STATION`; Castel di Tusa's is cream).
pub fn is_station(b: &Building) -> bool {
    matches!(b.wall_rgb, [222, 176, 100] | [236, 226, 198]) && b.roof == roof::HIP
}

/// Mean of a footprint's points.
pub fn centre(pts: &[[f64; 2]]) -> [f64; 2] {
    let n = pts.len().max(1) as f64;
    [
        pts.iter().map(|p| p[0]).sum::<f64>() / n,
        pts.iter().map(|p| p[1]).sum::<f64>() / n,
    ]
}

/// The track's point nearest a station building `b` (line, point), if one lies within
/// `PLATFORM_REACH` of its footprint's centre (the platform's and the station's furniture's
/// track, `structures_view::station`).
pub fn station_track(scene: &Scene, b: &Building) -> Option<(usize, usize)> {
    let c = centre(&b.pts);
    let mut best = (f64::INFINITY, 0usize, 0usize);
    for (li, l) in scene.railway.iter().enumerate() {
        for (i, q) in l.pts.iter().enumerate() {
            let d = (q[0] - c[0]).hypot(q[2] - c[1]);
            if d < best.0 {
                best = (d, li, i);
            }
        }
    }
    (best.0 <= PLATFORM_REACH).then_some((best.1, best.2))
}

/// Whether line `o` continues line `l` end to end, the same track in another record: an end
/// of one within 1 mm of an end of the other (in plan and level), the two running on from
/// there in one direction (within about 8 degrees: cos 0.99). Both figures are chosen, not
/// derived (flagged): 1 mm because records split from one track share the point where they
/// meet, so their ends agree to rounding, while two tracks' centre lines lie about 4 m apart;
/// 8 degrees because a track bends by a degree or two between points a few metres apart on
/// its curves, while a track that ends where another ends and runs back beside it points the
/// other way. A second track that leaves at a switch from a point inside the line is not
/// excluded. One that starts at the line's very end and runs on within 8 degrees of it (a
/// switch at the record's end) counts as the line's own: harmless, as it runs on beyond that
/// end, so beyond the platform's end too, and never beside the platform.
#[doc(hidden)] // (public for the tests' own judge of another track, `other_track`)
pub fn continues(l: &[[f64; 3]], o: &[[f64; 3]]) -> bool {
    if l.len() < 2 || o.len() < 2 {
        return false;
    }
    // (each end and the direction from it into its line)
    let ends = |v: &[[f64; 3]]| {
        let n = v.len();
        [(v[0], v[1]), (v[n - 1], v[n - 2])].map(|(a, b)| {
            let d = [b[0] - a[0], b[2] - a[2]];
            let len = d[0].hypot(d[1]).max(1e-12);
            (a, [d[0] / len, d[1] / len])
        })
    };
    ends(l).iter().any(|(p, dp)| {
        ends(o).iter().any(|(q, dq)| {
            (p[0] - q[0]).hypot(p[2] - q[2]) < 1e-3
                && (p[1] - q[1]).abs() < 1e-3
                && dp[0] * dq[0] + dp[1] * dq[1] < -0.99
        })
    })
}
const DECK_GAP: f64 = 0.05;

const PLATFORM_REACH: f64 = 40.0;

/// The railway's bridge decks that carry a top (`rail_decks`' records: girder, arch and
/// street decks, two points or more), in the scene's order.
pub fn deck_records(scene: &Scene) -> Vec<Scenery> {
    scene
        .scenery
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                scenery::RAIL_GIRDER | scenery::RAIL_ARCH | scenery::RAIL_DECK
            ) && s.pts.len() >= 2
        })
        .cloned()
        .collect()
}

#[inline]
fn lerp3(a: [f64; 3], b: [f64; 3], f: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * f,
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
    ]
}
