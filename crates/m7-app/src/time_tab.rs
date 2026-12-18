//! The drawer's Time tab: the sky's date and time (`sky_clock::SkyClock`). A date button
//! that opens a month's calendar, the time over a strip of the day (night dark, day light,
//! from the shown day's sunrise and sunset at the scene; click or drag along it), quick
//! times (sunrise, noon, sunset, now), and switches for a running clock and skipped
//! nights. Times are Italian (Rome) time, as everywhere in the sky.

use crate::drawer::{ACCENT, DIM};
use crate::sky::Place;
use crate::sky_clock::{days_in_month, now_unix, SkyClock, YEARS};
use crate::solar::{civil_from_days, local_hm, rise_set, sun_position, unix_from_local};
use bevy_egui::egui;

/// The strip's night, its day, and the sun and moon on it.
const NIGHT: egui::Color32 = egui::Color32::from_rgb(22, 28, 52);
const DAY: egui::Color32 = egui::Color32::from_rgb(120, 175, 230);
const SUN: egui::Color32 = egui::Color32::from_rgb(255, 205, 70);
const MOON: egui::Color32 = egui::Color32::from_rgb(200, 210, 235);
/// Dawn and dusk shade the strip this long either side of sunrise and sunset (a look,
/// about civil twilight at Italy's latitude).
const TWILIGHT_MIN: f32 = 35.0;

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

/// Day of the week, Monday 0, of a day number (days since 1 January 1970, a Thursday).
pub fn weekday_mon0(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

/// The day number of a Rome date.
fn day_number(y: i64, mo: u32, d: u32) -> i64 {
    local_hm(unix_from_local(y, mo, d, 12, 0)).0
}

/// A month's calendar, weeks from Monday, six rows (empty cells `None`).
pub fn month_grid(y: i64, mo: u32) -> [[Option<u32>; 7]; 6] {
    let first = weekday_mon0(day_number(y, mo, 1));
    let mut g = [[None; 7]; 6];
    for d in 1..=days_in_month(y, mo) {
        let i = first + (d - 1) as usize;
        g[i / 7][i % 7] = Some(d);
    }
    g
}

/// The month `delta` months on, kept inside the clock's years.
pub fn step_month(y: i64, mo: u32, delta: i32) -> (i64, u32) {
    let lo = YEARS.start() * 12;
    let hi = YEARS.end() * 12 + 11;
    let m = (y * 12 + mo as i64 - 1 + delta as i64).clamp(lo, hi);
    (m.div_euclid(12), (m.rem_euclid(12) + 1) as u32)
}

/// The minute of the day at a fraction of the strip's width (00:00 at the left edge,
/// the last minute at the right).
pub fn minute_at(frac: f32) -> u32 {
    ((frac.clamp(0.0, 1.0) * 1440.0).round() as u32).min(1439)
}

/// Where a minute of the day sits along the strip, 0 to 1.
pub fn strip_fraction(minute: f32) -> f32 {
    minute / 1440.0
}

/// The shown day's sunrise, sunset and the noon halfway between, at the scene (none
/// on a day the sun does not rise or set).
pub struct QuickTimes {
    pub sunrise: Option<f64>,
    pub noon: Option<f64>,
    pub sunset: Option<f64>,
}

pub fn quick_times(shown: f64, lat: f64, lon: f64) -> QuickTimes {
    // (The shown Rome day's UTC midnight, as `drawer::sky_text`.)
    let (day, ..) = local_hm(shown);
    let (sunrise, sunset) = rise_set(day as f64 * 86_400.0, lat, lon);
    QuickTimes {
        sunrise,
        noon: sunrise.zip(sunset).map(|(r, s)| (r + s) / 2.0),
        sunset,
    }
}

/// The shown time moved to another date, the time of day kept (a day past the month's
/// end is its last day).
pub fn with_day(shown: f64, y: i64, mo: u32, d: u32) -> f64 {
    let (_, h, m) = local_hm(shown);
    unix_from_local(y, mo, d.clamp(1, days_in_month(y, mo)), h, m)
}

/// The shown day at another minute of the day.
pub fn with_minute(shown: f64, minute: u32) -> f64 {
    let (day, ..) = local_hm(shown);
    let (y, mo, d) = civil_from_days(day);
    let minute = minute.min(1439);
    unix_from_local(y, mo, d, minute / 60, minute % 60)
}

/// The time a pick on the strip sets: the shown day at that minute, and with the nights
/// skipped a minute inside the night goes to the night's edge on the same day (before
/// midnight to just before the night starts, after it to its end), so the clock does not
/// jump it to the next morning.
pub fn strip_pick(shown: f64, minute: u32, skip_nights: bool, lat: f64, lon: f64) -> f64 {
    let t = with_minute(shown, minute);
    if !skip_nights {
        return t;
    }
    let day = local_hm(t).0;
    let windows = crate::sky_clock::night_windows(day, lat, lon);
    match windows.iter().find(|(start, end)| (*start..*end).contains(&t)) {
        Some(&(_, end)) if local_hm(end).0 == day => end,
        Some(&(start, _)) => start - 60.0,
        None => t,
    }
}

/// The minute of the day of a time (Rome).
fn minute_of(t: f64) -> f32 {
    let (_, h, m) = local_hm(t);
    (h * 60 + m) as f32
}

/// The tab's body.
pub fn ui(ui: &mut egui::Ui, clock: &mut SkyClock, place: &Place) {
    let real = now_unix();
    let fixed = clock.fixed.is_some();
    let shown = clock.shown(real);
    let (day, h, mi) = local_hm(shown);
    let (y, mo, d) = civil_from_days(day);
    let quick = quick_times(shown, place.lat, place.lon);
    ui.add_enabled_ui(!fixed, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{h:02}:{mi:02}"))
                    .size(30.0)
                    .strong()
                    .color(egui::Color32::WHITE),
            );
            ui.add_space(6.0);
            ui.vertical(|ui| {
                if let Some(t) = date_button(ui, shown, (y, mo, d), real) {
                    clock.set_shown(t, real);
                }
                ui.label(egui::RichText::new("Italian time").small().color(DIM));
            });
        });
        ui.add_space(4.0);
        if let Some(minute) = day_strip(ui, shown, &quick, place) {
            let skip = clock.running && clock.skip_nights;
            let t = strip_pick(shown, minute, skip, place.lat, place.lon);
            if t != shown {
                clock.set_shown(t, real);
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let hm = |t: f64| {
                let (_, h, m) = local_hm(t + 30.0);
                format!("{h:02}:{m:02}")
            };
            for (name, t, tip) in [
                ("sunrise", quick.sunrise, "the shown day's sunrise at the scene"),
                ("noon", quick.noon, "the sun at its highest, halfway from sunrise to sunset"),
                ("sunset", quick.sunset, "the shown day's sunset at the scene"),
            ] {
                let text = match t {
                    Some(t) => format!("{name} {}", hm(t)),
                    None => name.to_string(),
                };
                if ui
                    .add_enabled(t.is_some(), egui::Button::new(text))
                    .on_hover_text(tip)
                    .clicked()
                {
                    if let Some(t) = t {
                        clock.set_shown(t, real);
                    }
                }
            }
            if ui
                .button("now")
                .on_hover_text("back to the computer's clock")
                .clicked()
            {
                clock.set_shown(real, real);
            }
        });
        ui.add_space(8.0);
        let mut running = clock.running;
        if switch(ui, &mut running, "runs at real speed")
            .on_hover_text("off: the sky stands still at the time above")
            .changed()
        {
            clock.set_running(running, real);
        }
        let mut skip = clock.skip_nights;
        if switch(ui, &mut skip, "skips the nights")
            .on_hover_text(
                "while the clock runs: half an hour after sunset, on to half an hour before sunrise",
            )
            .changed()
        {
            clock.set_skip_nights(skip, real);
        }
    });
    if fixed {
        ui.label(egui::RichText::new("fixed for this run (--time)").color(DIM));
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new(crate::drawer::sky_text(shown, real, place)).color(DIM));
}

/// The date as a button that opens the month's calendar; the picked time, if any.
fn date_button(ui: &mut egui::Ui, shown: f64, (y, mo, d): (i64, u32, u32), real: f64) -> Option<f64> {
    let day = local_hm(shown).0;
    let text = format!(
        "{} {d} {} {y}",
        WEEKDAYS[weekday_mon0(day)],
        &MONTHS[(mo - 1) as usize][..3]
    );
    let button = ui.button(egui::RichText::new(text).size(15.0)).on_hover_text("pick a day");
    // The month on show in the calendar: the shown date's when it opens.
    let view_id = button.id.with("month");
    if button.clicked() {
        ui.data_mut(|m| m.insert_temp(view_id, (y, mo)));
    }
    let mut picked = None;
    egui::Popup::from_toggle_button_response(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let (mut vy, mut vmo) = ui.data(|m| m.get_temp(view_id)).unwrap_or((y, mo));
            ui.horizontal(|ui| {
                for (label, delta, tip) in [("«", -12, "a year back"), ("‹", -1, "a month back")] {
                    if ui.small_button(label).on_hover_text(tip).clicked() {
                        (vy, vmo) = step_month(vy, vmo, delta);
                    }
                }
                ui.add_sized(
                    [120.0, 18.0],
                    egui::Label::new(
                        egui::RichText::new(format!("{} {vy}", MONTHS[(vmo - 1) as usize])).strong(),
                    ),
                );
                for (label, delta, tip) in [("›", 1, "a month on"), ("»", 12, "a year on")] {
                    if ui.small_button(label).on_hover_text(tip).clicked() {
                        (vy, vmo) = step_month(vy, vmo, delta);
                    }
                }
            });
            ui.data_mut(|m| m.insert_temp(view_id, (vy, vmo)));
            let today = civil_from_days(local_hm(real).0);
            egui::Grid::new(view_id.with("grid"))
                .spacing([2.0, 2.0])
                .show(ui, |ui| {
                    for w in WEEKDAYS {
                        ui.label(egui::RichText::new(&w[..2]).small().color(DIM));
                    }
                    ui.end_row();
                    for week in month_grid(vy, vmo) {
                        if week.iter().all(|c| c.is_none()) {
                            continue;
                        }
                        for cell in week {
                            match cell {
                                Some(dd) => {
                                    let selected = (vy, vmo, dd) == (y, mo, d);
                                    let mut text = egui::RichText::new(format!("{dd:>2}"));
                                    if (vy, vmo, dd) == today {
                                        text = text.underline().color(ACCENT);
                                    }
                                    let r = ui.add_sized(
                                        [26.0, 20.0],
                                        egui::Button::selectable(selected, text),
                                    );
                                    if r.clicked() {
                                        picked = Some(with_day(shown, vy, vmo, dd));
                                        ui.close();
                                    }
                                }
                                None => {
                                    ui.label("");
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                if ui.small_button("today").on_hover_text("today, at the time shown").clicked() {
                    let (ty, tm, td) = today;
                    picked = Some(with_day(shown, ty, tm, td));
                    ui.close();
                }
                ui.label(egui::RichText::new("underlined: today").small().color(DIM));
            });
        });
    picked
}

/// The day as a strip from 00:00 to 24:00, night dark and day light, the shown time
/// marked by the sun or the moon. A click or a drag along it picks the minute.
fn day_strip(ui: &mut egui::Ui, shown: f64, quick: &QuickTimes, place: &Place) -> Option<u32> {
    let height = 26.0;
    let labels = 14.0;
    let width = ui.available_width();
    let (outer, resp) =
        ui.allocate_exact_size(egui::vec2(width, height + labels), egui::Sense::click_and_drag());
    let rect = egui::Rect::from_min_size(outer.min, egui::vec2(width, height));
    let x_of = |minute: f32| rect.left() + rect.width() * strip_fraction(minute);
    let painter = ui.painter_at(outer.expand(2.0));
    // Colour stops along the day: night, then dawn into day and dusk into night.
    let stops: Vec<(f32, egui::Color32)> = match (quick.sunrise, quick.sunset) {
        (Some(r), Some(s)) => {
            let (r, s) = (minute_of(r), minute_of(s));
            vec![
                (0.0, NIGHT),
                ((r - TWILIGHT_MIN).max(0.0), NIGHT),
                ((r + TWILIGHT_MIN).min(1440.0), DAY),
                ((s - TWILIGHT_MIN).max(0.0), DAY),
                ((s + TWILIGHT_MIN).min(1440.0), NIGHT),
                (1440.0, NIGHT),
            ]
        }
        _ => {
            // No sunrise or sunset: all day or all night, by the sun at midday.
            let noon = with_minute(shown, 12 * 60);
            let up = sun_position(noon, place.lat, place.lon).elevation_deg > 0.0;
            let c = if up { DAY } else { NIGHT };
            vec![(0.0, c), (1440.0, c)]
        }
    };
    let mut mesh = egui::Mesh::default();
    for w in stops.windows(2) {
        let (a, ca) = w[0];
        let (b, cb) = w[1];
        if b <= a {
            continue;
        }
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(egui::pos2(x_of(a), rect.top()), ca);
        mesh.colored_vertex(egui::pos2(x_of(b), rect.top()), cb);
        mesh.colored_vertex(egui::pos2(x_of(b), rect.bottom()), cb);
        mesh.colored_vertex(egui::pos2(x_of(a), rect.bottom()), ca);
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    painter.add(egui::Shape::mesh(mesh));
    let line = ui.visuals().widgets.noninteractive.bg_stroke;
    painter.rect_stroke(rect, 3.0, line, egui::StrokeKind::Outside);
    // Hours: a tick every three, a label every six.
    for hour in (0..=24).step_by(3) {
        let x = x_of(hour as f32 * 60.0);
        let long = hour % 6 == 0;
        painter.line_segment(
            [egui::pos2(x, rect.bottom()), egui::pos2(x, rect.bottom() + if long { 4.0 } else { 2.0 })],
            egui::Stroke::new(1.0, DIM),
        );
        if long {
            let align = match hour {
                0 => egui::Align2::LEFT_TOP,
                24 => egui::Align2::RIGHT_TOP,
                _ => egui::Align2::CENTER_TOP,
            };
            painter.text(
                egui::pos2(x, rect.bottom() + 3.0),
                align,
                format!("{hour:02}"),
                egui::FontId::monospace(10.0),
                DIM,
            );
        }
    }
    // The shown time: the sun by day, the moon by night.
    let now = minute_of(shown);
    let x = x_of(now);
    let up = sun_position(shown, place.lat, place.lon).elevation_deg > 0.0;
    painter.line_segment(
        [egui::pos2(x, rect.top() - 2.0), egui::pos2(x, rect.bottom() + 2.0)],
        egui::Stroke::new(2.0, egui::Color32::WHITE),
    );
    painter.circle(
        egui::pos2(x, rect.center().y),
        7.0,
        if up { SUN } else { MOON },
        egui::Stroke::new(1.5, egui::Color32::from_black_alpha(200)),
    );
    // The time under the pointer.
    if let Some(p) = resp.hover_pos() {
        let m = minute_at((p.x - rect.left()) / rect.width());
        let text = format!("{:02}:{:02}", m / 60, m % 60);
        resp.clone().on_hover_text_at_pointer(text);
    }
    let pointer = resp.interact_pointer_pos();
    if resp.clicked() || resp.dragged() {
        pointer.map(|p| minute_at((p.x - rect.left()) / rect.width()))
    } else {
        None
    }
}

/// An on/off switch with its label; the response is marked changed when it flips.
fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    ui.horizontal(|ui| {
        let size = egui::vec2(32.0, 16.0);
        let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
        let text = ui.add(egui::Label::new(label).sense(egui::Sense::click()));
        if resp.clicked() || text.clicked() {
            *on = !*on;
            resp.mark_changed();
        }
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let enabled = ui.is_enabled();
        let off = ui.visuals().widgets.inactive.bg_fill;
        let mut track = egui::Color32::from_rgb(
            lerp(off.r(), ACCENT.r(), t),
            lerp(off.g(), ACCENT.g(), t),
            lerp(off.b(), ACCENT.b(), t),
        );
        if !enabled {
            track = track.gamma_multiply(0.4);
        }
        let painter = ui.painter();
        let r = rect.height() / 2.0;
        painter.rect_filled(rect, r, track);
        let cx = rect.left() + r + t * (rect.width() - 2.0 * r);
        painter.circle_filled(egui::pos2(cx, rect.center().y), r - 2.0, egui::Color32::WHITE);
        resp.union(text)
    })
    .inner
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 December 2026 is a Tuesday: the grid starts on Monday, so the 1st is in the
    /// second column and the 31st in the fifth row's fourth column.
    #[test]
    fn month_grid_starts_on_monday() {
        let g = month_grid(2026, 12);
        assert_eq!(g[0], [None, Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)]);
        assert_eq!(g[4][3], Some(31));
        assert_eq!(g[4][4], None);
        assert!(g[5].iter().all(|d| d.is_none()));
    }

    /// February 2027 starts on a Monday and has 28 days: four full rows.
    #[test]
    fn month_grid_february() {
        let g = month_grid(2027, 2);
        assert_eq!(g[0][0], Some(1));
        assert_eq!(g[3][6], Some(28));
        assert!(g[4].iter().all(|d| d.is_none()));
    }

    #[test]
    fn weekday_from_day_number() {
        // 1 January 1970 was a Thursday (Monday = 0).
        assert_eq!(weekday_mon0(0), 3);
        assert_eq!(weekday_mon0(4), 0);
        assert_eq!(weekday_mon0(-1), 2);
    }

    #[test]
    fn month_steps_cross_years_and_stop_at_the_ends() {
        assert_eq!(step_month(2026, 12, 1), (2027, 1));
        assert_eq!(step_month(2026, 1, -1), (2025, 12));
        assert_eq!(step_month(2026, 6, 12), (2027, 6));
        assert_eq!(step_month(2100, 12, 1), (2100, 12));
        assert_eq!(step_month(1950, 1, -1), (1950, 1));
    }

    /// The strip runs from 00:00 at its left edge to 24:00 at its right one; the
    /// pointer picks the nearest minute, 23:59 at the far right.
    #[test]
    fn strip_minute_under_the_pointer() {
        assert_eq!(minute_at(0.0), 0);
        assert_eq!(minute_at(0.5), 720);
        assert_eq!(minute_at(0.25), 360);
        assert_eq!(minute_at(1.0), 1439);
        assert_eq!(minute_at(-0.2), 0);
        assert_eq!(minute_at(1.3), 1439);
        assert!((strip_fraction(720.0) - 0.5).abs() < 1e-6);
    }

    /// The quick times on 18 December 2026 at Tusa: sunrise 07:14 and sunset 16:46
    /// (as the tab's line gives them), noon halfway between.
    #[test]
    fn quick_times_at_tusa_in_december() {
        use crate::solar::local_hm;
        let (lat, lon) = (38.02, 14.137);
        let shown = crate::solar::unix_from_local(2026, 12, 18, 10, 0);
        let q = quick_times(shown, lat, lon);
        let hm = |t: f64| {
            let (_, h, m) = local_hm(t + 30.0);
            (h, m)
        };
        assert_eq!(hm(q.sunrise.unwrap()), (7, 14));
        assert_eq!(hm(q.sunset.unwrap()), (16, 46));
        let noon = q.noon.unwrap();
        assert!((noon - (q.sunrise.unwrap() + q.sunset.unwrap()) / 2.0).abs() < 1.0);
    }

    /// Far north in midwinter the sun does not rise: no quick times.
    #[test]
    fn quick_times_polar_night() {
        let shown = crate::solar::unix_from_local(2026, 12, 18, 10, 0);
        let q = quick_times(shown, 78.0, 15.0);
        assert!(q.sunrise.is_none() && q.sunset.is_none() && q.noon.is_none());
    }

    /// Picking a day keeps the time of day.
    #[test]
    fn picking_a_day_keeps_the_time() {
        use crate::solar::{civil_from_days, local_hm};
        let shown = crate::solar::unix_from_local(2026, 12, 18, 16, 45);
        let t = with_day(shown, 2027, 6, 21);
        let (day, h, m) = local_hm(t);
        assert_eq!(civil_from_days(day), (2027, 6, 21));
        assert_eq!((h, m), (16, 45));
        // A day past the month's end is its last day.
        let t = with_day(shown, 2027, 2, 31);
        assert_eq!(civil_from_days(local_hm(t).0), (2027, 2, 28));
        let t = with_day(shown, 2028, 2, 31);
        assert_eq!(civil_from_days(local_hm(t).0), (2028, 2, 29));
    }

    /// With the nights skipped, a time picked on the strip inside the night stays on the
    /// shown day, at the night's edge: picking 22:00 again and again does not move the
    /// date (the clock would otherwise jump each pick to the next morning).
    #[test]
    fn strip_pick_at_night_keeps_the_day() {
        use crate::sky_clock::night_jump;
        use crate::solar::local_hm;
        let (lat, lon) = (38.02, 14.137);
        let shown = crate::solar::unix_from_local(2026, 12, 18, 16, 45);
        let day = local_hm(shown).0;
        let t = strip_pick(shown, 22 * 60, true, lat, lon);
        assert_eq!(local_hm(t).0, day);
        let w = crate::sky_clock::night_windows(day, lat, lon);
        assert!(night_jump(t, &w).is_none());
        // (half an hour after the 16:46 sunset, less a minute)
        assert_eq!(local_hm(t + 30.0).1, 17);
        assert_eq!(strip_pick(t, 22 * 60, true, lat, lon), t);
        // Before dawn: the night's end, the same day.
        let t = strip_pick(shown, 3 * 60, true, lat, lon);
        assert_eq!(local_hm(t).0, day);
        assert!(night_jump(t, &w).is_none());
        assert_eq!(local_hm(t + 30.0).1, 6);
        // Nights not skipped: the time as picked.
        let t = strip_pick(shown, 22 * 60, false, lat, lon);
        assert_eq!(local_hm(t), (day, 22, 0));
    }

    /// Moving along the strip keeps the day.
    #[test]
    fn picking_a_minute_keeps_the_day() {
        use crate::solar::local_hm;
        let shown = crate::solar::unix_from_local(2026, 12, 18, 16, 45);
        let t = with_minute(shown, 6 * 60 + 5);
        let (day, h, m) = local_hm(t);
        assert_eq!(day, local_hm(shown).0);
        assert_eq!((h, m), (6, 5));
    }
}
