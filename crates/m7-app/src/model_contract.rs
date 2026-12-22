//! The names in a car model's GLB file: one table for the file written (`model_export`) and
//! the file read (`models`). `docs/developing.md` ("Car models as GLB files") lists them for
//! whoever edits the files; a name outside it is refused when a file is read.

use crate::cars::CarKind;
use crate::vehicles::{VehicleKind, ROLE_COLOURS};

/// The wheels, in the physics' order.
pub const WHEELS: [&str; 4] = ["wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"];

/// The materials with a name of their own, beside the shared colours' (`ROLE_COLOURS`).
pub const PAINT: &str = "paint";
pub const GLASS: &str = "glass";
/// The corners carry the colours.
pub const CORNERS: &str = "vertex_colours";
/// The end of a dull surface's material name.
pub const MATT_SUFFIX: &str = "_matt";

/// The nodes of one file.
pub struct Contract {
    /// The one root's name: the kind's or the car's.
    pub root: &'static str,
    /// The parts it must have.
    pub parts: Vec<&'static str>,
    /// Those it may have beside them.
    pub may: Vec<&'static str>,
    /// The parts that may come again as `NAME_2`, `NAME_3`, ... (those that do not move).
    pub repeats: Vec<&'static str>,
}

impl Contract {
    /// Whether a node (not the root) may have this name.
    pub fn knows(&self, name: &str) -> bool {
        let has = |n: &str| self.parts.contains(&n) || self.may.contains(&n);
        has(name) || self.repeats.contains(&without_count(name))
    }
}

/// A name without the `_2`, `_3`, ... of a repeat. (Up to `_99`: longer numbers are shares
/// and colours, `paint_139`, `c_131314`.)
pub fn without_count(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((base, n)) if matches!(n.parse::<u32>(), Ok(2..=99)) && !n.starts_with('0') => base,
        _ => name,
    }
}

/// A parked vehicle's file.
pub fn parked(kind: VehicleKind) -> Contract {
    let mut parts = vec!["body", "glass"];
    parts.extend(WHEELS);
    Contract {
        root: kind.name(),
        parts,
        may: Vec::new(),
        repeats: Vec::new(),
    }
}

/// A driven car's file: the parts every car has, and each car's own.
pub fn driven(kind: CarKind) -> Contract {
    let mut parts = vec!["body", "glass"];
    parts.extend(WHEELS);
    parts.extend(match kind {
        CarKind::Roadster => &["wing_fl", "wing_fr"][..],
        CarKind::Hatchback4x4 => &["cabin", "steering_wheel", "axle_rear"],
        CarKind::CityCar => &[
            "steering_wheel",
            "needle_speed",
            "gear_lever",
            "roof_fabric",
            "roof_lining",
            "cabin_closed",
            "cabin_closed_trim",
            "cabin_open",
            "cabin_open_trim",
        ],
        CarKind::CupHatchback => &[
            "cabin",
            "cabin_trim",
            "steering_wheel",
            "needle_revs",
            "gear_lever",
            "shift_lamp_1",
            "shift_lamp_2",
            "shift_lamp_3",
            "shift_lamp_4",
            "shift_lamp_5",
        ],
        CarKind::Saloon => &[
            "cabin",
            "cabin_trim",
            "steering_wheel",
            "needle_speed",
            "needle_revs",
            "gear_lever",
            "axle_rear",
        ],
        CarKind::Bus => &[
            "cabin",
            "cabin_trim",
            "steering_wheel",
            "needle_speed",
            "gear_lever",
        ],
    });
    let still = |n: &&str| matches!(*n, "body" | "glass") || n.starts_with("cabin");
    Contract {
        root: kind.key(),
        repeats: parts.iter().copied().filter(still).collect(),
        parts,
        // Moving parts that a car's cabin built in code may lack (`model_car` turns them by
        // the car's own figures, or says why it cannot); and the views: the game keeps its
        // own.
        may: vec![
            "steering_wheel",
            "needle_speed",
            "needle_revs",
            "gear_lever",
            "camera_forward",
            "camera_back",
        ],
    }
}

/// What a material's name says it is. A name is one of these, then `_matt` or `_rNN` (a
/// dull surface, or the roughness in hundredths) if need be, then `_2`, `_3`, ... up to
/// `_99` for a repeat:
///
/// - `paint`: the body colour;
/// - `paint_` and three digits or more: a share of the body colour (`share`);
/// - `glass`, `vertex_colours`, the shared colours' (`ROLE_COLOURS`);
/// - `c_` and six hexadecimal digits, or eight with the opacity.
///
/// (Digits right after `paint_` are always a share: the plain paint has no repeat.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MaterialIs {
    /// The body colour times this share, in sRGB.
    Paint(f32),
    /// The windows' (drawn in the colour the file gives it).
    Glass,
    /// Any other: drawn in the colour the file gives it.
    Fixed,
}

/// The share its digits say: the point comes after the first one (`070` is 0.70, `110` is
/// 1.10, `0925` is 0.925).
fn share(digits: &str) -> Option<f32> {
    format!("{}.{}", digits.get(..1)?, digits.get(1..)?)
        .parse()
        .ok()
}

/// The name of a share of the paint: the fewest digits (at least three) whose share `fits`.
/// None: none does.
pub fn paint_name(near: f32, fits: impl Fn(f32) -> bool) -> Option<String> {
    if fits(1.0) {
        return Some(PAINT.into());
    }
    (2..=8)
        .map(|places| format!("{near:.places$}").replacen('.', "", 1))
        .find(|digits| near < 9.0 && share(digits).is_some_and(&fits))
        .map(|digits| format!("{PAINT}_{digits}"))
}

/// A material's name read; the error says what is wrong with it.
pub fn material(name: &str) -> Result<MaterialIs, String> {
    let unknown = || format!("material \"{name}\" is not in the contract");
    let run = |s: &str, is: fn(&u8) -> bool| s.bytes().take_while(is).count();
    if let Some(rest) = name.strip_prefix(PAINT) {
        let digits = rest.strip_prefix('_').unwrap_or_default();
        let (digits, tail) = digits.split_at(run(digits, u8::is_ascii_digit));
        let (is, tail) = match digits.len() {
            0 => (Some(1.0), rest),
            1 | 2 => {
                return Err(format!(
                    "material \"{name}\": a share of the paint has three digits or more, the \
                     first before the point (paint_070 is 0.70, paint_110 is 1.10)"
                ));
            }
            _ => (share(digits), tail),
        };
        return match is {
            Some(k) if ends_well(tail) => Ok(MaterialIs::Paint(k)),
            _ => Err(unknown()),
        };
    }
    if name.strip_prefix(GLASS).is_some_and(ends_well) {
        return Ok(MaterialIs::Glass);
    }
    let fixed = [CORNERS]
        .into_iter()
        .chain(ROLE_COLOURS.iter().map(|(n, _)| *n))
        .any(|base| name.strip_prefix(base).is_some_and(ends_well));
    let colour = name.strip_prefix("c_").is_some_and(|rest| {
        let n = run(rest, u8::is_ascii_hexdigit);
        matches!(n, 6 | 8) && ends_well(&rest[n..])
    });
    if fixed || colour {
        Ok(MaterialIs::Fixed)
    } else {
        Err(unknown())
    }
}

/// Whether what follows a material's own name is a surface, a repeat, both or nothing.
fn ends_well(tail: &str) -> bool {
    let tail = match tail.strip_prefix(MATT_SUFFIX) {
        Some(t) => t,
        None => match tail.strip_prefix("_r") {
            Some(t) if t.len() >= 2 && t.bytes().take(2).all(|b| b.is_ascii_digit()) => &t[2..],
            Some(_) => return false,
            None => tail,
        },
    };
    tail.is_empty() || without_count(tail).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_names() {
        for (name, share) in [
            ("paint", 1.0),
            ("paint_r45", 1.0),
            ("paint_matt", 1.0),
            ("paint_r45_2", 1.0),
            ("paint_070", 0.70),
            ("paint_0925", 0.925),
            ("paint_100", 1.0),
            ("paint_110_matt", 1.10),
            ("paint_070_r45", 0.70),
            ("paint_055_2", 0.55),
            ("paint_0925_r60_12", 0.925),
        ] {
            assert_eq!(material(name), Ok(MaterialIs::Paint(share)), "{name}");
        }
        assert_eq!(material("glass"), Ok(MaterialIs::Glass));
        assert_eq!(material("glass_r10_2"), Ok(MaterialIs::Glass));
        for name in [
            "tyre",
            "dark_r55",
            "dark_matt",
            "dark_matt_3",
            "chrome_2",
            "c_0A0B0C",
            "c_0A0B0C_matt",
            "c_0A0B0C80",
            "c_131314",
            "c_131314_r55_2",
            "vertex_colours_matt",
        ] {
            assert_eq!(material(name), Ok(MaterialIs::Fixed), "{name}");
        }
        for name in ["paint_70", "paint_07", "paint_7", "paint_70_matt"] {
            let e = material(name).unwrap_err();
            assert!(
                e.contains(name) && e.contains("three digits or more"),
                "{e}"
            );
        }
        for name in [
            "Material",
            "paint.001",
            "paint_",
            "paint_red",
            "paint_070_",
            "paint_070_1",
            "paint_070_002",
            "paintwork",
            "tyre_",
            "tyres",
            "c_12",
            "c_0A0B0C8",
            "c_GG0000",
            "glass_r5",
            "glass_r55x",
            "glass_2_matt",
            "",
            "\u{e9}t\u{e9}",
            "paint_\u{e9}",
            "glass_r\u{e9}\u{e9}",
        ] {
            let e = material(name).unwrap_err();
            assert!(e.contains("is not in the contract"), "{name}: {e}");
        }
    }

    /// Every share comes back from its name to the bit, in the fewest digits.
    #[test]
    fn shares_and_their_names() {
        for (k, name) in [
            (1.0, "paint"),
            (0.7, "paint_070"),
            (0.55, "paint_055"),
            (0.925, "paint_0925"),
            (1.1, "paint_110"),
            (0.05, "paint_005"),
            (0.1234567, "paint_01234567"),
        ] {
            let got = paint_name(k, |x| x == k).unwrap();
            assert_eq!(got, name);
            assert_eq!(material(&got), Ok(MaterialIs::Paint(k)));
        }
        assert_eq!(paint_name(0.7, |_| false), None);
    }

    #[test]
    fn node_names() {
        let saloon = driven(CarKind::Saloon);
        for name in ["body", "cabin_trim_2", "camera_back", "needle_revs"] {
            assert!(saloon.knows(name), "{name}");
        }
        for name in [
            "wheel_fl_2",
            "steering_wheel_2",
            "Cube",
            "body.001",
            "shift_lamp_1",
            "part_1",
            "cabin_1",
        ] {
            assert!(!saloon.knows(name), "{name}");
        }
        let parked = parked(VehicleKind::Saloon);
        assert!(parked.knows("wheel_rr") && !parked.knows("body_2") && !parked.knows("cabin"));
    }
}
