//! How small the ground as measured and the carving get, and how fast they read back
//! (design note docs/superpowers/specs/2026-12-20-scene-bricks-v11.md).
//!
//! `cargo run --release -p m7-scene --example heights_size -- AREA.m7scene AREA.heights OUT_DIR`
//!
//! - The 2 m ground as measured, piece by piece (each level-13 felt tile's cut, a
//!   sixteenth of a level-11 brick: blocks of 16 x 16 nodes, `world::cut_ground`), quantised to a step, through a predictor (delta along
//!   the row; delta along the block's z-order (Morton) walk; the mean of left and upper; the
//!   median edge predictor and the plane predictor of left, upper, upper-left), the
//!   residuals zigzagged into four byte planes, then zstd at ruzstd's level (about zstd 1);
//!   per variant the whole road, a brick's mean and largest, and the time to read a brick
//!   back (decompress, undo the predictor). Each variant's stream of the whole road is
//!   written to OUT_DIR, for `zstd -19` beside it.
//! - The 16 m far field and 60 m panorama, whole, the same way.
//! - The carving (final less measured) as the same dense layout and as zero runs.
//! - The ground joined from the two against the baker's, node for node, per step.
//! - The compressor behind the row delta at 1 cm (zstd at ruzstd's level, deflate at
//!   levels 1 and 6, none), per brick: size, and the time to read it back (decompress, undo
//!   the delta), median and longest. With `--codecs` only this part runs.

use m7_scene::format::H_BASE;
use m7_scene::lattice::{Dense, Lattice};
use m7_scene::world;
use m7_scene::Scene;
use std::path::Path;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum Pred {
    Row,
    Z,
    Mean,
    Med,
    Plane,
}

const VARIANTS: [(&str, Pred); 5] = [("row delta", Pred::Row), ("z-order delta", Pred::Z), ("mean of left, upper", Pred::Mean), ("median (LOCO-I)", Pred::Med), ("plane", Pred::Plane)];

/// (i, k) of the n-th node of a z-order walk.
fn morton(n: usize) -> (usize, usize) {
    let (mut i, mut k) = (0, 0);
    for b in 0..16 {
        i |= ((n >> (2 * b)) & 1) << b;
        k |= ((n >> (2 * b + 1)) & 1) << b;
    }
    (i, k)
}

fn predict(p: Pred, a: Option<i64>, b: Option<i64>, c: Option<i64>) -> i64 {
    match (a, b, c) {
        (None, None, _) => 0,
        (Some(a), None, _) => a,
        (None, Some(b), _) => b,
        (Some(a), Some(b), c) => match p {
            Pred::Row | Pred::Z => a,
            Pred::Mean => (a + b).div_euclid(2),
            Pred::Med => {
                let c = c.unwrap_or(a);
                if c >= a.max(b) {
                    a.min(b)
                } else if c <= a.min(b) {
                    a.max(b)
                } else {
                    a + b - c
                }
            }
            Pred::Plane => a + b - c.unwrap_or(a),
        },
    }
}

/// Residuals of a square `w` x `w` block (row by row; None: no value, predicted and marked
/// apart). The z-order variant walks the block in z-order, each node less the one before.
fn encode(q: &[Option<i64>], w: usize, p: Pred, out: &mut Vec<i64>) {
    if p == Pred::Z {
        let mut prev = 0;
        for n in 0..q.len() {
            let (i, k) = morton(n);
            let v = q[k * w + i].unwrap_or(prev);
            out.push(v - prev);
            prev = v;
        }
        return;
    }
    let mut f = vec![0i64; q.len()];
    for k in 0..q.len() / w {
        for i in 0..w {
            let n = k * w + i;
            let pr = predict(p, (i > 0).then(|| f[n - 1]), (k > 0).then(|| f[n - w]), (i > 0 && k > 0).then(|| f[n - w - 1]));
            f[n] = q[n].unwrap_or(pr);
            out.push(f[n] - pr);
        }
    }
}

/// The values back from `encode`'s residuals.
fn decode(r: &[i64], w: usize, p: Pred, f: &mut [i64]) {
    if p == Pred::Z {
        let mut prev = 0;
        for (n, &d) in r.iter().enumerate() {
            let (i, k) = morton(n);
            prev += d;
            f[k * w + i] = prev;
        }
        return;
    }
    for k in 0..r.len() / w {
        for i in 0..w {
            let n = k * w + i;
            let pr = predict(p, (i > 0).then(|| f[n - 1]), (k > 0).then(|| f[n - w]), (i > 0 && k > 0).then(|| f[n - w - 1]));
            f[n] = pr + r[n];
        }
    }
}

fn planes(r: &[i64]) -> Vec<u8> {
    let z: Vec<u32> = r.iter().map(|&v| ((v << 1) ^ (v >> 63)) as u32).collect();
    let mut b = Vec::with_capacity(4 * z.len());
    for plane in 0..4 {
        b.extend(z.iter().map(|v| (v >> (8 * plane)) as u8));
    }
    b
}

fn unplanes(b: &[u8]) -> Vec<i64> {
    let n = b.len() / 4;
    (0..n)
        .map(|j| {
            let z = b[j] as u32 | (b[n + j] as u32) << 8 | (b[2 * n + j] as u32) << 16 | (b[3 * n + j] as u32) << 24;
            ((z >> 1) as i64) ^ -((z & 1) as i64)
        })
        .collect()
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn zstd1(b: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(b, ruzstd::encoding::CompressionLevel::Fastest)
}

fn unzstd(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut d = ruzstd::decoding::StreamingDecoder::new(b).unwrap();
    std::io::Read::read_to_end(&mut d, &mut out).unwrap();
    out
}

fn mb(n: usize) -> String {
    format!("{:6.2} MB", n as f64 / 1e6)
}

fn q_of(v: f32, step: f64) -> Option<i64> {
    (!v.is_nan()).then(|| ((v as f64 - H_BASE) / step).round() as i64)
}

/// A lattice's tiles as blocks of whole numbers, sorted (tile z, tile x).
fn lattice_blocks(l: &Lattice, step: f64) -> Vec<Vec<Option<i64>>> {
    let mut t: Vec<(usize, usize)> = l.tiles().collect();
    t.sort_by_key(|&(i, k)| (k, i));
    t.into_iter().map(|(i, k)| l.tile_values(i, k).unwrap().iter().map(|&v| q_of(v, step)).collect()).collect()
}

/// A dense grid padded to whole `w` x `w` blocks.
fn dense_blocks(d: &Dense, step: f64, w: usize) -> Vec<Vec<Option<i64>>> {
    let mut out = Vec::new();
    for bk in 0..d.nz.div_ceil(w) {
        for bi in 0..d.nx.div_ceil(w) {
            let mut b = vec![None; w * w];
            for k in 0..w {
                for i in 0..w {
                    let (x, z) = (bi * w + i, bk * w + k);
                    if x < d.nx && z < d.nz {
                        b[k * w + i] = q_of(d.h[z * d.nx + x], step);
                    }
                }
            }
            out.push(b);
        }
    }
    out
}

/// One stream of blocks through a predictor: residual planes, zstd.
fn stream(blocks: &[Vec<Option<i64>>], w: usize, p: Pred) -> Vec<u8> {
    let mut r = Vec::new();
    for b in blocks {
        encode(b, w, p, &mut r);
    }
    zstd1(&planes(&r))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 3 {
        eprintln!("usage: heights_size AREA.m7scene AREA.heights OUT_DIR");
        std::process::exit(2);
    }
    let fin = Scene::load(Path::new(&a[0])).expect("the scene");
    let mes = Scene::load(Path::new(&a[1])).expect("the heights");
    let out = Path::new(&a[2]);
    std::fs::create_dir_all(out).unwrap();
    let write = |name: &str, b: &[u8]| std::fs::write(out.join(format!("{name}.bin")), b).unwrap();
    let f = world::s2frame(&fin).expect("a world area");
    let cells = world::tile_cells(&fin);
    let fl = &mes.grid.fine;
    // Each brick's measured 2 m ground, as its cut keeps it.
    let bricks: Vec<Lattice> = cells.iter().map(|&c| world::cut_ground(fl, &f, c)).collect();
    if a.iter().any(|x| x == "--codecs") {
        codecs(&bricks);
        return;
    }
    let nodes: usize = bricks.iter().map(|b| b.tiles().map(|(i, k)| b.tile_values(i, k).unwrap().iter().filter(|v| !v.is_nan()).count()).sum::<usize>()).sum();
    println!("{} bricks, {nodes} nodes of 2 m ground in them (margins repeat nodes of neighbours); far field {}x{}, panorama {}x{}", bricks.len(), mes.grid.far.nx, mes.grid.far.nz, mes.panorama.nx, mes.panorama.nz);

    // (1) The 2 m heights as measured, brick by brick.
    println!("\n(1) 2 m ground as measured, per brick in 16 x 16 blocks; residuals in byte planes, zstd at ruzstd's level");
    println!("  {:6} {:22} {:>10} {:>12} {:>12} {:>14} {:>14}", "step", "predictor", "whole road", "brick mean", "brick max", "read mean", "read max");
    for step in [0.01, 0.02, 0.05] {
        let per: Vec<Vec<Vec<Option<i64>>>> = bricks.iter().map(|b| lattice_blocks(b, step)).collect();
        for (name, p) in VARIANTS {
            let enc: Vec<Vec<u8>> = per.iter().map(|bl| stream(bl, 16, p)).collect();
            let sizes: Vec<usize> = enc.iter().map(|e| e.len()).collect();
            let mut times = Vec::new();
            for (e, bl) in enc.iter().zip(&per) {
                let t = Instant::now();
                let r = unplanes(&unzstd(e));
                let mut v = vec![0i64; 256];
                let mut sum = 0i64;
                for (j, ch) in r.chunks(256).enumerate() {
                    decode(ch, 16, p, &mut v);
                    sum = sum.wrapping_add(v[j % 256]);
                }
                times.push(t.elapsed().as_secs_f64());
                std::hint::black_box(sum);
                // (a check: the first block back as it was)
                if let Some(b0) = bl.first() {
                    let mut back = vec![0i64; 256];
                    decode(&r[..256], 16, p, &mut back);
                    assert!(b0.iter().zip(&back).all(|(q, v)| q.is_none_or(|q| q == *v)), "{name}: does not read back");
                }
            }
            let whole: usize = sizes.iter().sum();
            let n = sizes.len().max(1);
            println!(
                "  {:4.0} cm {name:22} {} {:9.1} kB {:9.1} kB {:11.2} ms {:11.2} ms",
                step * 100.0,
                mb(whole),
                whole as f64 / n as f64 / 1e3,
                *sizes.iter().max().unwrap_or(&0) as f64 / 1e3,
                1e3 * times.iter().sum::<f64>() / n as f64,
                1e3 * times.iter().cloned().fold(0.0, f64::max)
            );
            // (the whole road's residuals in one stream, for zstd -19 beside it)
            let mut r = Vec::new();
            for bl in &per {
                for b in bl {
                    encode(b, 16, p, &mut r);
                }
            }
            write(&format!("h-fine-{:.0}cm-{}", step * 100.0, name.split(' ').next().unwrap()), &planes(&r));
        }
        let mut mask = Vec::new();
        for bl in &per {
            for b in bl {
                for c in b.chunks(8) {
                    mask.push(c.iter().enumerate().fold(0u8, |m, (k, v)| m | ((v.is_none() as u8) << k)));
                }
            }
        }
        println!("  {:4.0} cm bitmap of nodes without a value: {}", step * 100.0, mb(zstd1(&mask).len()));
    }

    // The far field and the panorama, whole, in 64 x 64 blocks.
    println!("\n    far field (16 m) and panorama (60 m), whole, in 64 x 64 blocks");
    for (g, d, steps) in [("far", &mes.grid.far, [0.01, 0.02, 0.05]), ("pano", &mes.panorama, [0.10, 0.20, 0.50])] {
        for step in steps {
            let bl = dense_blocks(d, step, 64);
            let mut line = format!("  {g:4} {:3.0} cm:", step * 100.0);
            for (name, p) in VARIANTS {
                line += &format!("  {} {}", name.split(' ').next().unwrap(), mb(stream(&bl, 64, p).len()));
                let mut r = Vec::new();
                for b in &bl {
                    encode(b, 64, p, &mut r);
                }
                write(&format!("h-{g}-{:.0}cm-{}", step * 100.0, name.split(' ').next().unwrap()), &planes(&r));
            }
            println!("{line}");
        }
    }

    // (2) The carving: final less measured in the scene's unit (cm; the panorama dm), zero
    // where nothing was carved; per brick for the 2 m ground.
    println!("\n(2) carving (final less measured; whole cm, the panorama dm)");
    let fb: Vec<Lattice> = cells.iter().map(|&c| world::cut_ground(&fin.grid.fine, &f, c)).collect();
    let (mut carved, mut all, mut runs_total, mut dense_total, mut maxc) = (0usize, 0usize, 0usize, 0usize, 0i64);
    let mut runs_road = Vec::new();
    for (fbk, mbk) in fb.iter().zip(&bricks) {
        let mut t: Vec<(usize, usize)> = mbk.tiles().collect();
        t.sort_by_key(|&(i, k)| (k, i));
        let mut vals = Vec::new();
        for (i, k) in t {
            for (&x, &y) in fbk.tile_values(i, k).unwrap().iter().zip(mbk.tile_values(i, k).unwrap()) {
                vals.push(match (q_of(x, 0.01), q_of(y, 0.01)) {
                    (Some(a), Some(b)) => a - b,
                    _ => 0,
                });
            }
        }
        let mut runs = Vec::new();
        let mut zeros = 0u64;
        for &v in &vals {
            all += 1;
            if v == 0 {
                zeros += 1;
            } else {
                carved += 1;
                maxc = maxc.max(v.abs());
                varint(&mut runs, zeros);
                varint(&mut runs, ((v << 1) ^ (v >> 63)) as u64);
                zeros = 0;
            }
        }
        varint(&mut runs, zeros);
        runs_total += zstd1(&runs).len();
        dense_total += zstd1(&planes(&vals)).len();
        runs_road.extend(runs);
    }
    write("c-fine-runs", &runs_road);
    println!("  2 m, per brick: {carved} of {all} nodes carved ({:.1} %), at most {maxc} cm; dense planes {}, zero runs {}", 100.0 * carved as f64 / all.max(1) as f64, mb(dense_total), mb(runs_total));
    for (g, fd, md, step) in [("far", &fin.grid.far, &mes.grid.far, 0.01), ("pano", &fin.panorama, &mes.panorama, 0.10)] {
        let vals: Vec<i64> = fd.h.iter().zip(&md.h).map(|(&x, &y)| match (q_of(x, step), q_of(y, step)) {
            (Some(a), Some(b)) => a - b,
            _ => 0,
        }).collect();
        let nz = vals.iter().filter(|&&v| v != 0).count();
        let mut runs = Vec::new();
        let mut zeros = 0u64;
        for &v in &vals {
            if v == 0 {
                zeros += 1;
            } else {
                varint(&mut runs, zeros);
                varint(&mut runs, ((v << 1) ^ (v >> 63)) as u64);
                zeros = 0;
            }
        }
        varint(&mut runs, zeros);
        println!("  {g:4}, whole: {nz} of {} nodes carved ({:.1} %); dense planes {}, zero runs {}", vals.len(), 100.0 * nz as f64 / vals.len().max(1) as f64, mb(zstd1(&planes(&vals)).len()), mb(zstd1(&runs).len()));
        write(&format!("c-{g}-runs"), &runs);
    }

    // (3) The 2 m ground joined (heights at a step plus carving) against the baker's, over
    // the whole lattice. A: carving against the heights at 1 cm, zero where nothing was
    // carved (off by the step's rounding everywhere). B: where carved, the carving taken
    // against the heights as stored (exact there); zero elsewhere.
    println!("\n(3) 2 m ground joined against the baker's, every node with a value");
    for step in [0.01, 0.02, 0.05] {
        let s = (step * 100.0f64).round() as i64;
        let (mut n, mut sa, mut ma, mut sb, mut mxb, mut nc) = (0usize, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0usize);
        for (i, k) in fl.tiles() {
            for (&x, &y) in fin.grid.fine.tile_values(i, k).unwrap().iter().zip(fl.tile_values(i, k).unwrap()) {
                let (Some(fc), Some(mc)) = (q_of(x, 0.01), q_of(y, 0.01)) else { continue };
                let stored = (mc as f64 / s as f64).round() as i64 * s;
                let ea = (stored + (fc - mc) - fc) as f64 / 100.0;
                let eb = if fc != mc { 0.0 } else { (stored - fc) as f64 / 100.0 };
                nc += (fc != mc) as usize;
                n += 1;
                sa += ea * ea;
                sb += eb * eb;
                ma = ma.max(ea.abs());
                mxb = mxb.max(eb.abs());
            }
        }
        println!("  {:2.0} cm: A max {:.3} m, RMS {:.4} m;  B max {:.3} m, RMS {:.4} m (exact on the {nc} carved nodes)", step * 100.0, ma, (sa / n.max(1) as f64).sqrt(), mxb, (sb / n.max(1) as f64).sqrt());
    }
}

/// The compressors behind the row delta at 1 cm, per brick.
fn codecs(bricks: &[Lattice]) {
    let per: Vec<Vec<u8>> = bricks
        .iter()
        .map(|b| {
            let mut r = Vec::new();
            for bl in lattice_blocks(b, 0.01) {
                encode(&bl, 16, Pred::Row, &mut r);
            }
            planes(&r)
        })
        .collect();
    type Dec = fn(&[u8]) -> Vec<u8>;
    let cands: [(&str, Box<dyn Fn(&[u8]) -> Vec<u8>>, Dec); 4] = [
        ("zstd (ruzstd, fastest)", Box::new(zstd1), unzstd),
        ("deflate 1 (miniz_oxide)", Box::new(|b: &[u8]| miniz_oxide::deflate::compress_to_vec(b, 1)), |b| miniz_oxide::inflate::decompress_to_vec(b).unwrap()),
        ("deflate 6 (miniz_oxide)", Box::new(|b: &[u8]| miniz_oxide::deflate::compress_to_vec(b, 6)), |b| miniz_oxide::inflate::decompress_to_vec(b).unwrap()),
        ("none", Box::new(|b: &[u8]| b.to_vec()), |b| b.to_vec()),
    ];
    println!("(4) compressors behind the row delta at 1 cm, {} bricks; reading a brick back = decompress + undo the delta, one thread", per.len());
    println!("  {:26} {:>10} {:>11} {:>11} {:>13} {:>13}", "compressor", "whole road", "brick mean", "brick max", "read median", "read longest");
    for (name, enc, dec) in cands {
        let packed: Vec<Vec<u8>> = per.iter().map(|b| enc(b)).collect();
        let mut times = Vec::new();
        // (three passes, each brick's best: the first touches cold memory)
        for _ in 0..3 {
            for (k, e) in packed.iter().enumerate() {
                let t = Instant::now();
                let r = unplanes(&dec(e));
                let mut v = vec![0i64; 256];
                let mut sum = 0i64;
                for ch in r.chunks(256) {
                    decode(ch, 16, Pred::Row, &mut v);
                    sum = sum.wrapping_add(v[255]);
                }
                std::hint::black_box(sum);
                let s = t.elapsed().as_secs_f64();
                if times.len() <= k {
                    times.push(s);
                } else {
                    times[k] = times[k].min(s);
                }
            }
        }
        let mut sorted = times.clone();
        sorted.sort_by(f64::total_cmp);
        let sizes: Vec<usize> = packed.iter().map(|p| p.len()).collect();
        println!(
            "  {name:26} {} {:8.1} kB {:8.1} kB {:10.2} ms {:10.2} ms",
            mb(sizes.iter().sum()),
            sizes.iter().sum::<usize>() as f64 / sizes.len() as f64 / 1e3,
            *sizes.iter().max().unwrap() as f64 / 1e3,
            1e3 * sorted[sorted.len() / 2],
            1e3 * sorted[sorted.len() - 1]
        );
    }
}
