//! The reader of `car.ron` (`car_file`): what a wrong file is told, what a file written out
//! again keeps, and that a player's change is taken on every car.

use m7_physics::car_file::{notation, CarFile};
use m7_physics::Car;

const CARS: [&str; 6] = ["scheggia", "camoscio", "piera", "peperina", "paciosa", "bus"];

fn text(key: &str) -> String {
    let path = format!("{}/../../assets/cars/{key}/car.ron", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

/// What the reader says of la Piera's file with `from` changed to `to`.
fn said(from: &str, to: &str) -> String {
    let good = text("piera");
    assert!(good.contains(from), "{from}");
    match CarFile::read("piera/car.ron", &good.replacen(from, to, 1)) {
        Ok(_) => panic!("{to}: taken"),
        Err(e) => e.to_string(),
    }
}

fn line_of(what: &str) -> String {
    let n = text("piera").lines().position(|l| l.contains(what)).unwrap();
    format!("piera/car.ron, line {}:", n + 1)
}

#[test]
fn a_wrong_file_is_told_where_and_why() {
    let e = said("wheelbase:", "wheelbas:");
    assert!(e.starts_with(&line_of("wheelbase:")) && e.contains("wheelbas"), "{e}");
    let e = said("clamp_node: \"LC\"", "clamp_node: \"LX\"");
    assert!(e.starts_with(&line_of("clamp_node:")) && e.contains("\"LX\" is no node"), "{e}");
    let e = said("format: 1", "format: 2");
    assert!(e.contains("format 2") && e.contains("reads format 1"), "{e}");
    let e = said("wheelbase: 1.84", "wheelbase: 0.0");
    assert!(e.contains("wheelbase: 0 is no length"), "{e}");
    let e = said("TransverseLeaf(", "AirSprings(");
    assert!(e.starts_with(&line_of("TransverseLeaf(")) && e.contains("AirSprings"), "{e}");
}

/// Every fault that can be told is told at once, not the first alone.
#[test]
fn every_fault_is_told_at_once() {
    let bad = text("piera").replacen("wheelbase: 1.84", "wheelbase: 0.0", 1).replacen("clamp_node: \"LC\"", "clamp_node: \"LX\"", 1);
    let e = CarFile::read("piera/car.ron", &bad).unwrap_err().to_string();
    assert_eq!(e.lines().count(), 2, "{e}");
}

/// A car written out and read again is the same car to the bit.
#[test]
fn a_file_written_again_keeps_every_figure() {
    for key in CARS {
        let car = CarFile::of_the_repository(key);
        let again = CarFile::read(key, &notation().to_string_pretty(&car, ron::ser::PrettyConfig::new()).unwrap()).unwrap();
        assert_eq!(format!("{car:?}"), format!("{again:?}"), "{key}");
    }
}

/// Parameters changed while driving are taken on every car, and one that is no number is
/// refused.
#[test]
fn every_car_takes_a_change_while_driving() {
    for key in CARS {
        let mut car = Car::new(CarFile::of_the_repository(key).params());
        let mut p = car.params().clone();
        p.tyre_front.mux *= 0.99;
        car.apply_params(p.clone()).unwrap_or_else(|e| panic!("{key}: {e}"));
        for wrong in [f64::NAN, f64::INFINITY] {
            p.tyre_front.mux = wrong;
            assert!(car.apply_params(p.clone()).is_err(), "{key}: {wrong} taken");
        }
    }
}
