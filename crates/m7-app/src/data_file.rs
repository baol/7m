//! Data files read with their mistakes named: a field missing, of the wrong kind or out
//! of range is refused with the file's name, the line [1-based] and the field's path
//! (`checkpoints[2].line`), so a file edited by hand says where it is wrong. The one way
//! the game reads its data files (`challenge_file` and the devices' figures now; setups
//! and bindings to follow).

use serde_json::{Map, Value};

/// A part of a field's path in the file.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Key(String),
    Idx(usize),
}

/// A file refused: its name, the line [1-based] and the field, and what is wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct FileError {
    pub file: String,
    pub line: usize,
    pub field: String,
    pub what: String,
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.field.is_empty() {
            write!(f, "{}:{}: {}", self.file, self.line, self.what)
        } else {
            write!(
                f,
                "{}:{}: {}: {}",
                self.file, self.line, self.field, self.what
            )
        }
    }
}

/// A file's text read as JSON, or refused with the line where it stops being JSON.
pub fn parse(file: &str, text: &str) -> Result<Value, FileError> {
    serde_json::from_str(text).map_err(|e| FileError {
        file: file.to_string(),
        line: e.line(),
        field: String::new(),
        what: format!("not JSON: {e}"),
    })
}

/// Round to 6 significant digits (hides float noise in values written or reported).
pub fn sig(x: f64) -> f64 {
    digits(x, 6)
}

/// Round to `n` significant digits.
pub fn digits(x: f64, n: i32) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let d = n - 1 - x.abs().log10().floor() as i32;
    let k = 10f64.powi(d);
    (x * k).round() / k
}

/// A field's path from how it is written (`legs[0].osm_ways`).
pub fn path(s: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    for part in s.split('.').filter(|p| !p.is_empty()) {
        let mut it = part.split('[');
        if let Some(k) = it.next().filter(|k| !k.is_empty()) {
            out.push(key(k));
        }
        out.extend(
            it.filter_map(|i| i.trim_end_matches(']').parse().ok())
                .map(Seg::Idx),
        );
    }
    out
}

/// Where a file's fields are read from: its name and text, for the errors.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub file: &'a str,
    pub text: &'a str,
}

/// A field's name as a part of its path.
pub fn key(k: &str) -> Seg {
    Seg::Key(k.to_string())
}

/// A path one part further down.
pub fn join(p: &[Seg], s: Seg) -> Vec<Seg> {
    let mut v = p.to_vec();
    v.push(s);
    v
}

impl Reader<'_> {
    /// The error at a field given as it is written (`checkpoints[3].line`).
    pub fn at(&self, field: &str, what: String) -> FileError {
        self.err(&path(field), what)
    }

    pub fn err(&self, path: &[Seg], what: String) -> FileError {
        FileError {
            file: self.file.to_string(),
            line: line_of(self.text, path),
            field: field_name(path),
            what,
        }
    }

    /// The field `k` of the object at `path`.
    pub fn get<'v>(&self, v: &'v Value, path: &[Seg], k: &str) -> Result<&'v Value, FileError> {
        let o: &Map<String, Value> = v
            .as_object()
            .ok_or_else(|| self.err(path, "should be an object".into()))?;
        o.get(k)
            .ok_or_else(|| self.err(path, format!("field \"{k}\" is missing")))
    }

    pub fn opt<'v>(&self, v: &'v Value, k: &str) -> Option<&'v Value> {
        v.get(k).filter(|x| !x.is_null())
    }

    pub fn str<'v>(&self, v: &'v Value, path: &[Seg], k: &str) -> Result<&'v str, FileError> {
        let p = join(path, key(k));
        self.get(v, path, k)?
            .as_str()
            .ok_or_else(|| self.err(&p, "should be text".into()))
    }

    pub fn num(&self, v: &Value, path: &[Seg]) -> Result<f64, FileError> {
        v.as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| self.err(path, "should be a number".into()))
    }

    pub fn positive(&self, v: &Value, path: &[Seg]) -> Result<f64, FileError> {
        let x = self.num(v, path)?;
        if x > 0.0 {
            Ok(x)
        } else {
            Err(self.err(path, format!("should be above 0, is {x}")))
        }
    }

    pub fn bool_or(&self, v: &Value, path: &[Seg], k: &str, or: bool) -> Result<bool, FileError> {
        match self.opt(v, k) {
            None => Ok(or),
            Some(b) => b
                .as_bool()
                .ok_or_else(|| self.err(&join(path, key(k)), "should be true or false".into())),
        }
    }

    pub fn arr<'v>(&self, v: &'v Value, path: &[Seg]) -> Result<&'v Vec<Value>, FileError> {
        v.as_array()
            .ok_or_else(|| self.err(path, "should be a list".into()))
    }

    pub fn list<T>(
        &self,
        v: &Value,
        k: &str,
        each: impl Fn(&Value, &[Seg]) -> Result<T, FileError>,
    ) -> Result<Vec<T>, FileError> {
        let Some(a) = self.opt(v, k) else {
            return Ok(Vec::new());
        };
        let p = vec![key(k)];
        self.arr(a, &p)?
            .iter()
            .enumerate()
            .map(|(i, x)| each(x, &join(&p, Seg::Idx(i))))
            .collect()
    }
}

/// The field's path as written: `checkpoints[2].line`.
pub fn field_name(path: &[Seg]) -> String {
    let mut s = String::new();
    for p in path {
        match p {
            Seg::Key(k) if s.is_empty() => s += k,
            Seg::Key(k) => {
                s.push('.');
                s += k;
            }
            Seg::Idx(i) => s += &format!("[{i}]"),
        }
    }
    s
}

/// The line [1-based] where the value at `path` starts in the text (as far down the path
/// as it goes: a missing field's object).
pub fn line_of(text: &str, path: &[Seg]) -> usize {
    let b = text.as_bytes();
    let mut i = 0;
    for seg in path {
        skip_ws(b, &mut i);
        match (seg, b.get(i)) {
            (Seg::Key(k), Some(b'{')) => {
                i += 1;
                let mut found = false;
                loop {
                    skip_ws(b, &mut i);
                    if b.get(i) != Some(&b'"') {
                        break;
                    }
                    let start = i;
                    skip_value(b, &mut i);
                    let name = serde_json::from_slice::<String>(&b[start..i]).unwrap_or_default();
                    skip_ws(b, &mut i);
                    i += 1; // ':'
                    skip_ws(b, &mut i);
                    if &name == k {
                        found = true;
                        break;
                    }
                    skip_value(b, &mut i);
                    skip_ws(b, &mut i);
                    if b.get(i) == Some(&b',') {
                        i += 1;
                    }
                }
                if !found {
                    break;
                }
            }
            (Seg::Idx(n), Some(b'[')) => {
                i += 1;
                for _ in 0..*n {
                    skip_ws(b, &mut i);
                    skip_value(b, &mut i);
                    skip_ws(b, &mut i);
                    if b.get(i) == Some(&b',') {
                        i += 1;
                    }
                }
                skip_ws(b, &mut i);
            }
            _ => break,
        }
    }
    1 + b[..i.min(b.len())].iter().filter(|&&c| c == b'\n').count()
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while b.get(*i).is_some_and(|c| c.is_ascii_whitespace()) {
        *i += 1;
    }
}

/// Past one value (a string, a number, a word, an object or a list).
fn skip_value(b: &[u8], i: &mut usize) {
    let mut depth = 0usize;
    let mut in_str = false;
    while let Some(&c) = b.get(*i) {
        *i += 1;
        if in_str {
            match c {
                b'\\' => *i += 1,
                b'"' => {
                    in_str = false;
                    if depth == 0 {
                        return;
                    }
                }
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return;
                }
            }
            b',' | b':' if depth == 0 => {
                *i -= 1;
                return;
            }
            c if depth == 0 && c.is_ascii_whitespace() => return,
            _ => {}
        }
    }
}
