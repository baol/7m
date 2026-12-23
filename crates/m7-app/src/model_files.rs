//! The car models that are in the game: the files of `assets/models`, compiled in, on every
//! platform and in the web build. `models` reads them as it reads a folder's
//! (`--models builtin`).
//!
//! They are the models built in code, written by `7m --export-models assets/models`, and the
//! tests hold them to that. `packaging/models.txt` lists their checksums. A car or a kind
//! added to the game needs its file here.

use crate::cars::CarKind;
use crate::vehicles::VehicleKind;

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/models/", $name))
    };
}

/// A driven car's file, `cars/<key>.glb`.
pub fn car(kind: CarKind) -> &'static [u8] {
    match kind {
        CarKind::Roadster => file!("cars/roadster.glb"),
        CarKind::Hatchback4x4 => file!("cars/hatchback-4x4.glb"),
        CarKind::CityCar => file!("cars/city-car.glb"),
        CarKind::CupHatchback => file!("cars/cup-hatchback.glb"),
        CarKind::Saloon => file!("cars/saloon.glb"),
        CarKind::Bus => file!("cars/bus.glb"),
    }
}

/// A parked kind's own file, `parked/<name>.glb`.
pub fn parked(kind: VehicleKind) -> &'static [u8] {
    match kind {
        VehicleKind::CityCar => file!("parked/city_car.glb"),
        VehicleKind::Van => file!("parked/van.glb"),
        VehicleKind::Saloon => file!("parked/saloon.glb"),
        VehicleKind::Hatchback => file!("parked/hatchback.glb"),
        VehicleKind::SportSaloon => file!("parked/sport_saloon.glb"),
        VehicleKind::Hatchback4x4 => file!("parked/hatchback_4x4.glb"),
        VehicleKind::CupHatchback => file!("parked/cup_hatchback.glb"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glb;
    use crate::model_contract as contract;
    use crate::model_export::{driven_scene, parked_scene};
    use crate::models::{built_in, read};
    use crate::vehicles::{self, PALETTE};
    use serde_json::Value;
    use std::collections::HashSet;

    /// Every file: its name under `assets/models`, its bytes here and what the export writes.
    fn all() -> Vec<(String, &'static [u8], glb::Scene)> {
        let cars = CarKind::ALL.map(|k| (format!("cars/{}.glb", k.key()), car(k), driven_scene(k)));
        let kinds = VehicleKind::ALL.map(|k| {
            let name = format!("parked/{}.glb", k.name());
            (name, parked(k), parked_scene(k, 0))
        });
        cars.into_iter().chain(kinds).collect()
    }

    /// The files are the models built in code, as the export writes them now: byte for byte
    /// where they were made (macOS on ARM). Elsewhere the system's maths library may round
    /// the last digit of a sine another way, so there the same model, a rounding apart, is asked
    /// for (`alike`).
    #[test]
    fn the_files_are_the_export() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let made_here = cfg!(all(target_os = "macos", target_arch = "aarch64"));
        let mut old = Vec::new();
        for (name, here, scene) in all() {
            let fresh = glb::write(&scene);
            if here != fresh && (made_here || !alike(&name, here, &fresh)) {
                old.push(name);
            }
        }
        assert!(
            old.is_empty(),
            "not what the export writes now: {old:?} (7m --export-models assets/models, then \
             the checksums: docs/developing.md)"
        );
    }

    /// The same model, a rounding apart. Compared, in the files' order:
    /// - the root's custom properties, and of each node its name, place (0.01 mm), turn
    ///   (0.001 rad), custom properties and camera (field of view, aspect, near plane);
    /// - of each triangle its corners (0.01 mm), normals, colours (the corner's own, and with
    ///   the material's) and material: its name, its kind (which share of the paint, glass or
    ///   fixed), colour, roughness, and whether it is blended and two-sided.
    ///
    /// Numbers without a figure here are within 0.00001, normals within 0.001. Not compared:
    /// materials that no triangle has, and names of meshes and cameras, which nothing reads.
    fn alike(name: &str, a: &[u8], b: &[u8]) -> bool {
        let contract = (CarKind::ALL.iter())
            .find(|k| name == format!("cars/{}.glb", k.key()))
            .map(|k| contract::driven(*k))
            .or_else(|| {
                let mut kinds = VehicleKind::ALL.iter();
                let kind = kinds.find(|k| name == format!("parked/{}.glb", k.name()))?;
                Some(contract::parked(*kind))
            })
            .unwrap();
        let of = |bytes: &[u8]| {
            let f = read(name, bytes, &contract).unwrap_or_else(|e| panic!("{e}"));
            (f, gltf::Gltf::from_slice(bytes).unwrap())
        };
        let ((a, a_doc), (b, b_doc)) = (of(a), of(b));
        let near = |a: &[f32], b: &[f32], off: f32| {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= off)
        };
        let material = |i: usize, j: usize| {
            let (x, y) = (&a.materials[i], &b.materials[j]);
            let file = |d: &gltf::Gltf, i: usize| {
                let m = d.materials().nth(i).unwrap();
                let name = m.name().unwrap_or_default().to_string();
                (name, m.alpha_mode(), m.double_sided())
            };
            x.is == y.is
                && near(&x.colour, &y.colour, 1e-5)
                && near(&[x.roughness], &[y.roughness], 1e-5)
                && file(&a_doc, i) == file(&b_doc, j)
        };
        let camera = |d: &gltf::Gltf, node: &str| -> Option<Vec<f32>> {
            let n = d.nodes().find(|n| n.name() == Some(node))?;
            Some(match n.camera()?.projection() {
                gltf::camera::Projection::Perspective(p) => {
                    vec![p.yfov(), p.aspect_ratio().unwrap_or(0.0), p.znear()]
                }
                gltf::camera::Projection::Orthographic(_) => Vec::new(),
            })
        };
        let same_camera = |node: &str| match (camera(&a_doc, node), camera(&b_doc, node)) {
            (Some(x), Some(y)) => near(&x, &y, 1e-5),
            (x, y) => x == y,
        };
        a.nodes.len() == b.nodes.len()
            && same_data(&a.extras, &b.extras)
            && a.nodes.iter().zip(&b.nodes).all(|(x, y)| {
                let (p, q) = (&x.mesh, &y.mesh);
                // (Few pairs of materials, many triangles.)
                let pairs: HashSet<_> = p.material.iter().zip(&q.material).collect();
                x.name == y.name
                    && x.at.translation.distance(y.at.translation) <= 1e-5
                    && x.at.rotation.angle_between(y.at.rotation) <= 1e-3
                    && same_data(&x.extras, &y.extras)
                    && same_camera(&x.name)
                    && near(p.pos.as_flattened(), q.pos.as_flattened(), 1e-5)
                    && near(p.nor.as_flattened(), q.nor.as_flattened(), 1e-3)
                    && near(p.col.as_flattened(), q.col.as_flattened(), 1e-5)
                    && near(p.own.as_flattened(), q.own.as_flattened(), 1e-5)
                    && p.material.len() == q.material.len()
                    && pairs.into_iter().all(|(i, j)| material(*i, *j))
            })
    }

    /// The same custom properties, their numbers within 0.00001.
    fn same_data(a: &Option<Value>, b: &Option<Value>) -> bool {
        fn same(a: &Value, b: &Value) -> bool {
            match (a, b) {
                (Value::Number(x), Value::Number(y)) => {
                    let of = |n: &serde_json::Number| n.as_f64().unwrap();
                    (of(x) - of(y)).abs() <= 1e-5
                }
                (Value::Array(x), Value::Array(y)) => {
                    x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
                }
                (Value::Object(x), Value::Object(y)) => {
                    let has = |k: &String, x: &Value| y.get(k).is_some_and(|y| same(x, y));
                    x.len() == y.len() && x.iter().all(|(k, x)| has(k, x))
                }
                _ => a == b,
            }
        }
        match (a, b) {
            (Some(a), Some(b)) => same(a, b),
            _ => a == b,
        }
    }

    /// The looser comparison takes a rounding and nothing more.
    #[test]
    fn alike_is_a_rounding() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        type Edit = fn(&mut glb::Scene);
        let van = |edit: Edit| {
            let mut s = parked_scene(VehicleKind::Van, 0);
            edit(&mut s);
            glb::write(&s)
        };
        let here = van(|_| ());
        let rounded = van(|s| s.meshes[0].primitives[0].pos[0][1] += 2e-6);
        assert!(alike("parked/van.glb", &here, &rounded));
        /// The first material of the van's body that is a colour of its own.
        fn fixed(s: &glb::Scene) -> usize {
            let is = |p: &glb::Primitive| contract::material(&s.materials[p.material].name);
            let mut all = s.meshes[0].primitives.iter();
            let one = all.find(|p| is(p) == Ok(contract::MaterialIs::Fixed));
            one.unwrap().material
        }
        let edits: [(&str, Edit); 5] = [
            ("a corner 1 mm off", |s| {
                s.meshes[0].primitives[0].pos[0][1] += 1e-3
            }),
            ("a fixed colour made paint, the same colour", |s| {
                let from = fixed(s);
                let m = &s.materials[from];
                let paint = glb::Material {
                    name: "paint_099".into(),
                    ..*m
                };
                s.materials.push(paint);
                let new = s.materials.len() - 1;
                let mut all = s.meshes[0].primitives.iter_mut();
                all.find(|p| p.material == from).unwrap().material = new;
            }),
            ("another roughness", |s| {
                let i = fixed(s);
                s.materials[i].roughness += 0.01;
            }),
            ("a renamed material", |s| {
                let i = fixed(s);
                s.materials[i].name = "c_123456".into();
            }),
            ("a node with data of its own", |s| {
                let i = s.nodes.iter().position(|n| n.name == "body").unwrap();
                s.nodes[i].extras = Some(serde_json::json!({ "a": 1 }));
            }),
        ];
        for (what, edit) in edits {
            assert!(!alike("parked/van.glb", &here, &van(edit)), "{what}");
        }

        let saloon = |edit: Edit| {
            let mut s = driven_scene(CarKind::Saloon);
            edit(&mut s);
            glb::write(&s)
        };
        let (name, here) = ("cars/saloon.glb", saloon(|_| ()));
        assert!(alike(name, &here, &here));
        let wider = saloon(|s| s.cameras[0].yfov += 0.01);
        assert!(!alike(name, &here, &wider), "another field of view");
        let data = saloon(|s| {
            let root = s.nodes.iter_mut().find(|n| n.parent.is_none()).unwrap();
            let map = root.extras.as_mut().unwrap().as_object_mut().unwrap();
            map.insert("more".into(), true.into());
        });
        assert!(!alike(name, &here, &data), "the root's data");
    }

    /// Every number of the 13 files, read as the game reads it, has the bits of the f32 it was
    /// written from: the places, turns, colours, cameras and properties, which are text in the
    /// file (`glb`'s shortest), and the corners, which are not. So nothing moves by being
    /// written. (`the_files_are_the_export` holds the files to these bytes.)
    #[test]
    fn every_number_comes_back_to_the_bit() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        /// The numbers in a node's properties, in order.
        fn numbers(v: &Value, out: &mut Vec<f32>) {
            match v {
                Value::Number(n) => out.push(n.as_f64().unwrap() as f32),
                Value::Array(a) => a.iter().for_each(|v| numbers(v, out)),
                Value::Object(o) => o.values().for_each(|v| numbers(v, out)),
                _ => {}
            }
        }
        let (mut files, mut count) = (0, 0);
        for (name, _, s) in all() {
            let mut same = |what: &str, got: &[f32], want: &[f32]| {
                let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
                assert!(bits(got) == bits(want), "{name}: {what}");
                count += got.len();
            };
            let bytes = glb::write(&s);
            let file = gltf::Gltf::from_slice(&bytes).unwrap();
            assert_eq!(file.nodes().count(), s.nodes.len());
            for (n, want) in file.nodes().zip(&s.nodes) {
                let (t, r, scale) = n.transform().decomposed();
                // (-0 is written as 0.)
                let plain = |v: &[f32]| v.iter().map(|x| x + 0.0).collect::<Vec<f32>>();
                same(&want.name, &plain(&t), &plain(&want.translation));
                same(&want.name, &plain(&r), &plain(&want.rotation));
                same(&want.name, &scale, &want.scale);
                let (mut got, mut data) = (Vec::new(), Vec::new());
                if let Some(text) = n.extras() {
                    numbers(&serde_json::from_str(text.get()).unwrap(), &mut got);
                }
                want.extras.iter().for_each(|v| numbers(v, &mut data));
                same(&want.name, &got, &data);
            }
            assert_eq!(file.materials().count(), s.materials.len());
            for (m, want) in file.materials().zip(&s.materials) {
                let m = m.pbr_metallic_roughness();
                same(&want.name, &m.base_color_factor(), &want.colour);
                same(&want.name, &[m.roughness_factor()], &[want.roughness]);
            }
            assert_eq!(file.cameras().count(), s.cameras.len());
            for (c, want) in file.cameras().zip(&s.cameras) {
                let gltf::camera::Projection::Perspective(p) = c.projection() else {
                    panic!("{name}: {}", want.name)
                };
                let got = [p.yfov(), p.aspect_ratio().unwrap(), p.znear()];
                same(&want.name, &got, &[want.yfov, want.aspect, want.znear]);
            }
            assert_eq!(file.meshes().count(), s.meshes.len());
            for (m, want) in file.meshes().zip(&s.meshes) {
                assert_eq!(m.primitives().count(), want.primitives.len());
                for (p, w) in m.primitives().zip(&want.primitives) {
                    let r = p.reader(|_| file.blob.as_deref());
                    let idx: Vec<usize> = (r.read_indices().unwrap().into_u32())
                        .map(|i| i as usize)
                        .collect();
                    let pos: Vec<_> = r.read_positions().unwrap().collect();
                    let nor: Vec<_> = r.read_normals().unwrap().collect();
                    let pos: Vec<_> = idx.iter().map(|i| pos[*i]).collect();
                    let nor: Vec<_> = idx.iter().map(|i| nor[*i]).collect();
                    same(&want.name, pos.as_flattened(), w.pos.as_flattened());
                    same(&want.name, nor.as_flattened(), w.nor.as_flattened());
                    let col: Option<Vec<_>> = (r.read_colors(0)).map(|c| {
                        let c: Vec<_> = c.into_rgba_f32().collect();
                        idx.iter().map(|i| c[*i]).collect()
                    });
                    assert_eq!(col.is_some(), w.col.is_some());
                    if let (Some(got), Some(want_col)) = (&col, &w.col) {
                        same(&want.name, got.as_flattened(), want_col.as_flattened());
                    }
                }
            }
            files += 1;
        }
        println!("{files} files, {count} numbers");
        assert_eq!(files, 13);
    }

    /// `packaging/models.txt` lists every file with its checksum.
    #[test]
    fn the_list_has_every_checksum() {
        // (The standard's own example.)
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let cars = CarKind::ALL.map(|k| (format!("cars/{}.glb", k.key()), car(k)));
        let kinds = VehicleKind::ALL.map(|k| (format!("parked/{}.glb", k.name()), parked(k)));
        let mut want: Vec<String> = (cars.into_iter().chain(kinds))
            .map(|(name, bytes)| format!("{}  {name}", sha256(bytes)))
            .collect();
        want.sort_by(|a, b| a[66..].cmp(&b[66..]));
        let list = include_str!("../../../packaging/models.txt");
        let lines = list
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        let listed: Vec<&str> = lines.collect();
        assert_eq!(listed, want, "the lines should be:\n{}", want.join("\n"));
    }

    /// Read as a run reads them, they are every kind and every car, and draw what the code
    /// builds.
    #[test]
    fn built_in_files_are_every_model() {
        let _lock = crate::cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let files = built_in().unwrap_or_else(|e| panic!("{e}"));
        for k in CarKind::ALL {
            assert!(files.car(k).is_some(), "{k:?}");
        }
        for k in VehicleKind::ALL {
            let a = files.vehicle(k, 0, true).unwrap_or_else(|| panic!("{k:?}"));
            let b = vehicles::assemble_with(None, k, 0, true);
            assert_eq!(a.triangles(), b.triangles(), "{k:?} {}", PALETTE[0].0);
        }
    }

    /// SHA-256 (FIPS 180-4), for the list alone.
    fn sha256(bytes: &[u8]) -> String {
        // The first 32 bits of the fractional parts of the cube roots (and, for the start,
        // the square roots) of the first primes.
        let primes = (2u64..).filter(|n| (2..*n).all(|d| n % d != 0));
        let part = |n: u64, power: u32| -> u32 {
            // (The whole root of n * 2^(32 power), whose low 32 bits are the part.)
            let n = (n as u128) << (32 * power);
            let (mut lo, mut hi) = (0u128, 1u128 << 36);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if mid.pow(power) <= n {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo as u32
        };
        let k: Vec<u32> = primes.clone().take(64).map(|n| part(n, 3)).collect();
        let mut h: Vec<u32> = primes.take(8).map(|n| part(n, 2)).collect();
        let mut text = bytes.to_vec();
        text.push(0x80);
        while text.len() % 64 != 56 {
            text.push(0);
        }
        text.extend((8 * bytes.len() as u64).to_be_bytes());
        for block in text.chunks(64) {
            let mut w: Vec<u32> = (block.chunks(4))
                .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
                .collect();
            for i in 16..64 {
                let (a, b) = (w[i - 15], w[i - 2]);
                let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
                let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
                w.push(
                    (w[i - 16].wrapping_add(s0))
                        .wrapping_add(w[i - 7])
                        .wrapping_add(s1),
                );
            }
            let mut v = h.clone();
            for i in 0..64 {
                let (a, e) = (v[0], v[4]);
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let choice = (e & v[5]) ^ (!e & v[6]);
                let t1 = (v[7].wrapping_add(s1))
                    .wrapping_add(choice)
                    .wrapping_add(k[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let most = (a & v[1]) ^ (a & v[2]) ^ (v[1] & v[2]);
                v.rotate_right(1);
                v[4] = v[4].wrapping_add(t1);
                v[0] = t1.wrapping_add(s0).wrapping_add(most);
            }
            for (h, v) in h.iter_mut().zip(v) {
                *h = h.wrapping_add(v);
            }
        }
        h.iter().map(|x| format!("{x:08x}")).collect()
    }
}
