//! TRIAL (one world, stage 0): build the world's pieces of main's chosen pieces, time
//! them and their readings, and compare with main's felt and drawn ground (the baseline's
//! files).
use m7_scene::SceneTerrain;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (scene_path, dir, name) = (&args[1], &args[2], &args[3]);
    let keys: Vec<(&str, (i32, i32))> = args[4..].chunks(3).map(|c| (if c[0] == "busy" { "busy" } else { "open" }, (c[1].parse().unwrap(), c[2].parse().unwrap()))).collect();
    let scene = m7_scene::Scene::load(std::path::Path::new(scene_path)).expect("load");
    let t0 = Instant::now();
    let t = SceneTerrain::new(&scene);
    println!("{name}: SceneTerrain::new {:.1} ms", t0.elapsed().as_secs_f64() * 1e3);
    for (kind, key) in keys {
        // build: cold, then the same piece again in a fresh terrain (3 times) for the spread
        let mut times = Vec::new();
        let mut ntri = 0;
        for rep in 0..3 {
            let tt = if rep == 0 { None } else { Some(SceneTerrain::new(&scene)) };
            let tr = tt.as_ref().unwrap_or(&t);
            let t0 = Instant::now();
            let p = tr.piece(key).unwrap();
            times.push(t0.elapsed().as_secs_f64() * 1e3);
            ntri = p.tris.len();
        }
        let p = t.piece(key).unwrap();
        let own_tris = p.tris.iter().filter(|q| q.own).count();
        let vert = p.tris.iter().filter(|q| q.plane[0].is_nan()).count();
        // main's points
        let raw = std::fs::read(format!("{dir}/main-{name}-{kind}.bin")).unwrap();
        let v: Vec<f64> = raw.chunks(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect();
        let rows: Vec<&[f64]> = v.chunks(6).collect();
        let mut cls_pts: [Vec<[f64; 2]>; 3] = Default::default();
        for (n, r) in rows.iter().enumerate() {
            let (i, k) = (n % 512, n / 512);
            let c = r[5] as usize;
            if (i + k) % 2 == 0 && c < 3 {
                cls_pts[c].push([r[0], r[1]]);
            }
        }
        let mut ns = [f64::NAN; 3];
        for (j, pts) in cls_pts.iter().enumerate() {
            if pts.is_empty() {
                continue;
            }
            let mut best = f64::INFINITY;
            for _ in 0..5 {
                let t0 = Instant::now();
                let mut acc = 0.0;
                for q in pts {
                    acc += t.height_near_y(q[0], q[1], f64::INFINITY);
                }
                std::hint::black_box(acc);
                best = best.min(t0.elapsed().as_secs_f64() * 1e9 / pts.len() as f64);
            }
            ns[j] = best;
        }
        println!(
            "{kind} {key:?}: build {:.1} ms cold, {:.1} / {:.1} ms again; {ntri} triangles ({own_tris} drawn by it, {vert} vertical); reading ns on-road {:.1} ({}), beside {:.1} ({}), open {:.1} ({})",
            times[0], times[1], times[2], ns[0], cls_pts[0].len(), ns[1], cls_pts[1].len(), ns[2], cls_pts[2].len()
        );
        // A body's box over the on-road points: the solid triangles in its cells, and those
        // whose height range meets the body's (0.15-1.3 m over the road): what a contact
        // test would then check.
        {
            let pts = &cls_pts[0];
            if !pts.is_empty() {
                let ys: Vec<f64> = pts.iter().map(|q| t.top(q[0], q[1])).collect();
                let mut best = f64::INFINITY;
                let (mut seen, mut near) = (0usize, 0usize);
                for _ in 0..5 {
                    let (mut s0, mut n0) = (0usize, 0usize);
                    let t0 = Instant::now();
                    for (q, y) in pts.iter().zip(&ys) {
                        let (lo, hi) = ((y + 0.15) as f32, (y + 1.3) as f32);
                        t.solids(q[0] - 2.3, q[0] + 2.3, q[1] - 1.0, q[1] + 1.0, |m| {
                            let tr = m.tri;
                            s0 += 1;
                            let (a, b) = (tr.p[0][1].min(tr.p[1][1]).min(tr.p[2][1]), tr.p[0][1].max(tr.p[1][1]).max(tr.p[2][1]));
                            if b >= lo && a <= hi {
                                n0 += 1;
                            }
                        });
                    }
                    best = best.min(t0.elapsed().as_secs_f64() * 1e9 / pts.len() as f64);
                    (seen, near) = (s0, n0);
                }
                println!("   body box 4.6 x 2.0 m on the road: {:.0} ns per box, {:.1} solid triangles in its cells, {:.2} within the body's height", best, seen as f64 / pts.len() as f64, near as f64 / pts.len() as f64);
            }
        }
        if std::env::var("OW_DEBUG").is_ok() {
            let mut n = 0;
            for r in rows.iter().step_by(97) {
                if r[5] as usize == 1 && n < 25 {
                    let y = t.height_near_y(r[0], r[1], r[2]);
                    if (y - r[2]).abs() > 0.5 {
                        n += 1;
                        let (sy, sf) = t.reading(r[0], r[1], r[2]).unwrap();
                        println!("   dbg ({:.1}, {:.1}) gap {:.1}: main felt {:.2} drawn {:.2}, mine {:.2} {:?}, grid {:.2}", r[0], r[1], r[4], r[2], r[3], sy, sf, t.grid().sample(r[0], r[1]));
                    }
                }
            }
        }
        // agreement
        let names = ["on the formation", "bank (0-24 m)", "open ground", "wall foot (2 m)", "kerb", "deck / tunnel"];
        for (what, col) in [("felt", 2usize), ("drawn", 3)] {
            let mut st = vec![[0usize; 5]; 6];
            for r in &rows {
                let main = r[col];
                if main.is_nan() {
                    continue;
                }
                let c = r[5] as usize;
                let y = t.height_near_y(r[0], r[1], main);
                let e = (y - main).abs();
                st[c][0] += 1;
                if e > 0.02 {
                    st[c][1] += 1;
                }
                if e > 0.10 {
                    st[c][2] += 1;
                }
                if e > 0.5 {
                    st[c][3] += 1;
                }
            }
            let tot: usize = st.iter().map(|s| s[0]).sum();
            let o2: usize = st.iter().map(|s| s[1]).sum();
            let o10: usize = st.iter().map(|s| s[2]).sum();
            println!("   against main's {what}: {tot} points, over 2 cm {:.1} %, over 10 cm {:.1} %", 100.0 * o2 as f64 / tot.max(1) as f64, 100.0 * o10 as f64 / tot.max(1) as f64);
            for (c, s) in st.iter().enumerate() {
                if s[0] > 0 {
                    println!("      {:<18} {:6} points: over 2 cm {:5.1} %, over 10 cm {:5.1} %, over 50 cm {:5.1} %", names[c], s[0], 100.0 * s[1] as f64 / s[0] as f64, 100.0 * s[2] as f64 / s[0] as f64, 100.0 * s[3] as f64 / s[0] as f64);
                }
            }
        }
    }
}
