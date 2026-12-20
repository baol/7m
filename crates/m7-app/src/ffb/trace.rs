//! Torque traces: what the feel stage is given each drawn frame, written while driving
//! (`--ffb-record FILE`) and replayed through the feel stage and the writer
//! (`--ffb-trace FILE`). Pure code: the same trace gives the same forces, bit for bit, on
//! every system.
//!
//! The file is plain text with LF line ends: the line `# 7m ffb trace v1`, the column
//! names, then one row per frame. The numbers are written with Rust's shortest
//! round-trip form, so a row read back has the very bits that were written.

use super::device::{Caps, FfbDevice};
use super::feel::{self, FfbInput, FfbSettings};
use super::writer::{Command, WriterCore};

/// The first line of a trace.
pub const VERSION_LINE: &str = "# 7m ffb trace v1";
/// The second line: the columns.
pub const COLUMNS: &str = "dt,torque_nm,speed,steer,wheel_rate,rear_alpha,rear_kappa,speed_h";
/// Longest frame a trace may hold [s] (the game's physics catches up at most 50 ms a
/// frame; a second is far beyond any real row).
pub const MAX_DT_S: f32 = 1.0;
/// The writer's step in the replay [s] (its thread sleeps 2 ms a step).
pub const STEP_S: f32 = 0.002;
const STEP_US: u64 = 2000;

/// One drawn frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    /// The simulated time the frame advanced [s] (in normal play the frame time).
    pub dt: f32,
    /// Steering-column torque [Nm], right positive (the 35 Hz low-passed one).
    pub torque_nm: f32,
    /// Car speed [m/s].
    pub speed: f32,
    /// Steering, −1..1 of lock.
    pub steer: f32,
    /// Steering-wheel speed [rad/s].
    pub wheel_rate: f32,
    /// Mean rear slip angle [rad] and slip ratio (the slide rumble).
    pub rear_alpha: f32,
    pub rear_kappa: f32,
    /// Horizontal speed [m/s] (the slide rumble's gate).
    pub speed_h: f32,
}

impl Row {
    pub fn input(&self) -> FfbInput {
        FfbInput {
            torque_nm: self.torque_nm,
            speed: self.speed,
            steer: self.steer,
            wheel_rate: self.wheel_rate,
        }
    }

    fn fields(&self) -> [f32; 8] {
        [
            self.dt,
            self.torque_nm,
            self.speed,
            self.steer,
            self.wheel_rate,
            self.rear_alpha,
            self.rear_kappa,
            self.speed_h,
        ]
    }

    /// The row as a line of the file (without the line end).
    pub fn line(&self) -> String {
        self.fields()
            .iter()
            .map(|x| format!("{x}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// The first two lines of a trace file.
pub fn file_header() -> String {
    format!("{VERSION_LINE}\n{COLUMNS}\n")
}

/// Read a trace. Tolerant of CR LF line ends, blank lines, `#` comment lines and spaces
/// around the numbers; an error names the line.
pub fn parse(text: &str) -> Result<Vec<Row>, String> {
    let names: Vec<&str> = COLUMNS.split(',').collect();
    let mut rows = Vec::new();
    let mut seen_version = false;
    let mut seen_columns = false;
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.trim_start_matches('\u{feff}').trim();
        if !seen_version {
            if line != VERSION_LINE {
                return Err(format!(
                    "line {n}: not a force-feedback trace (expected \"{VERSION_LINE}\")"
                ));
            }
            seen_version = true;
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !seen_columns {
            let cols: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            if cols != COLUMNS {
                return Err(format!("line {n}: expected the columns \"{COLUMNS}\""));
            }
            seen_columns = true;
            continue;
        }
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() != names.len() {
            return Err(format!(
                "line {n}: {} values, expected {}",
                parts.len(),
                names.len()
            ));
        }
        let mut x = [0f32; 8];
        for (k, p) in parts.iter().enumerate() {
            x[k] = p
                .trim()
                .parse::<f32>()
                .map_err(|_| format!("line {n}: {} \"{}\" is not a number", names[k], p.trim()))?;
        }
        if let Some(k) = x.iter().position(|v| !v.is_finite()) {
            return Err(format!("line {n}: {} is not a finite number", names[k]));
        }
        if !(0.0..=MAX_DT_S).contains(&x[0]) {
            return Err(format!(
                "line {n}: dt {} is outside 0 to {MAX_DT_S} s",
                x[0]
            ));
        }
        rows.push(Row {
            dt: x[0],
            torque_nm: x[1],
            speed: x[2],
            steer: x[3],
            wheel_rate: x[4],
            rear_alpha: x[5],
            rear_kappa: x[6],
            speed_h: x[7],
        });
    }
    if !seen_version {
        return Err("line 1: empty file".into());
    }
    if !seen_columns {
        return Err("no column line".into());
    }
    Ok(rows)
}

/// FNV-1a, 64 bits, one step: `hash` updated with the bytes of `x`.
pub fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
pub const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

/// Passes every call on and keeps count of the forces: how many, their hash (the bits of
/// each value, little endian, in order) and the largest.
struct Tap<'a> {
    inner: &'a mut dyn FfbDevice,
    commands: u64,
    hash: u64,
    max: f32,
    last: f32,
}

impl FfbDevice for Tap<'_> {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }
    fn set_force(&mut self, right: f32) -> Result<bool, String> {
        self.commands += 1;
        self.hash = fnv1a(self.hash, &right.to_bits().to_le_bytes());
        self.max = self.max.max(right.abs());
        self.last = right;
        self.inner.set_force(right)
    }
    fn set_range(&mut self, deg: u16) -> Result<bool, String> {
        self.inner.set_range(deg)
    }
    fn set_autocentre(&mut self, on: bool) -> Result<bool, String> {
        self.inner.set_autocentre(on)
    }
    fn stop(&mut self) -> Result<bool, String> {
        self.inner.stop()
    }
}

/// How a trace is replayed.
#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    /// The settings (on and confirmed are forced).
    pub settings: FfbSettings,
    /// The wheel's peak torque [Nm].
    pub peak_nm: f32,
    /// Rotation range sent [deg].
    pub range_deg: u16,
    /// Steering inverted in the wheel's binding: the force is turned round, as in the game.
    pub flip: bool,
}

/// One row's result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowOut {
    /// Time at the end of the row [s].
    pub t: f64,
    pub torque_nm: f32,
    pub demand: f32,
    pub target: f32,
    /// Last force sent to the device (after the direction calibration).
    pub force: f32,
}

/// The whole replay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub rows: usize,
    pub duration_s: f64,
    /// Largest |force| sent.
    pub max_force: f32,
    /// Share of the trace's time the soft limit was shaping the force.
    pub clip_share: f32,
    /// Forces sent, and the FNV-1a hash of their bits.
    pub commands: u64,
    pub hash: u64,
}

/// Run the rows through the feel stage, then the writer at 2 ms steps (as many as fit
/// each row's time, the remainder carried to the next), into `dev`. `pace` is called
/// after every step (a real wheel sleeps there) and stops the replay when it returns
/// false; `on_row` is called after every row.
pub fn replay(
    rows: &[Row],
    cfg: &Cfg,
    dev: &mut dyn FfbDevice,
    pace: &mut dyn FnMut() -> bool,
    on_row: &mut dyn FnMut(&RowOut),
) -> Result<Summary, String> {
    let s = FfbSettings {
        enabled: true,
        confirmed: true,
        ..cfg.settings
    };
    let mut tap = Tap {
        inner: dev,
        commands: 0,
        hash: FNV_OFFSET,
        max: 0.0,
        last: 0.0,
    };
    let mut core = WriterCore::default();
    let mut carry_us = 0u64;
    let mut t = 0f64;
    let mut limited_s = 0f64;
    for r in rows {
        let f = feel::feel(&r.input(), &s, cfg.peak_nm);
        let (rumble_amp, rumble_hz) = feel::slide_rumble(
            r.rear_alpha,
            r.rear_kappa,
            r.speed_h,
            if s.rumble_on { s.slide_rumble } else { 0.0 },
        );
        let cmd = Command {
            target: if cfg.flip { -f.target } else { f.target },
            rumble_amp,
            rumble_hz,
            active: true,
            enabled: true,
            invert: s.invert,
            range_deg: cfg.range_deg,
            ..Command::idle()
        };
        if f.limited() {
            limited_s += r.dt as f64;
        }
        t += r.dt as f64;
        carry_us += (r.dt as f64 * 1e6).round() as u64;
        let steps = carry_us / STEP_US;
        carry_us %= STEP_US;
        for k in 0..steps {
            core.step(STEP_S, &cmd, k as f32 * STEP_S, None, &mut tap)?;
            if !pace() {
                return Err("stopped".into());
            }
        }
        on_row(&RowOut {
            t,
            torque_nm: r.torque_nm,
            demand: f.demand,
            target: if cfg.flip { -f.target } else { f.target },
            force: tap.last,
        });
    }
    Ok(Summary {
        rows: rows.len(),
        duration_s: t,
        max_force: tap.max,
        clip_share: if t > 0.0 { (limited_s / t) as f32 } else { 0.0 },
        commands: tap.commands,
        hash: tap.hash,
    })
}

/// `RowOut` as a line of the replay's printout.
pub fn row_text(o: &RowOut) -> String {
    format!(
        "{:9.3} s  torque {:+8.3} Nm  demand {:+7.3}  target {:+7.3}  force {:+7.3}",
        o.t, o.torque_nm, o.demand, o.target, o.force
    )
}

/// The summary lines of the replay's printout.
pub fn summary_text(s: &Summary) -> String {
    format!(
        "rows {}  duration {:.3} s  largest |force| {:.3}  clipping {:.1} % of the time\n\
         commands {} hash {:016x}",
        s.rows,
        s.duration_s,
        s.max_force,
        s.clip_share * 100.0,
        s.commands,
        s.hash
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffb::fake::Fake;

    fn rows() -> Vec<Row> {
        (0..40)
            .map(|i| {
                let x = i as f32;
                Row {
                    dt: 1.0 / 60.0 + x * 1e-5,
                    torque_nm: -3.0 + 0.173 * x,
                    speed: 0.3 * x,
                    steer: (x * 0.1).sin() * 0.4,
                    wheel_rate: 0.01 * x - 0.2,
                    rear_alpha: 0.004 * x,
                    rear_kappa: -0.001 * x,
                    speed_h: 0.29 * x,
                }
            })
            .collect()
    }

    fn text(rows: &[Row]) -> String {
        let mut t = file_header();
        for r in rows {
            t.push_str(&r.line());
            t.push('\n');
        }
        t
    }

    #[test]
    fn round_trip_bit_for_bit() {
        let mut rs = rows();
        rs[3].torque_nm = f32::MIN_POSITIVE;
        rs[4].steer = -0.0;
        rs[5].wheel_rate = 1.0e-30;
        rs[6].torque_nm = 123456.79;
        let back = parse(&text(&rs)).unwrap();
        assert_eq!(back.len(), rs.len());
        for (a, b) in rs.iter().zip(&back) {
            assert_eq!(
                a.fields().map(f32::to_bits),
                b.fields().map(f32::to_bits),
                "{a:?}"
            );
        }
        // Tolerated: CR LF, blank and comment lines, spaces.
        let loose = text(&rs[..2])
            .replace('\n', "\r\n")
            .replace(
                COLUMNS,
                &format!("# a note\n\n {}", COLUMNS.replace(',', ", ")),
            )
            .replace(
                &rs[1].line(),
                &format!("  {}  ", rs[1].line().replace(',', " , ")),
            );
        assert_eq!(parse(&loose).unwrap(), rs[..2].to_vec());
        assert_eq!(parse(&file_header()).unwrap(), vec![]);
    }

    #[test]
    fn bad_lines_are_named() {
        let err = |t: &str| parse(t).unwrap_err();
        assert!(err("").starts_with("line 1"));
        assert!(
            err("dt,torque_nm\n").starts_with("line 1"),
            "no version line"
        );
        assert!(err("# 7m ffb trace v2\n").starts_with("line 1"));
        assert_eq!(err(VERSION_LINE), "no column line");
        let h = file_header();
        assert!(err(&format!("{VERSION_LINE}\ndt,torque\n")).starts_with("line 2"));
        let e = err(&format!("{h}0.016,1,2,3,4,5,6,7\n0.016,1,2,x,4,5,6,7\n"));
        assert!(e.starts_with("line 4") && e.contains("steer"), "{e}");
        assert!(err(&format!("{h}0.016,1,2,3\n")).starts_with("line 3"));
        assert!(err(&format!("{h}-0.01,1,2,3,4,5,6,7\n")).contains("dt"));
        assert!(err(&format!("{h}NaN,1,2,3,4,5,6,7\n")).contains("dt"));
        assert!(err(&format!("{h}1.5,1,2,3,4,5,6,7\n")).contains("outside"));
        assert!(
            parse(&format!("{h}1,1,2,3,4,5,6,7\n")).is_ok(),
            "1 s is allowed"
        );
        for (k, name) in COLUMNS.split(',').enumerate() {
            for bad in ["NaN", "inf", "-inf"] {
                let mut v = vec!["0.016"; 8];
                v[k] = bad;
                let e = err(&format!("{h}0.016,1,2,3,4,5,6,7\n{}\n", v.join(",")));
                assert!(e.starts_with("line 4") && e.contains(name), "{e}");
            }
        }
    }

    #[test]
    fn replay_steps_and_hash() {
        let rs = rows();
        let cfg = Cfg {
            settings: FfbSettings::default(),
            peak_nm: 2.3,
            range_deg: 900,
            flip: false,
        };
        let run = || {
            let mut dev = Fake::new(2.3);
            let log = dev.log.clone();
            let mut outs = Vec::new();
            let s = replay(&rs, &cfg, &mut dev, &mut || true, &mut |o| outs.push(*o)).unwrap();
            let forces = log.lock().unwrap().forces();
            (s, outs, forces)
        };
        let (s, outs, forces) = run();
        // 2 ms steps, the remainder carried: as many steps as whole 2 ms in the total time.
        let total_us: u64 = rs.iter().map(|r| (r.dt as f64 * 1e6).round() as u64).sum();
        assert_eq!(s.commands, total_us / 2000);
        assert_eq!(forces.len() as u64, s.commands);
        let mut h = FNV_OFFSET;
        for f in &forces {
            h = fnv1a(h, &f.to_bits().to_le_bytes());
        }
        assert_eq!(s.hash, h);
        assert_eq!(outs.len(), rs.len());
        assert_eq!(outs.last().unwrap().force, *forces.last().unwrap());
        assert!((s.duration_s - outs.last().unwrap().t).abs() < 1e-12);
        assert_eq!(run().0, s, "the same rows give the same sequence");
        // FNV-1a's published check value: "a" -> af63dc4c8601ec8c.
        assert_eq!(fnv1a(FNV_OFFSET, b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
