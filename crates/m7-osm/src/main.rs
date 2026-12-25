//! `m7-osm OUT_DIR DATA_DIR...`: the map's own folder of the scene bricks (`OUT_DIR/osm/`)
//! from the map's files of these data folders. It reads nothing else in them.

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, folders @ ..] = args.as_slice() else { usage() };
    if folders.is_empty() || args.iter().any(|a| a.starts_with('-')) {
        usage();
    }
    let folders: Vec<&Path> = folders.iter().map(Path::new).collect();
    match m7_osm::write(&folders, Path::new(out)) {
        Ok(w) => println!("{out}/osm: {} bricks of {} map elements, {:.2} MB", w.bricks, w.elements, w.bytes as f64 / 1e6),
        Err(e) => {
            eprintln!("m7-osm: {e}");
            std::process::exit(1);
        }
    }
}

fn usage() -> ! {
    eprintln!("usage: m7-osm OUT_DIR DATA_DIR...\n  writes OUT_DIR/osm/ from the map's files ({}) of the data folders, all regions in one run", m7_osm::FILES.join(", "));
    std::process::exit(2);
}
