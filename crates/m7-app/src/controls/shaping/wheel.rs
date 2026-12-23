//! A steering wheel and its pedals: the driver's hands and feet are the shaping, so their
//! positions are used as they are. The handbrake alone moves at rates, which are data
//! (`WheelFeel`), the `settings` of the wheel's device file (`assets/wheels/wheel.json`).

use super::rate::RiseFall;
use super::RawInput;
use crate::controls::device_file::DeviceFile;
use crate::data_file::FileError;
use std::sync::OnceLock;

/// The game's own file, built in.
const BUILT_IN: &str = include_str!("../../../../../assets/wheels/wheel.json");

/// How a wheel moves the controls, where it is not the hands that do. (What the player sets
/// for theirs in the Controller tab is `crate::wheel::WheelSettings`.) The game's own figures
/// are assumed: carried unchanged from the shaping before this module, no measured basis is
/// recorded for them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelFeel {
    /// The handbrake, while a wheel's pedals are in use (`Hands::step`).
    pub handbrake: RiseFall,
}

impl WheelFeel {
    /// The settings of a wheel's file, `file` its name for the errors; whole, as every
    /// device's (`DeviceFile`).
    pub fn from_text(file: &str, text: &str) -> Result<WheelFeel, FileError> {
        let f = DeviceFile::open(file, text, "wheel")?;
        Ok(WheelFeel {
            handbrake: f.rise_fall("handbrake")?,
        })
    }

    /// The game's own settings.
    pub fn built_in() -> &'static WheelFeel {
        static WHEEL: OnceLock<WheelFeel> = OnceLock::new();
        WHEEL.get_or_init(|| {
            WheelFeel::from_text("assets/wheels/wheel.json", BUILT_IN)
                .unwrap_or_else(|e| panic!("{e}"))
        })
    }
}

/// The steering: the road-wheel lock fraction the wheel asks for.
pub fn wheel_steer(raw: &RawInput) -> f64 {
    raw.steer.clamp(-1.0, 1.0)
}

/// (throttle, brake) from the pedals.
pub fn wheel_pedals(raw: &RawInput) -> (f64, f64) {
    (raw.throttle.clamp(0.0, 1.0), raw.brake.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file;
    use crate::controls::settings::{Settings, WHEEL_FIXTURE};
    use serde_json::{json, Value};

    /// The frozen figures, each written down here and nowhere else in the code. They never
    /// change: a new default is a change of the game's file alone.
    #[test]
    fn the_fixtures_figures() {
        let expected = WheelFeel {
            handbrake: RiseFall {
                rise: 10.0,
                fall: 10.0,
            },
        };
        let read = WheelFeel::from_text("wheel.json", WHEEL_FIXTURE);
        assert_eq!(read, Ok(expected));
        assert_eq!(Settings::fixture().wheel, expected);
    }

    #[test]
    fn a_wrong_file_is_refused_with_its_field() {
        let refused = |edit: fn(&mut Value)| {
            let text = device_file::edited(WHEEL_FIXTURE, edit);
            WheelFeel::from_text("wheel.json", &text).unwrap_err()
        };
        let e = refused(|v| v["settings"]["handbrake"] = json!({ "fall": 10 }));
        assert_eq!(e.field, "settings.handbrake");
        assert!(e.what.contains("\"rise\" is missing"), "{e}");
        let e = refused(|v| v["settings"]["handbrake"]["fall"] = json!(-1));
        assert_eq!(e.field, "settings.handbrake.fall");
        assert_eq!(refused(|v| v["kind"] = json!("controller")).field, "kind");
    }
}
