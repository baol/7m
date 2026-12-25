//! PROTOTYPE for a size decision: the pictures in FOLDER/osm written again at each setting
//! into OUT/<setting>/ (lossless files the game reads), with the bytes each would take.
use m7_scene::topview::{TopList, TopPicture};
use std::collections::BTreeMap;
use std::path::Path;

fn jpeg(p: &TopPicture, q: u8) -> Vec<u8> {
    let rgb: Vec<u8> = p.rgba.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
    let mut b = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, q).encode(&rgb, p.size, p.size, image::ExtendedColorType::Rgb8).unwrap();
    b
}
/// The alpha, deflated (nothing when all of it is opaque).
fn alpha(p: &TopPicture) -> usize {
    let a: Vec<u8> = p.rgba.chunks_exact(4).map(|c| c[3]).collect();
    if a.iter().all(|&v| v == 255) { 0 } else { miniz_oxide::deflate::compress_to_vec_zlib(&a, 9).len() }
}
fn half(p: &TopPicture) -> TopPicture {
    TopPicture::mosaic_same(p, p.size / 2)
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let set = Path::new(&a[0]).join("osm");
    let mut rows: BTreeMap<(String, u8), (usize, usize)> = BTreeMap::new();
    let (mut enc, mut dec) = (0.0, 0.0);
    let settings: [(&str, bool, Option<u8>); 6] = [("full", false, None), ("half", true, None), ("jpeg75", false, Some(75)), ("jpeg50", false, Some(50)), ("half-jpeg75", true, Some(75)), ("jpeg85", false, Some(85))];
    let mut lists: BTreeMap<String, BTreeMap<m7_scene::s2cell::Cell, Vec<(m7_scene::s2cell::Cell, u64)>>> = BTreeMap::new();
    for level in ["13", "11", "9"] {
        for e in std::fs::read_dir(set.join(level)).unwrap().flatten() {
            if !e.file_name().to_string_lossy().ends_with(".top.m7p") { continue }
            let p = TopPicture::from_bytes(&std::fs::read(e.path()).unwrap()).unwrap();
            for (name, small, q) in &settings {
                let mut v = if *small { half(&p) } else { p.clone() };
                let bytes = match q {
                    None => v.to_bytes().len(),
                    Some(q) => {
                        let t = std::time::Instant::now();
                        let j = jpeg(&v, *q);
                        enc += t.elapsed().as_secs_f64();
                        let t = std::time::Instant::now();
                        let back = image::load_from_memory_with_format(&j, image::ImageFormat::Jpeg).unwrap().to_rgb8();
                        dec += t.elapsed().as_secs_f64();
                        for (o, i) in v.rgba.chunks_exact_mut(4).zip(back.pixels()) { o[..3].copy_from_slice(&i.0) }
                        42 + j.len() + alpha(&v)
                    }
                };
                let r = rows.entry((name.to_string(), p.cell.level)).or_default();
                r.0 += 1;
                r.1 += bytes;
                let b = v.to_bytes();
                let sum = TopPicture::checksum(&b);
                let f = Path::new(&a[1]).join(name).join("osm").join(TopPicture::path(v.cell, sum));
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, &b).unwrap();
                lists.entry(name.to_string()).or_default().entry(v.cell.parent(5)).or_default().push((v.cell, sum));
            }
        }
    }
    for (name, l) in lists {
        for (cell, mut pictures) in l {
            pictures.sort();
            let f = Path::new(&a[1]).join(&name).join("osm").join(TopList::path(cell));
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, TopList { cell, pictures }.to_bytes()).unwrap();
        }
    }
    for ((n, l), (k, b)) in rows { println!("{n:12} level {l:2} {k:4} pictures {:9.3} MB", b as f64 / 1e6) }
    println!("jpeg: encode {enc:.1} s, decode {dec:.1} s, all of them, one thread");
}
