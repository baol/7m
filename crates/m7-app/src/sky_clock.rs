//! The sky's time: the computer's clock plus a time shift and a date shift (set in the
//! drawer or on the HUD's clock, saved in `sky.json` beside `graphics.json`), or one fixed
//! time for a run (`--time`).

use crate::solar::unix_from_local;
use bevy::prelude::*;

/// The time the sky shows.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SkyClock {
    /// The time shift [min], -720 to 720 in 5-minute steps.
    pub shift_min: i32,
    /// The date shift [days], -366 to 366: the same clock time on another day.
    pub day_shift: i32,
    /// This run's fixed time (`--time`) [Unix s]: the sky stands still at it.
    pub fixed: Option<f64>,
    /// The fixed time the run began with, where NOW (`reset`) takes a moved one back.
    pub fixed_start: Option<f64>,
    /// Save shift changes to `sky.json` (not in tool runs).
    pub persist: bool,
    /// Saving held back while the HUD's clock is dragged (`hold_saves`), and whether a
    /// change waits for it.
    pub hold: bool,
    pub unsaved: bool,
}

/// The largest time shift either way [min].
pub const MAX_SHIFT_MIN: i32 = 12 * 60;
/// The shift's step [min]: the hands' drag, the wheel over the face and the H knob.
pub const SHIFT_STEP_MIN: i32 = 5;
/// The largest date shift either way [days]: a year, every season both ways.
pub const MAX_DAYS: i32 = 366;

impl SkyClock {
    /// The sky's time at wall-clock time `now_unix` [Unix s].
    pub fn shown(&self, now_unix: f64) -> f64 {
        if let Some(t) = self.fixed {
            return t;
        }
        let t = now_unix + f64::from(self.shift_min) * 60.0;
        if self.day_shift == 0 {
            return t;
        }
        // The same Rome clock time `day_shift` days away (across a summer-time switch the
        // clock time stays, not the count of hours).
        let (day, h, m) = crate::solar::local_hm(t);
        let (y, mo, d) = crate::solar::civil_from_days(day + i64::from(self.day_shift));
        unix_from_local(y, mo, d, h, m) + t.rem_euclid(60.0)
    }

    /// Set the time shift (rounded to the step, within the range); saved when `persist`.
    pub fn set_shift(&mut self, min: i32) {
        let m = ((f64::from(min) / f64::from(SHIFT_STEP_MIN)).round() as i32 * SHIFT_STEP_MIN)
            .clamp(-MAX_SHIFT_MIN, MAX_SHIFT_MIN);
        if m != self.shift_min {
            self.shift_min = m;
            self.changed();
        }
    }

    /// Move the shown time by `min` minutes (a multiple of the step): past either end of
    /// the time shift it carries into the date, as a clock's hands do past midnight. A
    /// fixed time (`--time`) moves itself.
    pub fn nudge(&mut self, min: i32) {
        if min == 0 {
            return;
        }
        if let Some(t) = self.fixed.as_mut() {
            *t += f64::from(min) * 60.0;
            return;
        }
        let (mut s, mut d) = (self.shift_min + min, self.day_shift);
        while s > MAX_SHIFT_MIN {
            s -= 24 * 60;
            d += 1;
        }
        while s < -MAX_SHIFT_MIN {
            s += 24 * 60;
            d -= 1;
        }
        if d > MAX_DAYS {
            (s, d) = (MAX_SHIFT_MIN, MAX_DAYS);
        } else if d < -MAX_DAYS {
            (s, d) = (-MAX_SHIFT_MIN, -MAX_DAYS);
        }
        if (s, d) != (self.shift_min, self.day_shift) {
            (self.shift_min, self.day_shift) = (s, d);
            self.changed();
        }
    }

    /// Move the shown date by `days`, the clock time kept (a fixed time moves itself).
    pub fn step_day(&mut self, days: i32) {
        if let Some(t) = self.fixed.as_mut() {
            let (day, h, m) = crate::solar::local_hm(*t);
            let (y, mo, d) = crate::solar::civil_from_days(day + i64::from(days));
            *t = unix_from_local(y, mo, d, h, m) + t.rem_euclid(60.0);
            return;
        }
        let d = (self.day_shift + days).clamp(-MAX_DAYS, MAX_DAYS);
        if d != self.day_shift {
            self.day_shift = d;
            self.changed();
        }
    }

    /// Months back or on, the day of the month kept (the month's last day when it is
    /// shorter), the clock time kept; `real` is the computer's time now.
    pub fn step_month(&mut self, months: i32, real: f64) {
        let (day, _, _) = crate::solar::local_hm(self.shown(real));
        let (y, m, d) = crate::solar::civil_from_days(day);
        let k = y * 12 + i64::from(m) - 1 + i64::from(months);
        let (y2, m2) = (k.div_euclid(12), (k.rem_euclid(12) + 1) as u32);
        let last = (28..=31)
            .rev()
            .find(|&dd| crate::solar::civil_from_days(days_of(y2, m2, dd)).1 == m2)
            .unwrap_or(28);
        let days = days_of(y2, m2, d.min(last)) - day;
        self.step_day(days as i32);
    }

    /// Back to the computer's clock and date (a run with `--time`: back to that time).
    pub fn reset(&mut self) {
        if self.fixed.is_some() {
            self.fixed = self.fixed_start;
            return;
        }
        if (self.shift_min, self.day_shift) != (0, 0) {
            (self.shift_min, self.day_shift) = (0, 0);
            self.changed();
        }
    }

    fn changed(&mut self) {
        if !self.persist {
            return;
        }
        if self.hold {
            self.unsaved = true;
        } else {
            save(self.shift_min, self.day_shift);
        }
    }

    /// Hold saving back (a drag of the HUD's clock: one write when it ends, not one a
    /// step), or let it go and save what waits.
    pub fn hold_saves(&mut self, on: bool) {
        self.hold = on;
        if !on && std::mem::take(&mut self.unsaved) {
            self.changed();
        }
    }

    /// The game's clock: the saved shift, saved again when changed.
    pub fn load() -> SkyClock {
        let mut c = SkyClock {
            shift_min: 0,
            day_shift: 0,
            fixed: None,
            fixed_start: None,
            persist: false,
            hold: false,
            unsaved: false,
        };
        let (min, days) = load_saved().unwrap_or((0, 0));
        c.set_shift(min);
        c.day_shift = days;
        c.persist = true;
        c
    }

    /// A tool run's clock (`--screenshot`, `--shots`, `--bench`, `--selftest`): no saved
    /// shift read or written.
    pub fn tool_run(fixed: Option<f64>) -> SkyClock {
        SkyClock {
            shift_min: 0,
            day_shift: 0,
            fixed,
            fixed_start: fixed,
            persist: false,
            hold: false,
            unsaved: false,
        }
    }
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

/// The saved time shift [min] and date shift [days] (an older file has no date shift).
fn load_saved() -> Option<(i32, i32)> {
    let text = crate::store::read_to_string(&file()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let min = v["shift_min"]
        .as_i64()?
        .clamp(-i64::from(MAX_SHIFT_MIN), i64::from(MAX_SHIFT_MIN));
    let days = v["day_shift"]
        .as_i64()
        .unwrap_or(0)
        .clamp(-i64::from(MAX_DAYS), i64::from(MAX_DAYS));
    Some((min as i32, days as i32))
}

fn save(shift_min: i32, day_shift: i32) {
    let path = file();
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    if let Err(e) = crate::store::write(
        &path,
        &(serde_json::json!({ "shift_min": shift_min, "day_shift": day_shift }).to_string() + "\n"),
    ) {
        warn!("cannot save {}: {e}", path.display());
    }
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

/// The day number (days since 1970) of a calendar date.
fn days_of(y: i64, m: u32, d: u32) -> i64 {
    // (noon, clear of any summer-time hour)
    let t = unix_from_local(y, m, d.min(28), 12, 0);
    let (base, _, _) = crate::solar::local_hm(t);
    base + i64::from(d) - i64::from(d.min(28))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solar::local_hm;

    fn clock(shift_min: i32, fixed: Option<f64>) -> SkyClock {
        SkyClock {
            shift_min,
            day_shift: 0,
            fixed,
            fixed_start: fixed,
            persist: false,
            hold: false,
            unsaved: false,
        }
    }

    /// The date shift keeps the clock time, also across the summer-time switch: 21
    /// December 14:30 shifted by 182 days is 21 June 14:30.
    #[test]
    fn day_shift_keeps_the_clock_time() {
        let mut c = clock(0, None);
        c.step_day(182);
        let t = c.shown(unix_from_local(2026, 12, 21, 14, 30));
        assert_eq!(t, unix_from_local(2027, 6, 21, 14, 30));
        c.step_day(-9999);
        assert_eq!(c.day_shift, -MAX_DAYS);
    }

    /// A month on or back keeps the day of the month and the clock time; a day the
    /// month lacks becomes its last.
    #[test]
    fn month_steps_keep_the_day() {
        let real = unix_from_local(2026, 12, 21, 14, 30);
        let mut c = clock(0, None);
        c.step_month(1, real);
        assert_eq!(c.shown(real), unix_from_local(2027, 1, 21, 14, 30));
        c.step_month(-2, real);
        assert_eq!(c.shown(real), unix_from_local(2026, 11, 21, 14, 30));
        let real = unix_from_local(2027, 1, 31, 9, 0);
        let mut c = clock(0, None);
        c.step_month(1, real);
        assert_eq!(c.shown(real), unix_from_local(2027, 2, 28, 9, 0));
        // (summer time in between: the clock time still kept)
        let mut c = clock(0, None);
        c.step_month(6, real);
        assert_eq!(c.shown(real), unix_from_local(2027, 7, 31, 9, 0));
    }

    /// Turning the hands past either end of the time shift carries into the date: +11:45
    /// and another hour is the next day at -11:15; the ends hold at the date's limits.
    #[test]
    fn nudge_carries_into_the_date() {
        let mut c = clock(11 * 60 + 45, None);
        c.nudge(60);
        assert_eq!((c.shift_min, c.day_shift), (-11 * 60 - 15, 1));
        c.nudge(-60);
        assert_eq!((c.shift_min, c.day_shift), (11 * 60 + 45, 0));
        let now = unix_from_local(2026, 12, 21, 10, 0);
        let before = c.shown(now);
        c.nudge(24 * 60);
        assert_eq!(c.shown(now) - before, 86_400.0);
        c.day_shift = MAX_DAYS;
        c.nudge(24 * 60);
        assert_eq!((c.shift_min, c.day_shift), (MAX_SHIFT_MIN, MAX_DAYS));
        let mut f = clock(0, Some(1000.0));
        f.nudge(15);
        f.step_day(1);
        assert_eq!(f.fixed, Some(1000.0 + 900.0 + 86_400.0));
        // A fixed time keeps its clock time across the switch to summer time.
        let mut g = clock(0, Some(unix_from_local(2026, 3, 28, 12, 0)));
        g.step_day(1);
        assert_eq!(g.fixed, Some(unix_from_local(2026, 3, 29, 12, 0)));
        f.reset();
        let mut r = clock(30, None);
        r.day_shift = 3;
        r.reset();
        assert_eq!((r.shift_min, r.day_shift), (0, 0));
    }

    #[test]
    fn shift_rounds_and_clamps() {
        let mut c = clock(0, None);
        c.set_shift(37);
        assert_eq!(c.shift_min, 35, "to the 5-minute step");
        c.set_shift(-9999);
        assert_eq!(c.shift_min, -720);
        c.set_shift(9999);
        assert_eq!(c.shift_min, 720);
    }

    #[test]
    fn now_takes_a_moved_fixed_time_back() {
        let mut c = clock(0, Some(5000.0));
        c.nudge(60);
        assert_ne!(c.fixed, Some(5000.0));
        c.reset();
        assert_eq!(c.fixed, Some(5000.0));
    }

    /// A month on from the 31st of January is the 29th of February in a leap year, and
    /// the year turns at either end.
    #[test]
    fn month_steps_through_leap_years_and_year_ends() {
        let real = unix_from_local(2028, 1, 31, 10, 0);
        let mut c = clock(0, None);
        c.step_month(1, real);
        assert_eq!(c.shown(real), unix_from_local(2028, 2, 29, 10, 0));
        let real = unix_from_local(2026, 12, 15, 10, 0);
        let mut c = clock(0, None);
        c.step_month(1, real);
        assert_eq!(c.shown(real), unix_from_local(2027, 1, 15, 10, 0));
        let real = unix_from_local(2027, 1, 15, 10, 0);
        let mut c = clock(0, None);
        c.step_month(-1, real);
        assert_eq!(c.shown(real), unix_from_local(2026, 12, 15, 10, 0));
    }

    #[test]
    fn fixed_time_wins() {
        assert_eq!(clock(120, Some(5.0)).shown(1.0e9), 5.0);
        assert_eq!(clock(120, None).shown(1.0e9), 1.0e9 + 7200.0);
    }

    /// 2026-10-24 20:00 Rome (UTC+2) shifted by 12 h is 2026-10-25 07:00 Rome (UTC+1,
    /// after the switch back).
    #[test]
    fn shift_crosses_midnight_and_dst() {
        let t = clock(720, None).shown(unix_from_local(2026, 10, 24, 20, 0));
        assert_eq!(local_hm(t), (20_751, 7, 0));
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
