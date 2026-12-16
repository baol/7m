//! The touch menu (egui): car, scene, replay, the 4x4 lever, the traction aid, back to the
//! start, help, resume. Opened by the touch layer's Menu button; it pauses the game while
//! it is open (only a pause it made is let go when it closes). On the touch layer the
//! setup drawer is hidden and this is the way to these choices; on the PC it is not built.
//!
//! Also the replay bar: while the game is paused on the touch layer (the replay), play /
//! pause, a slider over the recording, the three play speeds and Exit, along the bottom of
//! the screen. It stands in for the PC's telemetry panel, which stays closed there.

use crate::cars::CarKind;
use crate::drawer::{ACCENT, DIM, PANEL, TEXT, WIDGET, YELLOW};
use crate::scene::SceneId;
use crate::sim::Sim;
use crate::touch_view::{TouchFrameRes, TouchMode};
use crate::{SimRes, UiCapture, UiFlags};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};

/// A row of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Car(CarKind),
    Scene(SceneId),
    /// The replay of the last minutes (the game stays paused).
    Replay,
    /// The hatchback 4x4's lever: the rear axle in or out (no low range in the model).
    FourByFour,
    TractionAid,
    BackToStart,
    Help,
    Resume,
}

/// The menu's rows for car `kind`: the cars (all of them), the scenes that can be loaded,
/// replay, the 4x4 lever (only on a car that has one), the traction aid, back to the start,
/// help, resume.
pub fn menu_items(kind: CarKind, available: impl Fn(SceneId) -> bool) -> Vec<MenuItem> {
    let mut v: Vec<MenuItem> = CarKind::ALL.into_iter().map(MenuItem::Car).collect();
    v.extend(
        SceneId::ALL
            .into_iter()
            .filter(|s| available(*s))
            .map(MenuItem::Scene),
    );
    v.push(MenuItem::Replay);
    if kind.has_transfer() {
        v.push(MenuItem::FourByFour);
    }
    v.extend([
        MenuItem::TractionAid,
        MenuItem::BackToStart,
        MenuItem::Help,
        MenuItem::Resume,
    ]);
    v
}

/// What the menu does after an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuOutcome {
    /// The menu stays open (a toggle).
    Stay,
    /// The menu closes and the game runs.
    Resume,
    /// The menu closes, the game stays paused: the replay.
    Replay,
    /// The menu closes and the help shows.
    Help,
}

/// Does `item` to the sim (the choice of car saved unless `persist` is off) and says what
/// the menu does next. On an error the caller shows it and the menu stays: a scene that
/// cannot be loaded changes nothing; a car whose choice cannot be saved is changed all the
/// same.
pub fn activate(item: MenuItem, sim: &mut Sim, persist: bool) -> Result<MenuOutcome, String> {
    Ok(match item {
        MenuItem::Car(k) => {
            // (Only the save can fail: the car is changed all the same, and the menu stays
            // open on it so the error is seen.)
            crate::input::choose_car(sim, k, persist).inspect_err(|e| warn!("{e}"))?;
            MenuOutcome::Resume
        }
        MenuItem::Scene(id) => {
            crate::input::choose_scene(sim, id)?;
            MenuOutcome::Resume
        }
        MenuItem::Replay => MenuOutcome::Replay,
        MenuItem::FourByFour => {
            sim.toggle_transfer();
            MenuOutcome::Stay
        }
        MenuItem::TractionAid => {
            sim.shaper.traction_aid = !sim.shaper.traction_aid;
            MenuOutcome::Stay
        }
        MenuItem::BackToStart => {
            crate::input::back_to_start(sim);
            MenuOutcome::Resume
        }
        MenuItem::Help => MenuOutcome::Help,
        MenuItem::Resume => MenuOutcome::Resume,
    })
}

/// The menu: open or not, the row a controller has selected, and whether the pause is the
/// menu's own.
#[derive(Resource, Default)]
pub struct TouchMenu {
    pub open: bool,
    pub sel: usize,
    paused_by_menu: bool,
    /// A controller has moved the selection since the menu opened: only then is it drawn
    /// (a touch player sees no second highlight).
    nav_used: bool,
}

/// The row the selection starts on: the current car's.
pub fn start_row(items: &[MenuItem], kind: CarKind) -> usize {
    items
        .iter()
        .position(|i| *i == MenuItem::Car(kind))
        .unwrap_or(0)
}

impl TouchMenu {
    /// Opens the menu and pauses the game, if it is not paused already (a replay).
    pub fn open(&mut self, flags: &mut UiFlags) {
        if self.open {
            return;
        }
        self.open = true;
        self.sel = 0;
        self.nav_used = false;
        self.paused_by_menu = !flags.paused;
        flags.paused = true;
    }

    /// Closes the menu (B, the Menu button): the game runs again only if the menu paused it.
    pub fn close(&mut self, flags: &mut UiFlags) {
        if !self.open {
            return;
        }
        self.open = false;
        if self.paused_by_menu {
            flags.paused = false;
        }
        self.paused_by_menu = false;
    }

    /// After an item: `Resume` closes and runs the game (a replay too), `Replay` closes and
    /// keeps the pause, `Help` closes as `close` does and shows the help, `Stay` stays.
    pub fn finish(&mut self, out: MenuOutcome, flags: &mut UiFlags) {
        match out {
            MenuOutcome::Stay => {}
            MenuOutcome::Resume => {
                self.open = false;
                self.paused_by_menu = false;
                flags.paused = false;
            }
            MenuOutcome::Replay => {
                self.open = false;
                self.paused_by_menu = false;
                flags.paused = true;
            }
            MenuOutcome::Help => {
                self.close(flags);
                flags.help = true;
            }
        }
    }

    /// Moves the selection `dir` rows in a list of `len`, clamped (no wrap).
    /// A `dir` other than 0 is a controller's move: from then on the selection is drawn.
    pub fn nav(&mut self, len: usize, dir: i32) {
        let last = len.saturating_sub(1) as i64;
        self.sel = (self.sel as i64 + dir as i64).clamp(0, last) as usize;
        self.nav_used |= dir != 0;
    }

    /// The row to outline: the selection, once a controller has moved it since opening.
    pub fn outline(&self) -> Option<usize> {
        self.nav_used.then_some(self.sel)
    }
}

/// The menu on the touch layer (only there: on the PC the drawer has these choices).
/// Needs `TouchPlugin` first, which decides whether the touch layer is on.
pub struct TouchMenuPlugin;

impl Plugin for TouchMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TouchMenu>();
        let enabled = app
            .world()
            .get_resource::<TouchMode>()
            .expect("TouchPlugin before TouchMenuPlugin")
            .enabled;
        if enabled {
            app.add_systems(
                EguiPrimaryContextPass,
                (touch_menu_ui, replay_bar_ui)
                    .chain()
                    .after(crate::drawer::drawer_ui),
            );
        }
    }
}

/// Card width [pt]: the plan's figure (builder's call), room for a scene name at the
/// text size in one row and two car names side by side.
const CARD_W: f32 = 560.0;
/// Row height [pt]: Apple's minimum touch target (Human Interface Guidelines, 44 pt).
const ROW_H: f32 = 44.0;
/// Item text [pt]. Estimate: readable at arm's length on an 11-inch screen, as the plan
/// asks (larger than the drawer's 12-14 pt).
const TEXT_PT: f32 = 20.0;
/// Section label text [pt]. Estimate, a step below the items.
const LABEL_PT: f32 = 15.0;
/// Gap between rows [pt]. Estimate: enough that a finger between two rows is not on both.
const GAP: f32 = 8.0;
/// Width of the outline on the controller's selected row [pt]. Estimate, plainly visible.
const SEL_STROKE: f32 = 3.0;
/// Fill of the current car and scene: the drawer's widget colour, lighter (the look).
const CURRENT: egui::Color32 = egui::Color32::from_rgb(92, 98, 132);
/// How long an error toast stays [s]: as long as the next-scene key's.
const TOAST_S: f64 = 6.0;

/// Opens the menu on the touch Menu button and draws it while it is open: a card in the
/// middle of the screen, the rows at least 44 pt tall, nothing that needs a hover.
#[allow(clippy::too_many_arguments)]
pub fn touch_menu_ui(
    mut contexts: EguiContexts,
    mut menu: ResMut<TouchMenu>,
    mut flags: ResMut<UiFlags>,
    mut sim: ResMut<SimRes>,
    touch: Res<TouchFrameRes>,
    mut cui: ResMut<crate::control::ControlUi>,
    choice: Res<crate::cars::CarChoice>,
    time: Res<Time>,
    mut cap: ResMut<UiCapture>,
    tele: Res<crate::telemetry::Rewind>,
    mut scenes: Local<Vec<SceneId>>,
) -> Result {
    if flags.frozen {
        return Ok(());
    }
    if touch.0.menu {
        if menu.open {
            menu.close(&mut flags);
        } else {
            menu.open(&mut flags);
            // The baked scenes, looked up once per opening (a file check each).
            *scenes = SceneId::ALL.into_iter().filter(|s| s.available()).collect();
            let items = menu_items(sim.0.kind, |s| scenes.contains(&s));
            menu.sel = start_row(&items, sim.0.kind);
        }
    }
    if !menu.open {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let items = menu_items(sim.0.kind, |s| scenes.contains(&s));
    let n = items.len();
    menu.nav(n, 0);
    let screen = ctx.content_rect();
    // Above the telemetry panel while it is open (its plots are drawn over egui).
    let free = screen.height() - tele.panel_h;
    let mut picked = None;
    egui::Area::new(egui::Id::new("touch_menu"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, -tele.panel_h / 2.0])
        .order(egui::Order::Foreground)
        .show(&ctx, |ui| {
            // (Corner radius and margin: the look, a little rounder and roomier than the
            // drawer's 10 pt.)
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    // The card's width less its two margins, 8 pt of screen kept either
                    // side on a narrow window (estimate).
                    let w = CARD_W.min(screen.width() - 16.0) - 32.0;
                    ui.set_width(w);
                    // As tall as the rows, up to the free height (the card's margins and
                    // 32 pt of road kept clear): the minimum keeps the area from staying at
                    // its first-frame size.
                    let h = (free - 64.0).max(ROW_H * 3.0);
                    egui::ScrollArea::vertical()
                        .max_height(h)
                        .min_scrolled_height(h)
                        .show(ui, |ui| {
                            picked = menu_rows(ui, &items, menu.outline(), &sim.0, w);
                        });
                });
        });
    if let Some(i) = picked {
        menu.sel = i;
        match activate(items[i], &mut sim.0, choice.persist) {
            Ok(out) => menu.finish(out, &mut flags),
            Err(e) => cui.toasts.push((e, time.elapsed_secs_f64() + TOAST_S)),
        }
    }
    cap.pointer |= ctx.is_pointer_over_egui() || ctx.egui_is_using_pointer();
    Ok(())
}

/// The rows; returns the index of the one tapped.
fn menu_rows(
    ui: &mut egui::Ui,
    items: &[MenuItem],
    sel: Option<usize>,
    sim: &Sim,
    w: f32,
) -> Option<usize> {
    let mut picked = None;
    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
    ui.label(
        egui::RichText::new("MENU")
            .size(TEXT_PT)
            .color(YELLOW)
            .strong(),
    );
    let label = |ui: &mut egui::Ui, t: &str| {
        ui.add_space(GAP / 2.0);
        ui.label(egui::RichText::new(t).size(LABEL_PT).color(DIM));
    };
    let mut button = |ui: &mut egui::Ui, i: usize, text: String, on: bool, width: f32| {
        // Every row framed (a target to see, no hover needed); the current car and scene
        // filled lighter, in yellow.
        let (fill, colour) = if on {
            (CURRENT, YELLOW)
        } else {
            (WIDGET, TEXT)
        };
        let b = egui::Button::new(egui::RichText::new(text).size(TEXT_PT).color(colour))
            .selected(on)
            .frame(true)
            .frame_when_inactive(true)
            .min_size(egui::vec2(width, ROW_H))
            .fill(fill);
        let b = if Some(i) == sel {
            b.stroke(egui::Stroke::new(SEL_STROKE, ACCENT))
        } else {
            b
        };
        if ui.add(b).clicked() {
            picked = Some(i);
        }
    };
    // Cars two to a row, the current one marked.
    label(ui, "Car");
    let cars: Vec<(usize, CarKind)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| match it {
            MenuItem::Car(k) => Some((i, *k)),
            _ => None,
        })
        .collect();
    let half = (w - GAP) / 2.0;
    for pair in cars.chunks(2) {
        ui.horizontal(|ui| {
            for &(i, k) in pair {
                button(ui, i, k.label().to_string(), sim.kind == k, half);
            }
        });
    }
    label(ui, "Scene");
    for (i, it) in items.iter().enumerate() {
        if let MenuItem::Scene(s) = it {
            button(ui, i, s.label().to_string(), sim.scene == *s, w);
        }
    }
    label(ui, "Drive");
    let on_off = |b: bool| if b { "ON" } else { "OFF" };
    for (i, it) in items.iter().enumerate() {
        let text = match it {
            MenuItem::Car(_) | MenuItem::Scene(_) => continue,
            MenuItem::Replay => "Replay".to_string(),
            MenuItem::FourByFour => format!(
                "4x4 lever (rear drive): {}",
                on_off(sim.car.transfer_engaged())
            ),
            MenuItem::TractionAid => {
                format!("Traction aid: {}", on_off(sim.shaper.traction_aid))
            }
            MenuItem::BackToStart => "Back to the start".to_string(),
            MenuItem::Help => "Help".to_string(),
            MenuItem::Resume => "Resume".to_string(),
        };
        button(ui, i, text, false, w);
    }
    picked
}

/// The replay bar shows on the touch layer while replaying, unless the menu or the help
/// picture is over it.
pub fn replay_bar_shows(touch: bool, replaying: bool, menu_open: bool, help: bool) -> bool {
    touch && replaying && !menu_open && !help
}

/// The bar's time: the cursor relative to the pause point [s].
pub fn time_label(rel: f64) -> String {
    format!("{rel:+.1} s")
}

/// Height of the bar's buttons and slider [pt]: the bar's 64 pt less 8 pt above and below
/// (`touch::REPLAY_BAR_H`), above Apple's 44 pt minimum.
const BAR_ITEM_H: f32 = 48.0;
/// Width of the play / pause button [pt]. Estimate: "Pause" at the menu's text size with
/// room either side.
const BAR_PLAY_W: f32 = 80.0;
/// Width of each speed button [pt]. Estimate: "0.25x" at the text size.
const BAR_SPEED_W: f32 = 64.0;
/// Width of the Exit button [pt]. Estimate, as the play button.
const BAR_EXIT_W: f32 = 80.0;
/// Width of the time label [pt]. Estimate: "-300.0 s" (the five-minute recording) in the
/// monospace text at the text size.
const BAR_TIME_W: f32 = 104.0;
/// Height of the slider's rail [pt]. Estimate, plainly visible.
const BAR_RAIL_H: f32 = 8.0;

/// The replay bar on the touch layer (`touch::replay_bar`): play / pause, the time, a slider
/// over the recording (the cursor moves while it is dragged), the play speeds and Exit,
/// which resumes the game. Touches on it do not drive: the game is paused, and a pause lets
/// touches reach only the corner buttons (`touch::gate`).
pub fn replay_bar_ui(
    mut contexts: EguiContexts,
    mode: Res<TouchMode>,
    menu: Res<TouchMenu>,
    mut flags: ResMut<UiFlags>,
    mut rw: ResMut<crate::telemetry::Rewind>,
    mut cap: ResMut<UiCapture>,
) -> Result {
    if flags.frozen || !replay_bar_shows(mode.enabled, rw.active, menu.open, flags.help) {
        return Ok(());
    }
    use crate::rewind::SPEEDS;
    use crate::telemetry::Act;
    let ctx = contexts.ctx_mut()?.clone();
    let bar = crate::touch::replay_bar(&mode.layout, mode.insets);
    // The frame's margin, as above and below the items.
    let margin = (crate::touch::REPLAY_BAR_H - BAR_ITEM_H) / 2.0;
    let mut acts = Vec::new();
    let mut exit = false;
    egui::Area::new(egui::Id::new("touch_replay_bar"))
        .fixed_pos(egui::pos2(bar.min.x, bar.min.y))
        .order(egui::Order::Foreground)
        // (There at once, with the replay: no fade.)
        .fade_in(false)
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(margin as i8))
                .show(ui, |ui| {
                    let inner =
                        egui::vec2(bar.width(), bar.height()) - 2.0 * egui::Vec2::splat(margin);
                    ui.set_min_size(inner);
                    ui.set_max_size(inner);
                    ui.spacing_mut().item_spacing.x = GAP;
                    ui.spacing_mut().interact_size.y = BAR_ITEM_H;
                    ui.spacing_mut().slider_rail_height = BAR_RAIL_H;
                    let rest = BAR_PLAY_W
                        + BAR_TIME_W
                        + BAR_SPEED_W * SPEEDS.len() as f32
                        + BAR_EXIT_W
                        + GAP * (SPEEDS.len() as f32 + 3.0);
                    ui.spacing_mut().slider_width = (inner.x - rest).max(MIN_SLIDER_W);
                    let text =
                        |t: String, c: egui::Color32| egui::RichText::new(t).size(TEXT_PT).color(c);
                    ui.horizontal_centered(|ui| {
                        let span = rw.ring.span();
                        let play = if rw.head.playing { "Pause" } else { "Play" };
                        let b = egui::Button::new(text(play.into(), TEXT))
                            .min_size(egui::vec2(BAR_PLAY_W, BAR_ITEM_H))
                            .fill(WIDGET);
                        if ui.add_enabled(span.is_some(), b).clicked() {
                            acts.push(Act::Toggle);
                        }
                        let (r, _) = ui.allocate_exact_size(
                            egui::vec2(BAR_TIME_W, BAR_ITEM_H),
                            egui::Sense::hover(),
                        );
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            time_label(rw.cursor_rel()),
                            egui::FontId::monospace(TEXT_PT),
                            TEXT,
                        );
                        if let Some((t0, t1)) = span {
                            let mut t = rw.head.t;
                            let s = egui::Slider::new(&mut t, t0..=t1)
                                .show_value(false)
                                .trailing_fill(true);
                            if ui.add(s).changed() {
                                acts.push(Act::Seek(t));
                            }
                        } else {
                            let (r, _) = ui.allocate_exact_size(
                                egui::vec2(ui.spacing().slider_width, BAR_ITEM_H),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                "nothing recorded",
                                egui::FontId::proportional(LABEL_PT),
                                DIM,
                            );
                        }
                        for (i, sp) in SPEEDS.iter().enumerate() {
                            let on = rw.head.speed_idx == i;
                            let b = egui::Button::new(text(
                                format!("{sp}x"),
                                if on { YELLOW } else { TEXT },
                            ))
                            .selected(on)
                            .min_size(egui::vec2(BAR_SPEED_W, BAR_ITEM_H))
                            .fill(if on { CURRENT } else { WIDGET });
                            if ui.add(b).clicked() {
                                acts.push(Act::Speed(i));
                            }
                        }
                        let b = egui::Button::new(text("Exit".into(), YELLOW))
                            .min_size(egui::vec2(BAR_EXIT_W, BAR_ITEM_H))
                            .fill(WIDGET);
                        if ui.add(b).clicked() {
                            exit = true;
                        }
                    });
                });
        });
    for a in acts {
        rw.apply(a);
    }
    if exit {
        flags.paused = false;
    }
    cap.pointer |= ctx.is_pointer_over_egui() || ctx.egui_is_using_pointer();
    Ok(())
}

/// The slider's least width [pt]: a target as wide as Apple's minimum (on a window too
/// narrow for the bar, below about 900 pt, it is short).
const MIN_SLIDER_W: f32 = crate::touch::MIN_TARGET;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::scene::SceneId;
    use crate::sim::Sim;

    fn flags(paused: bool) -> UiFlags {
        UiFlags {
            help: false,
            paused,
            autodrive: false,
            frozen: false,
        }
    }

    #[test]
    fn four_by_four_only_on_the_4x4() {
        assert!(menu_items(CarKind::Hatchback4x4, |_| true).contains(&MenuItem::FourByFour));
        assert!(!menu_items(CarKind::Roadster, |_| true).contains(&MenuItem::FourByFour));
    }

    #[test]
    fn items_in_order() {
        let items = menu_items(CarKind::Hatchback4x4, |_| true);
        let mut want: Vec<MenuItem> = CarKind::ALL.into_iter().map(MenuItem::Car).collect();
        want.extend(SceneId::ALL.into_iter().map(MenuItem::Scene));
        want.extend([
            MenuItem::Replay,
            MenuItem::FourByFour,
            MenuItem::TractionAid,
            MenuItem::BackToStart,
            MenuItem::Help,
            MenuItem::Resume,
        ]);
        assert_eq!(items, want);
    }

    #[test]
    fn unavailable_scenes_are_not_listed() {
        let items = menu_items(CarKind::Roadster, |s| s == SceneId::Lot);
        let scenes: Vec<_> = items
            .iter()
            .filter(|i| matches!(i, MenuItem::Scene(_)))
            .collect();
        assert_eq!(scenes, [&MenuItem::Scene(SceneId::Lot)]);
    }

    #[test]
    fn opening_pauses_and_closing_resumes_only_its_own_pause() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        assert!(m.open && f.paused);
        m.close(&mut f);
        assert!(!m.open && !f.paused);
        // Already paused (replaying) before the menu: closing leaves the pause.
        let mut f = flags(true);
        m.open(&mut f);
        assert!(m.open && f.paused);
        m.close(&mut f);
        assert!(!m.open && f.paused);
    }

    #[test]
    fn replay_keeps_the_pause() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.finish(MenuOutcome::Replay, &mut f);
        assert!(!m.open && f.paused);
    }

    #[test]
    fn resume_ends_any_pause() {
        let mut m = TouchMenu::default();
        let mut f = flags(true);
        m.open(&mut f);
        m.finish(MenuOutcome::Resume, &mut f);
        assert!(!m.open && !f.paused);
    }

    #[test]
    fn stay_keeps_the_menu() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.finish(MenuOutcome::Stay, &mut f);
        assert!(m.open && f.paused);
    }

    #[test]
    fn help_closes_the_menu_and_shows_help() {
        let mut sim = Sim::new();
        let out = activate(MenuItem::Help, &mut sim, false);
        assert_eq!(out, Ok(MenuOutcome::Help));
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.finish(MenuOutcome::Help, &mut f);
        assert!(!m.open && f.help);
        // The menu's own pause is let go (help gates touch by itself, see `touch::gate`).
        assert!(!f.paused);
    }

    #[test]
    fn car_from_menu_changes_car_and_resumes() {
        let mut sim = Sim::new();
        let out = activate(MenuItem::Car(CarKind::CityCar), &mut sim, false);
        assert_eq!(out, Ok(MenuOutcome::Resume));
        assert_eq!(sim.kind, CarKind::CityCar);
    }

    #[test]
    fn scene_error_stays_an_error() {
        // An unbaked scene: `set_scene` refuses and nothing changes.
        let Some(id) = SceneId::ALL.into_iter().find(|s| !s.available()) else {
            eprintln!("every scene is baked here: the error path is not reachable");
            return;
        };
        let mut sim = Sim::new();
        let out = activate(MenuItem::Scene(id), &mut sim, false);
        assert!(out.is_err());
        assert_eq!(sim.scene, SceneId::Lot);
    }

    #[test]
    fn scene_from_menu_resumes() {
        let mut sim = Sim::new();
        let out = activate(MenuItem::Scene(SceneId::Lot), &mut sim, false);
        assert_eq!(out, Ok(MenuOutcome::Resume));
        assert_eq!(sim.scene, SceneId::Lot);
    }

    #[test]
    fn traction_aid_toggles_and_stays() {
        let mut sim = Sim::new();
        let was = sim.shaper.traction_aid;
        assert_eq!(
            activate(MenuItem::TractionAid, &mut sim, false),
            Ok(MenuOutcome::Stay)
        );
        assert_eq!(sim.shaper.traction_aid, !was);
    }

    #[test]
    fn four_by_four_moves_the_lever_and_stays() {
        let mut sim = Sim::new();
        sim.set_car(CarKind::Hatchback4x4);
        let was = sim.car.transfer_engaged();
        assert_eq!(
            activate(MenuItem::FourByFour, &mut sim, false),
            Ok(MenuOutcome::Stay)
        );
        assert_eq!(sim.car.transfer_engaged(), !was);
    }

    #[test]
    fn back_to_start_resumes() {
        let mut sim = Sim::new();
        let (p, yaw) = sim.layout.spawn;
        sim.teleport([p[0] + 30.0, p[1] - 20.0], yaw + 1.0);
        assert_eq!(
            activate(MenuItem::BackToStart, &mut sim, false),
            Ok(MenuOutcome::Resume)
        );
        let t = sim.car.chassis_pose().translation;
        assert!((t.x - p[0]).hypot(t.z - p[1]) < 0.5);
    }

    #[test]
    fn replay_and_resume_items() {
        let mut sim = Sim::new();
        assert_eq!(
            activate(MenuItem::Replay, &mut sim, false),
            Ok(MenuOutcome::Replay)
        );
        assert_eq!(
            activate(MenuItem::Resume, &mut sim, false),
            Ok(MenuOutcome::Resume)
        );
    }

    #[test]
    fn selection_starts_on_the_current_car() {
        for k in CarKind::ALL {
            let items = menu_items(k, |_| true);
            assert_eq!(items[start_row(&items, k)], MenuItem::Car(k));
        }
    }

    #[test]
    fn outline_only_after_controller_navigation() {
        let mut m = TouchMenu::default();
        let mut f = flags(false);
        m.open(&mut f);
        m.sel = 2;
        assert_eq!(m.outline(), None, "no outline after opening");
        // (The UI's own clamp each frame is not a move.)
        m.nav(10, 0);
        assert_eq!(m.outline(), None);
        m.nav(10, 1);
        assert_eq!(m.outline(), Some(3));
        // Closed and opened again: hidden until the next move.
        m.close(&mut f);
        m.open(&mut f);
        assert_eq!(m.outline(), None);
    }

    #[test]
    fn replay_bar_only_while_replaying_on_touch_with_nothing_over_it() {
        // (touch layer, replaying, menu open, help) -> shows
        assert!(replay_bar_shows(true, true, false, false));
        assert!(
            !replay_bar_shows(false, true, false, false),
            "never on the PC"
        );
        assert!(
            !replay_bar_shows(true, false, false, false),
            "not while driving"
        );
        assert!(
            !replay_bar_shows(true, true, true, false),
            "the menu covers it"
        );
        assert!(
            !replay_bar_shows(true, true, false, true),
            "the help covers it"
        );
    }

    #[test]
    fn replay_bar_time_label() {
        assert_eq!(time_label(-3.04), "-3.0 s");
        assert_eq!(time_label(0.0), "+0.0 s");
        assert_eq!(time_label(-299.96), "-300.0 s");
    }

    #[test]
    fn nav_clamps() {
        let mut m = TouchMenu::default();
        m.nav(5, -1);
        assert_eq!(m.sel, 0);
        m.sel = 4;
        m.nav(5, 1);
        assert_eq!(m.sel, 4);
        m.nav(5, -1);
        assert_eq!(m.sel, 3);
        // A shorter list (another car) pulls the selection in.
        m.nav(2, 0);
        assert_eq!(m.sel, 1);
    }
}
