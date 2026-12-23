//! The fan of a cut part starts from the middle of its outline.

use super::*;

/// A corner listed twice or three times (a cut part's corners are, where a cut meets one)
/// leaves the middle where it is, at the frame's centre and 136 km from it.
#[test]
fn the_middle_stays_where_a_corner_is_listed_again() {
    for o in [0.0, 96_000.0] {
        let ring: Vec<[f64; 3]> = [[0.1, 0.2], [1.9, 0.0], [2.0, 1.3], [0.7, 1.8]]
            .map(|q| [q[0] + o, 5.0, q[1] + o])
            .to_vec();
        let m = middle(&ring);
        for corner in 0..ring.len() {
            for more in 1..=2 {
                let mut again = ring.clone();
                for _ in 0..more {
                    again.insert(corner, ring[corner]);
                }
                let n = middle(&again);
                let off = (n[0] - m[0]).hypot(n[1] - m[1]);
                assert!(off < 1e-9, "corner {corner}, {more} more: {off} m off");
            }
        }
    }
    // (a square's is its centre, one with a side listed in many points too)
    let mut square = vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 2.0]];
    square.extend((0..10).map(|k| [2.0 - 0.2 * k as f64, 0.0, 2.0]));
    square.push([0.0, 0.0, 2.0]);
    let m = middle(&square);
    assert!((m[0] - 1.0).hypot(m[1] - 1.0) < 1e-12, "{m:?}");
}
