//! La Piera's cloth roof as code has it: the cloth's underside while it slides and the daylight
//! that an open roof lets into the cabin. The rest of her is drawn from her file (`model_car`).
//!
//! `model_car::DrivenCar::spawn` asks for the cloth of a car whose file has a cabin under a
//! closed roof and one under an open roof (`cabin_closed`, `cabin_open`), and `car_view` slides
//! it as the roof option says (`cars::options::roof_open`, `car_view::update_sunroof`). Which
//! cars those are is the file's to say; the cloth's own shape is not in it: the opening, the
//! stations and the surface it lies on are la Piera's figures, and they stand with the cloth
//! outside (`vehicles::piera_fabric`, `vehicles::piera_fabric_closed`, `vehicles::PieraShell`).
//!
//! All in the model's frame (ground, footprint centre; X forward, Y up, Z right).

use crate::meshes::MeshBuilder;
use crate::vehicles::PieraShell;
use bevy::prelude::*;

const LINER: [f32; 4] = [0.86, 0.83, 0.74, 1.0];

/// The segments of `PieraShell::roof`'s points that the opening spans (between the roof's
/// corners).
const OPENING_SEGS: std::ops::Range<usize> = 2..6;

/// The lining's depth under the shell's surface [m].
const LINING: f32 = 0.008;

/// A point of the shell moved in towards the cabin's middle.
fn inset(p: Vec3, d: f32) -> Vec3 {
    p + (Vec3::new(p.x, 0.75, 0.0) - p).normalize() * d
}

/// The underside of the fabric while it moves (`open` above 0, below 1): the lining in the
/// opening from the cloth's front edge back, facing down into the cabin.
pub fn lining(open: f32) -> MeshBuilder {
    let shell = PieraShell::new();
    let mut b = MeshBuilder::new();
    b.colour = LINER;
    let roof = |x: f32| -> Vec<Vec3> {
        shell
            .roof(x)
            .into_iter()
            .map(|p| inset(p, LINING))
            .collect()
    };
    let xs = crate::vehicles::piera_roof_stations(crate::vehicles::piera_fabric_front(open));
    for w in xs.windows(2) {
        let (r0, r1) = (roof(w[0]), roof(w[1]));
        for i in OPENING_SEGS {
            let mid = 0.25 * (r0[i] + r0[i + 1] + r1[i + 1] + r1[i]);
            b.quad(r0[i], r0[i + 1], r1[i + 1], r1[i], Some(mid + Vec3::Y));
        }
    }
    let n = b.pos.len();
    crate::vehicles::smooth_normals(&mut b, 0..n, 60.0);
    b
}

/// Daylight through the open roof on a part of the cabin (`sky_lit`; the cabin is drawn
/// unshadowed, so the sun is there already: this is the sky's share). A face whose corners differ
/// in colour keeps them: it has its light in it already.
pub fn daylight(b: &mut MeshBuilder) {
    let plain = b.col.clone();
    sky_lit(b);
    for (c, p) in b.col.chunks_mut(3).zip(plain.chunks(3)) {
        if p[0] != p[1] || p[0] != p[2] {
            c.copy_from_slice(p);
        }
    }
}

/// Daylight through the open roof, on a cabin mesh: each point is lifted by the share of
/// the sky it sees through the opening (the opening's form factor at the point, facing as
/// the surface does; nothing in the cabin shades anything else). The seats' tops, the
/// floor and the top of the dashboard gain most; what faces down or away gains nothing.
/// Black stays black (what is darker than 0.12 is the cabin's dull trim).
fn sky_lit(b: &mut MeshBuilder) {
    let shell = PieraShell::new();
    let (front, rear) = crate::vehicles::PIERA_ROOF_OPENING;
    // (The folded cloth stands over the opening's last tenth.)
    let rear = rear + 0.1 * (front - rear);
    let (nx, nz) = (6usize, 5usize);
    let half = shell.roof(0.0)[OPENING_SEGS.start].z;
    let area = (front - rear) * 2.0 * half / (nx * nz) as f32;
    let samples: Vec<Vec3> = (0..nx * nz)
        .map(|k| {
            let x = front + (rear - front) * ((k / nz) as f32 + 0.5) / nx as f32;
            let z = half * (2.0 * ((k % nz) as f32 + 0.5) / nz as f32 - 1.0);
            shell.top(x, z)
        })
        .collect();
    for v in 0..b.pos.len() {
        let (p, n) = (Vec3::from(b.pos[v]), Vec3::from(b.nor[v]));
        let mut sky = 0.0f32;
        for s in &samples {
            let d = *s - p;
            // (Not what lies in the roof itself, at the opening's edge.)
            if d.y < 0.05 {
                continue;
            }
            let r2 = d.length_squared().max(0.04);
            let d = d.normalize_or_zero();
            sky += n.dot(d).max(0.0) * d.y.max(0.0) * area / (std::f32::consts::PI * r2);
        }
        let c = &mut b.col[v];
        let top = c[0].max(c[1]).max(c[2]).max(1e-3);
        // (No brighter than white; and what is black trim stays so.)
        let limit = if top < 0.12 { 0.119 } else { 1.0 };
        let k = (1.0 + SKY_GAIN * sky.min(0.5)).min((limit / top).max(1.0));
        for x in &mut c[..3] {
            *x *= k;
        }
    }
}

/// How much a full sky brightens a colour (see `sky_lit`; colours are sRGB).
const SKY_GAIN: f32 = 3.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::glb::{self, axes};
    use crate::vehicles::{piera_fabric_front, PIERA_ROOF_OPENING};

    /// The cloth's underside: half way it goes from its front edge to the opening's rear edge
    /// and faces down; with the roof right back nothing of it is left.
    #[test]
    fn the_underside_covers_what_is_left_of_the_opening() {
        let (_, rear) = PIERA_ROOF_OPENING;
        let under = lining(0.5);
        let x0 = under.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        let x1 = under.pos.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!((x0 - piera_fabric_front(0.5)).abs() < 1e-3 && (x1 - rear).abs() < 1e-3);
        assert!(under.nor.iter().all(|n| n[1] < -0.7), "it faces down");
        assert!(lining(1.0).pos.is_empty());
    }

    /// The faces of a node of her file that stands in the model's own frame, in the game's axes
    /// and in their materials' colours.
    fn part(s: &glb::Scene, name: &str) -> MeshBuilder {
        let n = s.nodes.iter().find(|n| n.name == name).unwrap();
        let own = glb::Node::new(name, Some(0));
        assert_eq!((n.translation, n.rotation), (own.translation, own.rotation));
        let mut b = MeshBuilder::new();
        for p in &s.meshes[n.mesh.unwrap()].primitives {
            let [r, g, bl, a] = s.materials[p.material].colour;
            let colour = Color::linear_rgba(r, g, bl, a).to_srgba().to_f32_array();
            b.pos.extend(p.pos.iter().map(|v| axes::vector_back(*v)));
            b.nor.extend(p.nor.iter().map(|v| axes::vector_back(*v)));
            b.col.extend(vec![colour; p.pos.len()]);
        }
        b
    }

    /// Her file's cabin under the open roof: the opening's edge is a closed band round the hole
    /// (`cabin_open_2`), 13 to 20 mm deep in the middle, that faces the hole; and nothing is left
    /// over the hole, no lining, no trim and no roof of the body, where the cabin under the closed
    /// roof is covered.
    #[test]
    fn nothing_is_left_over_the_open_roof() {
        let s = glb::read(crate::model_files::car(CarKind::Piera));
        let band = part(&s, "cabin_open_2");
        let most = |k: usize, sign: f32| {
            let along = band.pos.iter().map(|p| sign * p[k]);
            sign * along.fold(f32::MIN, f32::max)
        };
        let (front, rear, half) = (most(0, 1.0), most(0, -1.0), most(2, 1.0));
        println!("the opening from {front:.3} to {rear:.3} m, {half:.3} m to each side");
        assert!(front - rear > 0.7 && half > 0.35);
        let centre = |t: &[[f32; 3]]| t.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 3.0;
        let mid = Vec3::new(0.5 * (front + rear), 1.28, 0.0);
        // (Round the hole its triangles hang together: the open edges are the upper rim's and the
        // lower rim's alone, one for each triangle.)
        let mut edges = std::collections::HashMap::<[[u32; 3]; 2], usize>::new();
        for (t, n) in band.pos.chunks(3).zip(band.nor.chunks(3)) {
            let c = centre(t);
            assert!(Vec3::from(n[0]).dot(mid - c) > 0.0, "the edge at {c}");
            for k in 0..3 {
                let mut e = [t[k], t[(k + 1) % 3]].map(|p| p.map(|x| (x + 0.0).to_bits()));
                e.sort_unstable();
                *edges.entry(e).or_default() += 1;
            }
        }
        let open = edges.values().filter(|n| **n == 1).count();
        assert_eq!((open, edges.len()), (band.pos.len() / 3, 2 * open));
        for x in [front, rear] {
            let here = |p: &&[f32; 3]| (p[0] - x).abs() < 1e-4 && p[2].abs() < 1e-4;
            let ys = || band.pos.iter().filter(here).map(|p| p[1]);
            let deep = ys().fold(f32::MIN, f32::max) - ys().fold(f32::MAX, f32::min);
            assert!((0.012..0.022).contains(&deep), "{deep} m deep at {x}");
        }
        let over = |name: &str| {
            let faces = part(&s, name);
            // (A millimetre in from the edge, whose own faces stand on it.)
            let inside = |c: Vec3| {
                c.x < front - 1e-3 && c.x > rear + 1e-3 && c.z.abs() < half - 1e-3 && c.y > 1.2
            };
            faces.pos.chunks(3).filter(|t| inside(centre(t))).count()
        };
        for name in ["cabin_open", "cabin_open_trim", "body"] {
            assert_eq!(over(name), 0, "{name}");
        }
        assert!(over("cabin_closed") > 50);
    }

    /// The daylight on her file's cabin under the open roof: the seats' tops gain (1.6 times at
    /// the most), what faces down gains next to nothing, nothing gets darker or brighter than
    /// white, and the black trim stays black.
    #[test]
    fn daylight_falls_on_what_faces_the_opening() {
        let s = glb::read(crate::model_files::car(CarKind::Piera));
        let top = |c: &[f32; 4]| c[0].max(c[1]).max(c[2]);
        let (mut most, mut seat_top) = (1.0f32, 1.0f32);
        for name in ["cabin_open", "cabin_open_2", "cabin_open_trim"] {
            let plain = part(&s, name);
            let mut lit = part(&s, name);
            daylight(&mut lit);
            assert_eq!((&lit.pos, &lit.nor), (&plain.pos, &plain.nor), "{name}");
            for (v, (is, was)) in lit.col.iter().zip(&plain.col).enumerate() {
                let g = top(is) / top(was);
                assert!(
                    (1.0 - 1e-6..=1.0 + SKY_GAIN * 0.5 + 1e-4).contains(&g),
                    "{name}: {g}"
                );
                assert!(is.iter().all(|c| *c <= 1.0 + 1e-6), "{name}: {is:?}");
                assert!(
                    top(was) >= 0.12 || top(is) < 0.12,
                    "{name}: {is:?}, {was:?}"
                );
                let (p, up) = (plain.pos[v], plain.nor[v][1]);
                assert!(up > -0.9 || g < 1.08, "{name}: facing down it gains {g}");
                most = most.max(g);
                let on_a_seat = (0.42..0.50).contains(&p[1])
                    && (-0.4..0.2).contains(&p[0])
                    && p[2].abs() < 0.55;
                if up > 0.9 && on_a_seat {
                    seat_top = seat_top.max(g);
                }
            }
        }
        println!("the seats' tops x{seat_top}, the most x{most}");
        assert!(
            seat_top > 1.2 && most < 2.6,
            "seat cushions x{seat_top}, most x{most}"
        );
    }
}
