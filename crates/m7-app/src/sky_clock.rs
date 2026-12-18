//! The sky's time: a clock of its own (Time tab), saved in `sky.json` beside
//! `graphics.json`, or one fixed time for a run (`--time`).
//!
//! The clock is a shown time at a wall-clock instant: running, it moves at real speed from
//! there; stopped, it stands. Skipping nights (`sky::advance_clock`) jumps it from half an
//! hour after sunset to half an hour before the next sunrise.

use crate::solar::unix_from_local;
use bevy::prelude::*;
use serde_json::{json, Value};

/// The time the sky shows.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SkyClock {
    /// The shown time at `anchor_real` [Unix s].
    pub anchor_shown: f64,
    /// The wall-clock time the anchor was set at [Unix s].
    pub anchor_real: f64,
    /// The clock moves at real speed (else it stands at `anchor_shown`).
    pub running: bool,
    /// Jump over the nights while running (`NIGHT_MARGIN_S` after sunset to before sunrise).
    pub skip_nights: bool,
    /// This run's fixed time (`--time`) [Unix s]: the sky stands still at it.
    pub fixed: Option<f64>,
    /// Save changes to `sky.json` (not in tool runs).
    pub persist: bool,
}

/// How long after sunset a skipped night starts, and how long before sunrise it ends [s]
/// (the owner's choice: half an hour of dusk and of dawn stay).
pub const NIGHT_MARGIN_S: f64 = 1800.0;

/// The years the Time tab offers.
pub const YEARS: std::ops::RangeInclusive<i64> = 1950..=2100;

impl SkyClock {
    /// The sky's time at wall-clock time `real` [Unix s].
    pub fn shown(&self, real: f64) -> f64 {
        self.fixed.unwrap_or_else(|| self.clock_shown(real))
    }

    /// The clock's own time, without `--time`.
    fn clock_shown(&self, real: f64) -> f64 {
        if self.running {
            self.anchor_shown + (real - self.anchor_real)
        } else {
            self.anchor_shown
        }
    }

    /// Show `t` from wall-clock time `real` on; saved when `persist`.
    pub fn set_shown(&mut self, t: f64, real: f64) {
        self.anchor_shown = t;
        self.anchor_real = real;
        self.save_now(real);
    }

    /// Show a Rome date and time (a day past the month's end is its last day).
    pub fn set_local(&mut self, y: i64, mo: u32, d: u32, h: u32, mi: u32, real: f64) {
        let mo = mo.clamp(1, 12);
        let d = d.clamp(1, days_in_month(y, mo));
        self.set_shown(unix_from_local(y, mo, d, h.min(23), mi.min(59)), real);
    }

    /// Run or stop the clock where it stands.
    pub fn set_running(&mut self, on: bool, real: f64) {
        if on != self.running {
            self.anchor_shown = self.clock_shown(real);
            self.anchor_real = real;
            self.running = on;
            self.save_now(real);
        }
    }

    pub fn set_skip_nights(&mut self, on: bool, real: f64) {
        if on != self.skip_nights {
            self.skip_nights = on;
            self.save_now(real);
        }
    }

    /// The clock from `sky.json`'s contents (`None`: no file): the saved time carries on
    /// from `real`; an older file's `shift_min` is the clock plus that shift.
    pub fn from_json(v: Option<&Value>, real: f64) -> SkyClock {
        let v = v.cloned().unwrap_or(Value::Null);
        let shown = v["shown"]
            .as_f64()
            .unwrap_or_else(|| real + v["shift_min"].as_f64().unwrap_or(0.0) * 60.0);
        SkyClock {
            anchor_shown: shown,
            anchor_real: real,
            running: v["running"].as_bool().unwrap_or(true),
            skip_nights: v["skip_nights"].as_bool().unwrap_or(true),
            fixed: None,
            persist: false,
        }
    }

    /// What `sky.json` keeps at wall-clock time `real`.
    pub fn to_json(&self, real: f64) -> Value {
        json!({
            "shown": self.clock_shown(real),
            "running": self.running,
            "skip_nights": self.skip_nights,
        })
    }

    /// The game's clock: the saved one, saved again when changed.
    pub fn load(real: f64) -> SkyClock {
        let saved = crate::store::read_to_string(&file())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        SkyClock {
            persist: true,
            ..SkyClock::from_json(saved.as_ref(), real)
        }
    }

    /// A tool run's clock (`--screenshot`, `--shots`, `--bench`, `--selftest`): the
    /// computer's clock or `fixed`, no nights skipped, nothing read or written.
    pub fn tool_run(fixed: Option<f64>) -> SkyClock {
        SkyClock {
            anchor_shown: 0.0,
            anchor_real: 0.0,
            running: true,
            skip_nights: false,
            fixed,
            persist: false,
        }
    }

    /// Write `sky.json` (when `persist`, and not in a `--time` run).
    pub fn save_now(&self, real: f64) {
        if !self.persist || self.fixed.is_some() {
            return;
        }
        let path = file();
        if let Some(d) = path.parent() {
            let _ = crate::store::create_dir_all(d);
        }
        if let Err(e) = crate::store::write(&path, &(self.to_json(real).to_string() + "\n")) {
            warn!("cannot save {}: {e}", path.display());
        }
    }
}

/// Days in month `mo` of year `y` (Gregorian).
pub fn days_in_month(y: i64, mo: u32) -> u32 {
    match mo {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The skipped nights around Rome day `day` (days since 1970) at `lat`, `lon`: from
/// `NIGHT_MARGIN_S` after the sunset of the day before and of the day itself to as long
/// before the next sunrise [Unix s]. A day with no sunset or no next sunrise has none.
pub fn night_windows(day: i64, lat: f64, lon: f64) -> Vec<(f64, f64)> {
    use crate::solar::rise_set;
    // (Rome days: sunrise and sunset in Italy fall inside the UTC day of the same date)
    let days: Vec<(Option<f64>, Option<f64>)> = (day - 1..=day + 1)
        .map(|d| rise_set(d as f64 * 86_400.0, lat, lon))
        .collect();
    days.windows(2)
        .filter_map(|w| {
            let start = w[0].1? + NIGHT_MARGIN_S;
            let end = w[1].0? - NIGHT_MARGIN_S;
            (start < end).then_some((start, end))
        })
        .collect()
}

/// Where a skipped night sends time `t`: the window's end when `t` falls inside one.
pub fn night_jump(t: f64, windows: &[(f64, f64)]) -> Option<f64> {
    windows
        .iter()
        .find(|(start, end)| (*start..*end).contains(&t))
        .map(|w| w.1)
}

/// The computer's clock [Unix s] (the one place the sky reads it; 0 in the web build,
/// which has no `SystemTime` and keeps its painted sky).
pub fn now_unix() -> f64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        0.0
    }
}

fn file() -> std::path::PathBuf {
    crate::paths::dirs().config.join("sky.json")
}

/// `--time`: `HH:MM` (on day `today_days`, days since 1970) or `YYYY-MM-DDTHH:MM` /
/// `YYYY-MM-DD HH:MM`, Rome time -> Unix time.
pub fn parse_time(v: &str, today_days: i64) -> Result<f64, String> {
    let bad = || format!("'{v}' is not HH:MM or YYYY-MM-DDTHH:MM (Rome time)");
    let v = v.trim();
    let (date, time) = match v.split_once(['T', ' ']) {
        Some((d, t)) => (Some(d), t),
        None => (None, v),
    };
    let (h, m) = time.split_once(':').ok_or_else(bad)?;
    let num = |s: &str| -> Result<u32, String> {
        if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) {
            return Err(bad());
        }
        s.parse().map_err(|_| bad())
    };
    let (h, m) = (num(h)?, num(m)?);
    if h > 23 || m > 59 {
        return Err(bad());
    }
    let (y, mo, d) = match date {
        None => crate::solar::civil_from_days(today_days),
        Some(d) => {
            let mut p = d.split('-');
            let (y, mo, dd) = (
                num(p.next().unwrap_or(""))? as i64,
                num(p.next().unwrap_or(""))?,
                num(p.next().unwrap_or(""))?,
            );
            if p.next().is_some() || !(1..=12).contains(&mo) || dd == 0 {
                return Err(bad());
            }
            (y, mo, dd)
        }
    };
    let t = unix_from_local(y, mo, d, h, m);
    // (a day past the month's end, as 30 February, comes back as another date)
    let (day, ..) = crate::solar::local_hm(t);
    if crate::solar::civil_from_days(day) != (y, mo, d) {
        return Err(bad());
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solar::{local_hm, rise_set};
    use serde_json::json;

    /// The tusa-cefalu scene's place (`sky::LOT_PLACE`).
    const LAT: f64 = 38.02;
    const LON: f64 = 14.137;

    fn clock(shown: f64, real: f64, running: bool) -> SkyClock {
        SkyClock {
            anchor_shown: shown,
            anchor_real: real,
            running,
            skip_nights: false,
            fixed: None,
            persist: false,
        }
    }

    #[test]
    fn running_clock_advances() {
        assert_eq!(clock(1000.0, 50.0, true).shown(80.0), 1030.0);
    }

    #[test]
    fn stopped_clock_stands_still() {
        assert_eq!(clock(1000.0, 50.0, false).shown(5000.0), 1000.0);
    }

    #[test]
    fn stop_start_keeps_shown() {
        let mut c = clock(1000.0, 0.0, true);
        c.set_running(false, 100.0);
        assert_eq!(c.shown(300.0), 1100.0);
        c.set_running(true, 500.0);
        assert_eq!(c.shown(600.0), 1200.0);
    }

    #[test]
    fn set_shown_moves_the_clock_from_now() {
        let mut c = clock(1000.0, 0.0, true);
        c.set_shown(9000.0, 100.0);
        assert_eq!(c.shown(160.0), 9060.0);
    }

    #[test]
    fn fixed_time_wins() {
        let mut c = clock(1000.0, 0.0, true);
        c.fixed = Some(5.0);
        assert_eq!(c.shown(1.0e9), 5.0);
    }

    #[test]
    fn tool_run_is_the_clock() {
        let c = SkyClock::tool_run(None);
        assert_eq!(c.shown(1.7e9), 1.7e9);
        assert!(c.running && !c.skip_nights && !c.persist);
        assert_eq!(SkyClock::tool_run(Some(42.0)).shown(1.7e9), 42.0);
    }

    #[test]
    fn no_file_is_the_clock_running_and_skipping() {
        let c = SkyClock::from_json(None, 1.7e9);
        assert_eq!(c.shown(1.7e9 + 5.0), 1.7e9 + 5.0);
        assert!(c.running && c.skip_nights);
    }

    #[test]
    fn legacy_shift_loads() {
        let c = SkyClock::from_json(Some(&json!({"shift_min": 120})), 1.7e9);
        assert_eq!(c.shown(1.7e9), 1.7e9 + 7200.0);
        assert!(c.running && c.skip_nights);
    }

    #[test]
    fn json_round_trip_carries_on_from_the_saved_time() {
        let mut c = clock(5000.0, 0.0, false);
        c.skip_nights = false;
        let v = c.to_json(100.0);
        assert_eq!(
            v,
            json!({"shown": 5000.0, "running": false, "skip_nights": false})
        );
        let back = SkyClock::from_json(Some(&v), 1.7e9);
        assert_eq!(back.shown(1.7e9 + 99.0), 5000.0);
        assert!(!back.running && !back.skip_nights);
        let run = clock(5000.0, 0.0, true);
        let back = SkyClock::from_json(Some(&run.to_json(100.0)), 1.7e9);
        // (saved at shown 5100; the game was closed for a long time: it carries on from there)
        assert_eq!(back.shown(1.7e9 + 10.0), 5110.0);
    }

    #[test]
    fn night_jump_inside_and_outside() {
        let w = [(100.0, 200.0), (1000.0, 1100.0)];
        assert_eq!(night_jump(150.0, &w), Some(200.0));
        assert_eq!(night_jump(100.0, &w), Some(200.0));
        assert_eq!(night_jump(200.0, &w), None);
        assert_eq!(night_jump(500.0, &w), None);
        assert_eq!(night_jump(1050.0, &w), Some(1100.0));
    }

    /// 17 December 2026 at Castel di Tusa: sunset 16:45 (manual); the next sunrise, on the
    /// 18th, 07:14.
    #[test]
    fn night_windows_tusa_december() {
        let day = local_hm(unix_from_local(2026, 12, 17, 12, 0)).0;
        let w = night_windows(day, LAT, LON);
        let (_, set) = rise_set(day as f64 * 86_400.0, LAT, LON);
        let (rise, _) = rise_set((day + 1) as f64 * 86_400.0, LAT, LON);
        let want = (set.unwrap() + 1800.0, rise.unwrap() - 1800.0);
        assert!(w.contains(&want), "{w:?}");
        let (_, h, m) = local_hm(want.0);
        assert_eq!((h, m), (17, 15));
        let (_, h, m) = local_hm(want.1);
        assert_eq!((h, m), (6, 44));
    }

    #[test]
    fn night_windows_polar_none() {
        let day = local_hm(unix_from_local(2026, 6, 21, 12, 0)).0;
        assert!(night_windows(day, 89.0, 0.0).is_empty());
    }

    #[test]
    fn set_local_clamps_day() {
        let mut c = clock(0.0, 0.0, false);
        c.set_local(2027, 2, 31, 10, 0, 0.0);
        assert_eq!(c.shown(0.0), unix_from_local(2027, 2, 28, 10, 0));
        c.set_local(2028, 2, 31, 10, 0, 0.0);
        assert_eq!(c.shown(0.0), unix_from_local(2028, 2, 29, 10, 0));
        c.set_local(2026, 4, 31, 23, 59, 0.0);
        assert_eq!(c.shown(0.0), unix_from_local(2026, 4, 30, 23, 59));
    }

    #[test]
    fn parse_time_forms() {
        let today = 20_804; // 2026-12-17
        assert_eq!(
            parse_time("16:46", today).unwrap(),
            unix_from_local(2026, 12, 17, 16, 46)
        );
        assert_eq!(
            parse_time("2026-06-21T12:48", today).unwrap(),
            unix_from_local(2026, 6, 21, 12, 48)
        );
        assert_eq!(
            parse_time("2026-06-21 12:48", today).unwrap(),
            unix_from_local(2026, 6, 21, 12, 48)
        );
        for bad in [
            "25:00",
            "12:60",
            "noon",
            "2026-13-01T10:00",
            "2026-02-30T10:00",
            "",
        ] {
            assert!(parse_time(bad, today).is_err(), "{bad}");
        }
    }
}
