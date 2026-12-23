//! What every device file has in common (`assets/controls/`, `assets/wheels/`, a player's
//! own): its header, and its `settings`, read figure by figure. Which figures a kind has is
//! the kind's own (the keyboard's by its table, `figures`). A file is whole: a figure missing
//! or out of range refuses it, named with its line. Fields nobody asks for are let through.

use super::shaping::rate::RiseFall;
use crate::data_file::{self, path, FileError, Reader, Seg};
use serde_json::Value;

/// The form of a kind's files this code reads (their `format`): the keyboard's second has its
/// figures under other names, its speeds in km/h.
fn format_of(kind: &str) -> f64 {
    if kind == "keyboard" {
        2.0
    } else {
        1.0
    }
}

/// A device's file, its header checked.
pub struct DeviceFile<'a> {
    reader: Reader<'a>,
    root: Value,
}

impl<'a> DeviceFile<'a> {
    /// The file of a device of `kind`, `file` its name for the errors.
    pub fn open(file: &'a str, text: &'a str, kind: &str) -> Result<DeviceFile<'a>, FileError> {
        let d = DeviceFile {
            reader: Reader { file, text },
            root: data_file::parse(file, text)?,
        };
        let r = &d.reader;
        let (format, now) = (r.num(d.value("format")?, &path("format"))?, format_of(kind));
        if format < now {
            let what = format!(
                "is {format}, an older game's form; {now} has other names and units: start again \
                 from a copy of the game's {kind}.json"
            );
            return Err(r.at("format", what));
        }
        if format != now {
            return Err(r.at("format", format!("should be {now}, is {format}")));
        }
        r.positive(d.value("revision")?, &path("revision"))?;
        let is = r.str(&d.root, &[], "kind")?;
        if is != kind {
            return Err(r.at("kind", format!("should be \"{kind}\", is \"{is}\"")));
        }
        r.str(&d.root, &[], "name")?;
        Ok(d)
    }

    /// The value at `field`, its path as it is written (`settings.brake.rise`).
    fn value(&self, field: &str) -> Result<&Value, FileError> {
        let whole = path(field);
        let mut v = &self.root;
        for (i, seg) in whole.iter().enumerate() {
            if let Seg::Key(k) = seg {
                v = self.reader.get(v, &whole[..i], k)?;
            }
        }
        Ok(v)
    }

    /// The number at `settings.<place>` (`brake.rise`), any.
    pub fn number(&self, place: &str) -> Result<f64, FileError> {
        let field = format!("settings.{place}");
        self.reader.num(self.value(&field)?, &path(&field))
    }

    /// The refusal of the figure at `settings.<place>`.
    pub fn refused(&self, place: &str, what: String) -> FileError {
        self.reader.at(&format!("settings.{place}"), what)
    }

    /// The figure `settings.<part>.<name>`, above 0.
    pub fn figure(&self, part: &str, name: &str) -> Result<f64, FileError> {
        let field = format!("settings.{part}.{name}");
        self.reader.positive(self.value(&field)?, &path(&field))
    }

    /// The figure `settings.<part>.<name>` where 0 has a meaning (a step switched off, a
    /// margin of none): at least 0.
    pub fn from_zero(&self, part: &str, name: &str) -> Result<f64, FileError> {
        let field = format!("settings.{part}.{name}");
        let x = self.reader.num(self.value(&field)?, &path(&field))?;
        if x < 0.0 {
            return Err(self.refuse(part, name, format!("should be at least 0, is {x}")));
        }
        Ok(x)
    }

    /// The same for a share: above 0 and at most 1.
    pub fn share(&self, part: &str, name: &str) -> Result<f64, FileError> {
        let x = self.figure(part, name)?;
        if x > 1.0 {
            return Err(self.refuse(part, name, format!("should be at most 1, is {x}")));
        }
        Ok(x)
    }

    /// The same for the end of a range: above `start`, the figure of the same part named
    /// `from`.
    pub fn above(&self, part: &str, name: &str, from: &str, start: f64) -> Result<f64, FileError> {
        let x = self.figure(part, name)?;
        if x <= start {
            let what = format!("should be above \"{from}\", {start}, is {x}");
            return Err(self.refuse(part, name, what));
        }
        Ok(x)
    }

    /// The two rates of a pedal or the handbrake.
    pub fn rise_fall(&self, part: &str) -> Result<RiseFall, FileError> {
        Ok(RiseFall {
            rise: self.figure(part, "rise")?,
            fall: self.figure(part, "fall")?,
        })
    }

    fn refuse(&self, part: &str, name: &str, what: String) -> FileError {
        self.refused(&format!("{part}.{name}"), what)
    }
}

/// `text`, a device's file, with one edit: for the kinds' own tests.
#[cfg(test)]
pub fn edited(text: &str, edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).unwrap();
    edit(&mut v);
    serde_json::to_string_pretty(&v).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FILE: &str = r#"{
  "format": 1,
  "revision": 1,
  "kind": "wheel",
  "name": "Mine",
  "settings": { "a": { "b": { "rise": 2, "fall": 3 }, "from": 4, "full": 5 } }
}"#;

    #[test]
    fn figures_are_read_at_any_depth() {
        let d = DeviceFile::open("f.json", FILE, "wheel").unwrap();
        let both = RiseFall {
            rise: 2.0,
            fall: 3.0,
        };
        assert_eq!(d.rise_fall("a.b"), Ok(both));
        assert_eq!(d.above("a", "full", "from", 4.0), Ok(5.0));
        let e = d.above("a", "full", "from", 5.0).unwrap_err();
        assert_eq!((e.field.as_str(), e.line), ("settings.a.full", 6));
        let e = d.share("a", "from").unwrap_err();
        assert_eq!(e.field, "settings.a.from");
        let e = d.figure("a.b", "limit").unwrap_err();
        assert_eq!(e.field, "settings.a.b");
        assert!(e.what.contains("\"limit\" is missing"), "{e}");
    }

    #[test]
    fn a_wrong_header_is_refused_with_its_field() {
        let field = |edit: fn(&mut Value)| {
            let text = edited(FILE, edit);
            let refused = DeviceFile::open("f.json", &text, "wheel").err();
            refused.expect("refused").field
        };
        assert_eq!(field(|v| v["kind"] = json!("keyboard")), "kind");
        assert_eq!(field(|v| v["format"] = json!(2)), "format");
        assert_eq!(field(|v| v["revision"] = json!(0)), "revision");
        assert_eq!(field(|v| v["name"] = json!(3)), "name");
    }
}
