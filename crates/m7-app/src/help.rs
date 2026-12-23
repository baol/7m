//! The help overlay (H / F1 / gamepad Start): a centred card over a dimmed view, with the
//! controls in sections, keys drawn as keycaps. A click on the card closes it too
//! (`show`). Drawn with egui, in the setup drawer's
//! look (`drawer::setup_style` sets the fonts and colours on the shared context). A row names
//! the function, not its key: remappable ones show the keys bound now (`keymap`, the drawer's
//! Keyboard tab), the others those the keyboard's file fixes for them.
//! On the touch layer (iOS, `--touch`) `touch_menu::touch_help_ui` draws instead: labels
//! over the touch controls, or the `IOS_PAD` card while a controller is in use.

use crate::controls::Function;
use crate::keymap::CAP_UP as UP;
use crate::keymap::{fixed_caps, KeyMap, CAP_DOWN as DOWN, CAP_LEFT as LEFT, CAP_RIGHT as RIGHT};
use crate::UiFlags;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};

pub struct HelpPlugin;

impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        // After the drawer, which styles the context on its first frame; before the two
        // cards shown over the help, which move themselves to the top each frame: egui
        // brings a pressed area to the front, and theirs is the last word.
        app.add_systems(
            EguiPrimaryContextPass,
            help_ui
                .after(crate::drawer::drawer_ui)
                .before(crate::try_card::card_ui)
                .before(crate::qr::card_ui),
        );
    }
}

/// One thing in a row's key column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum K {
    /// A controller's button, drawn as a keycap.
    Cap(&'static str),
    /// "or", drawn as a dim slash between keycaps.
    Or,
    /// A plain word ("drag", "left stick").
    Word(&'static str),
    /// The keys bound to a function now, as keycaps with "or" between them.
    Act(Function),
    /// Two functions side by side (steer left, right): their first keys, "or", their
    /// second keys.
    Pair(Function, Function),
    /// The keys fixed for a function, as keycaps with "or" between them.
    Fixed(Function),
    /// The first of them alone, where the others are the same key elsewhere on the keyboard
    /// (Enter, and the numpad's).
    OneFixed(Function),
}
use K::{Act, Cap, Fixed, OneFixed, Or, Pair, Word};

/// One thing in a row's key column, with the bindings filled in.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Cap(String),
    Or,
    Word(String),
}

/// A row's keys with the bindings in `map` (a function without a key shows "unbound").
pub fn expand(keys: &[K], map: &KeyMap) -> Vec<Item> {
    let mut out = Vec::new();
    let list = |v: Vec<String>, out: &mut Vec<Item>| {
        for (i, c) in v.into_iter().enumerate() {
            if i > 0 {
                out.push(Item::Or);
            }
            out.push(Item::Cap(c));
        }
    };
    let caps = |a: Function, out: &mut Vec<Item>| {
        let v = map.caps(a);
        if v.is_empty() {
            out.push(Item::Word("unbound".into()));
        }
        list(v, out);
    };
    for k in keys {
        match *k {
            Cap(s) => out.push(Item::Cap(s.to_string())),
            Or => out.push(Item::Or),
            Word(s) => out.push(Item::Word(s.to_string())),
            Act(a) => caps(a, &mut out),
            Fixed(a) => list(fixed_caps(a), &mut out),
            OneFixed(a) => list(fixed_caps(a).into_iter().take(1).collect(), &mut out),
            Pair(a, b) => {
                let (ka, kb) = (map.caps(a), map.caps(b));
                if ka.len() == kb.len() && !ka.is_empty() {
                    for (i, (x, y)) in ka.into_iter().zip(kb).enumerate() {
                        if i > 0 {
                            out.push(Item::Or);
                        }
                        out.push(Item::Cap(x));
                        out.push(Item::Cap(y));
                    }
                } else {
                    caps(a, &mut out);
                    out.push(Item::Word(",".into()));
                    caps(b, &mut out);
                }
            }
        }
    }
    out
}

/// Where a row applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On {
    All,
    Desktop,
    Web,
    /// Where the game can end itself: not in a browser tab, not on iOS.
    Quit,
    /// Where it cannot.
    NoQuit,
    /// Where the minimap is drawn: not on iOS, whose touch layer leaves it out.
    Map,
}

#[derive(Debug)]
pub struct Row {
    pub keys: &'static [K],
    pub what: &'static str,
    pub on: On,
}

const fn row(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::All,
    }
}
const fn desktop(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::Desktop,
    }
}
const fn map(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::Map,
    }
}
const fn web(keys: &'static [K], what: &'static str) -> Row {
    Row {
        keys,
        what,
        on: On::Web,
    }
}

#[derive(Debug)]
pub struct Section {
    pub title: &'static str,
    /// A dim line under the title.
    pub note: Option<&'static str>,
    pub rows: &'static [Row],
}

pub const DRIVE: Section = Section {
    title: "DRIVE",
    note: None,
    rows: &[
        row(&[Act(Function::Throttle)], "throttle"),
        row(&[Act(Function::Brake)], "brake"),
        row(&[Pair(Function::SteerLeft, Function::SteerRight)], "steer"),
        row(&[Act(Function::Handbrake)], "handbrake"),
        row(&[Act(Function::ShiftUp)], "shift up"),
        row(&[Act(Function::ShiftDown)], "shift down"),
        row(&[Act(Function::Neutral)], "neutral"),
        row(&[Act(Function::Engine)], "switch engine"),
        row(
            &[Act(Function::CarControl)],
            "car's own control",
        ),
        row(&[Act(Function::InputAids)], "input aids on / off"),
    ],
};

pub const CAR: Section = Section {
    title: "CAR & SCENE",
    note: None,
    rows: &[
        // (Commas, not " / ": with six names the line is as wide as the card allows.)
        row(&[Act(Function::Car)], "next car"),
        row(
            &[Act(Function::StartRun)],
            "start a timed run",
        ),
        row(
            &[Act(Function::Reset)],
            "reset",
        ),
        row(
            &[Act(Function::BackToStart)],
            "back to the start",
        ),
        row(
            &[Act(Function::RestartRun)],
            "restart the timed run",
        ),
        row(
            &[Act(Function::NextScene)],
            "next scene",
        ),
    ],
};

pub const VIEW: Section = Section {
    title: "VIEW",
    note: None,
    rows: &[
        row(
            &[Act(Function::Camera)],
            "camera  chase / cockpit / orbit / top",
        ),
        row(&[Word("mouse")], "orbit: drag turns, wheel zooms"),
        desktop(&[Word("clock")], "drag: time; corners H D M: wheel / drag; NOW"),
        desktop(&[Word("dash")], "click the lamps and switches"),
        row(&[Act(Function::FrameFlex)], "frame flex  x1 / x20 / x100"),
        row(&[Act(Function::Body)], "body  solid / translucent / frame"),
        row(&[Act(Function::EngineSound)], "engine sound on / off"),
        row(&[Act(Function::Minimap)], "minimap  near / wide / off"),
    ],
};

pub const PANELS: Section = Section {
    title: "PANELS & TOOLS",
    note: None,
    rows: &[
        row(&[Fixed(Function::Telemetry)], "telemetry plots"),
        row(
            &[Fixed(Function::Drawer)],
            "setup drawer; Keyboard tab: keys",
        ),
        row(
            &[Fixed(Function::ControllerTab)],
            "controller: wheel, pedals, curves",
        ),
        desktop(
            &[Act(Function::Screenshot), Or, Fixed(Function::Screenshot)],
            "screenshot, then pin notes on it",
        ),
        web(
            &[Act(Function::Screenshot)],
            "copy where you are, then pin notes",
        ),
        row(&[Fixed(Function::Help)], "this help"),
        Row {
            keys: &[Fixed(Function::Quit)],
            what: "close what is open; then quit",
            on: On::Quit,
        },
        Row {
            keys: &[Fixed(Function::Back)],
            what: "close what is open",
            on: On::NoQuit,
        },
    ],
};

/// The world scene's globe (a beta, `--globe`): keys while it is open (`globe.rs`). Not in
/// the web build, which has no world scene yet.
pub const GLOBE: Section = Section {
    title: "GLOBE (BETA)",
    note: Some("7m --globe; keys while it is open:"),
    rows: &[
        desktop(&[Word("drag")], "turn the earth; arrow keys too"),
        desktop(
            &[Fixed(Function::GlobeIn), Fixed(Function::GlobeOut)],
            "closer / farther; mouse wheel too",
        ),
        desktop(&[Word("click")], "choose a place"),
        desktop(&[OneFixed(Function::GlobeDrive)], "drive there"),
        desktop(
            &[Fixed(Function::GlobeNextArea)],
            "over the next area's start",
        ),
        desktop(&[Fixed(Function::Back)], "close the globe"),
    ],
};

pub const REPLAY: Section = Section {
    title: "PAUSE & REPLAY",
    note: Some("the last 5 minutes; keys while paused:"),
    rows: &[
        row(&[Act(Function::Pause)], "pause / back to the live car"),
        row(&[Fixed(Function::ReplayPlay)], "play / pause the replay"),
        row(
            &[Fixed(Function::ReplayBack), Fixed(Function::ReplayForward)],
            "one frame back / forward",
        ),
        row(
            &[
                Fixed(Function::ReplayPrevSlide),
                Fixed(Function::ReplayNextSlide),
            ],
            "previous / next slide",
        ),
        row(
            &[Fixed(Function::ReplayFaster), Fixed(Function::ReplaySlower)],
            "replay speed",
        ),
        row(
            &[Fixed(Function::ReplayFirst), Fixed(Function::ReplayLast)],
            "start / end of the recording",
        ),
    ],
};

pub const GAMEPAD: Section = Section {
    title: "GAMEPAD",
    note: None,
    rows: &[
        row(&[Word("left stick")], "steer; flick it for small steps"),
        row(&[Cap("RT"), Cap("LT")], "throttle, brake"),
        row(&[Cap("B"), Or, Cap("RB")], "shift up"),
        row(&[Cap("A"), Or, Cap("LB")], "shift down"),
        row(&[Cap("X")], "handbrake"),
        row(&[Cap("Y")], "camera"),
        row(&[Cap("Back")], "reset the car"),
        row(&[Word("d-pad down")], "start a timed run"),
        row(&[Word("d-pad up")], "restart the timed run"),
        row(&[Word("d-pad left")], "car's own control"),
        map(&[Word("d-pad right")], "minimap  near / wide / off"),
        row(&[Word("right stick")], "up / down: shift; click: neutral"),
        row(&[Cap("Start")], "this help"),
    ],
};

/// The controller on the iPad (the touch help shows it while a controller is in use): the
/// gamepad rows, but its Menu button (mapped to Start) opens the touch menu, where the help
/// is, instead of the help itself. Kept row for row with `GAMEPAD` (tested).
pub const IOS_PAD: Section = Section {
    title: "CONTROLLER",
    note: None,
    rows: &[
        row(&[Word("left stick")], "steer; flick it for small steps"),
        row(&[Cap("RT"), Cap("LT")], "throttle, brake"),
        row(&[Cap("B"), Or, Cap("RB")], "shift up"),
        row(&[Cap("A"), Or, Cap("LB")], "shift down"),
        row(&[Cap("X")], "handbrake"),
        row(&[Cap("Y")], "camera"),
        row(&[Cap("Back")], "reset the car"),
        row(&[Word("d-pad down")], "start a timed run"),
        row(&[Word("d-pad up")], "restart the timed run"),
        row(&[Word("d-pad left")], "car's own control"),
        map(&[Word("d-pad right")], "minimap  near / wide / off"),
        row(&[Word("right stick")], "up / down: shift; click: neutral"),
        row(
            &[Cap("Menu")],
            "touch menu (help is in it); d-pad and A in it, B closes",
        ),
    ],
};

pub const WHEEL: Section = Section {
    title: "WHEEL & PEDALS",
    note: None,
    rows: &[row(
        &[Fixed(Function::ControllerTab)],
        "bind them; 1:1 steering, no aids",
    )],
};

/// The card's three columns, top to bottom.
pub const COLUMNS: [&[Section]; 3] = [
    &[DRIVE, CAR, WHEEL],
    &[VIEW, PANELS, GLOBE],
    &[REPLAY, GAMEPAD],
];

/// Credits for the real-road scene data (required attribution; full text in
/// SCENE-LICENCE.md).
pub const CREDITS: &str = "Road scenes: © OpenStreetMap contributors (ODbL). Terrain: \
Ministero dell'Ambiente e della Sicurezza Energetica – Geoportale Nazionale, Piano \
Straordinario di Telerilevamento (lidar), CC BY 4.0 (modified); in the Busa, Provincia \
Autonoma di Trento – LiDAR PAT 2014 / 2018, CC BY 4.0 (modified). Contains modified \
Copernicus DEM data, © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, \
provided under COPERNICUS by the European Union and ESA; colours checked against \
Copernicus Sentinel data 2025. The scene files are offered under the ODbL 1.0 \
(SCENE-LICENCE.md).";

pub fn shown(r: &Row) -> bool {
    match r.on {
        On::All => true,
        On::Desktop => !cfg!(target_arch = "wasm32"),
        On::Web => cfg!(target_arch = "wasm32"),
        On::Quit => can_quit(),
        On::NoQuit => !can_quit(),
        On::Map => !cfg!(target_os = "ios"),
    }
}

/// Esc, with nothing open, can end the game (see `On::Quit`, `esc`).
pub const fn can_quit() -> bool {
    !cfg!(any(target_arch = "wasm32", target_os = "ios"))
}

// ---------------------------------------------------------------------------------------
// Look (the drawer's palette)

const ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 140, 13);
const TEXT: egui::Color32 = egui::Color32::from_rgb(242, 242, 247);
const DIM: egui::Color32 = egui::Color32::from_rgb(150, 156, 178);
pub(crate) const PANEL: egui::Color32 = egui::Color32::from_rgba_premultiplied(12, 14, 23, 245);
pub(crate) const EDGE: egui::Color32 = egui::Color32::from_rgb(52, 56, 76);
const CAP_FILL: egui::Color32 = egui::Color32::from_rgb(38, 42, 60);
const CAP_EDGE: egui::Color32 = egui::Color32::from_rgb(92, 98, 128);

const COL_W: f32 = 404.0;
const KEYS_W: f32 = 112.0;
const ROW_H: f32 = 22.0;

fn help_ui(
    mut contexts: EguiContexts,
    mut flags: ResMut<UiFlags>,
    wheel: Res<crate::wheel::WheelState>,
    mode: Res<crate::touch_view::TouchMode>,
) -> Result {
    // (On the touch layer the touch help draws instead, `touch_menu::touch_help_ui`.)
    if !flags.help || flags.frozen || mode.enabled {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    if show(&ctx, &wheel.keys).1 {
        flags.help = false;
    }
    Ok(())
}

/// One pass of the help: the dimmed view and the card; where the card is and whether it
/// was clicked. A click anywhere on the card closes it, as it hides the tuning page's
/// card and the "Try this" card, by the same means (`qr::click_area`): the click is the
/// card's and does not reach the game. A click beside the card, on the dimmed view, is
/// the game's as before (the camera's drag).
pub fn show(ctx: &egui::Context, map: &KeyMap) -> (egui::Rect, bool) {
    let screen = ctx.content_rect();
    // Dim the view behind the card (drawn only: the scene keeps running underneath).
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("help_scrim"),
    ))
    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(120));

    let (_, rect, clicked) = crate::qr::click_area(
        ctx,
        "help_card",
        egui::Align2::CENTER_CENTER,
        [0.0, 0.0],
        |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .stroke(egui::Stroke::new(1.0, EDGE))
                .corner_radius(14.0)
                .inner_margin(egui::Margin::symmetric(26, 20))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                })
                .show(ui, |ui| {
                    // (Its texts take no selection: a click on one is the card's.)
                    ui.style_mut().interaction.selectable_labels = false;
                    card(ui, screen, map)
                });
        },
    );
    (rect, clicked)
}

fn card(ui: &mut egui::Ui, screen: egui::Rect, map: &KeyMap) {
    let gap = 28.0;
    let width = 3.0 * COL_W + 2.0 * gap;
    ui.set_width(width.min(screen.width() - 80.0));
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);

    // Header: title left, how to close right.
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("7m").size(26.0).color(ACCENT).strong());
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(9.0);
            ui.label(spaced("CONTROLS", 13.0, TEXT, 3.0));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // (Right to left: the last item comes first.)
            ui.label(egui::RichText::new("to close").size(12.0).color(DIM));
            keys(
                ui,
                &expand(
                    &[Word("click"), Or, Cap("Start"), Or, Fixed(Function::Help)],
                    map,
                ),
            );
        });
    });
    ui.add_space(6.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(
        r.x_range(),
        r.top(),
        egui::Stroke::new(1.5, ACCENT.gamma_multiply(0.7)),
    );
    ui.add_space(16.0);

    // Three columns.
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in COLUMNS {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.set_width(COL_W);
                // (a section with no row shown here, as the globe's on the web, is left out)
                for (i, s) in col.iter().filter(|s| s.rows.iter().any(shown)).enumerate() {
                    if i > 0 {
                        ui.add_space(14.0);
                    }
                    section(ui, s, map);
                }
            });
        }
    });

    // Footer: scene credits.
    ui.add_space(14.0);
    let r = ui.available_rect_before_wrap();
    ui.painter()
        .hline(r.x_range(), r.top(), egui::Stroke::new(1.0, EDGE));
    ui.add_space(10.0);
    ui.label(egui::RichText::new(CREDITS).size(10.5).color(DIM));
}

pub(crate) fn spaced(
    s: &str,
    size: f32,
    colour: egui::Color32,
    spacing: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        s,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(size),
            color: colour,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job
}

pub(crate) fn section(ui: &mut egui::Ui, s: &Section, map: &KeyMap) {
    ui.label(spaced(s.title, 11.5, ACCENT, 2.0));
    if let Some(n) = s.note {
        ui.label(egui::RichText::new(n).size(11.5).color(DIM));
    }
    ui.add_space(2.0);
    for r in s.rows.iter().filter(|r| shown(r)) {
        ui.horizontal(|ui| {
            ui.set_min_height(ROW_H);
            ui.allocate_ui_with_layout(
                egui::vec2(KEYS_W, ROW_H),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(KEYS_W);
                    keys(ui, &expand(r.keys, map));
                },
            );
            ui.label(egui::RichText::new(r.what).size(13.5).color(TEXT));
        });
    }
}

pub(crate) fn keys(ui: &mut egui::Ui, ks: &[Item]) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for k in ks {
        match k {
            Item::Cap(s) => keycap(ui, s),
            Item::Or => {
                ui.label(egui::RichText::new("/").size(12.0).color(DIM));
            }
            Item::Word(s) => {
                ui.label(egui::RichText::new(s).size(12.5).color(DIM).italics());
            }
        }
    }
}

/// The width of a keycap for `s` (arrows: square).
pub fn keycap_width(ui: &egui::Ui, s: &str) -> f32 {
    if is_arrow(s) {
        return 20.0;
    }
    let galley = ui
        .painter()
        .layout_no_wrap(s.to_string(), egui::FontId::monospace(12.0), TEXT);
    (galley.size().x + 10.0).max(20.0)
}

fn is_arrow(s: &str) -> bool {
    [UP, DOWN, LEFT, RIGHT].contains(&s)
}

/// One key drawn as a keycap (arrows as triangles).
pub fn keycap(ui: &mut egui::Ui, s: &str) {
    let size = egui::vec2(keycap_width(ui, s), 19.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    paint_keycap(ui.painter(), rect, s, CAP_EDGE);
}

/// A keycap in `rect` with an edge colour (the drawer's Keyboard tab draws its key slots
/// with it).
pub fn paint_keycap(p: &egui::Painter, rect: egui::Rect, s: &str, edge: egui::Color32) {
    // A darker lower edge, as on a real key.
    p.rect_filled(
        rect.translate(egui::vec2(0.0, 1.5)),
        4.0,
        egui::Color32::from_rgb(20, 22, 32),
    );
    p.rect(
        rect,
        4.0,
        CAP_FILL,
        egui::Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let arrow = match s {
        UP => Some(egui::vec2(0.0, -1.0)),
        DOWN => Some(egui::vec2(0.0, 1.0)),
        LEFT => Some(egui::vec2(-1.0, 0.0)),
        RIGHT => Some(egui::vec2(1.0, 0.0)),
        _ => None,
    };
    match arrow {
        Some(d) => {
            let c = rect.center();
            let n = egui::vec2(-d.y, d.x);
            let pts = vec![c + d * 4.5, c - d * 3.0 + n * 4.5, c - d * 3.0 - n * 4.5];
            p.add(egui::Shape::convex_polygon(pts, TEXT, egui::Stroke::NONE));
        }
        None => {
            let galley = p.layout_no_wrap(s.to_string(), egui::FontId::monospace(12.0), TEXT);
            p.galley(rect.center() - galley.size() * 0.5, galley, TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> impl Iterator<Item = &'static Row> {
        COLUMNS
            .iter()
            .flat_map(|c| c.iter())
            .flat_map(|s| s.rows.iter())
    }

    /// One click at `at` on the help of a 1600x900 screen (none: laid out only): where the
    /// card is, whether the click closed it, and whether the game was kept from the
    /// pointer while it was pressed and released (an egui area under it, which
    /// `drawer_ui` reads into `UiCapture::pointer` each frame).
    fn click_help(at: Option<egui::Pos2>) -> (egui::Rect, bool, bool) {
        let ctx = egui::Context::default();
        let map = KeyMap::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let pass = |events: Vec<egui::Event>| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            });
            // What `is_pointer_over_egui` goes by: an area above the background under the
            // pointer. (Not the call itself: in a bare context like this one, with no
            // root panel, it takes the empty background for egui's too.)
            let taken = ctx
                .input(|i| i.pointer.interact_pos())
                .and_then(|p| ctx.layer_id_at(p))
                .is_some_and(|l| l.order != egui::Order::Background);
            let (rect, clicked) = show(&ctx, &map);
            let _ = ctx.end_pass();
            (rect, clicked, taken)
        };
        // (Two passes: egui sizes a new area in its first, unseen and not clickable.)
        pass(vec![]);
        let laid = pass(vec![]);
        let Some(at) = at else { return laid };
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        pass(vec![egui::Event::PointerMoved(at)]);
        let down = pass(vec![button(true)]);
        let up = pass(vec![button(false)]);
        assert!(!down.1, "closed by the press, not the click");
        (up.0, up.1, down.2 && up.2)
    }

    /// A click anywhere on the help card closes it (titles, keycaps, texts, credits, the
    /// space between), and the game does not get it: the pointer is egui's for the press
    /// and the release.
    #[test]
    fn click_on_the_card_closes_it_and_is_not_the_games() {
        let (rect, clicked, _) = click_help(None);
        assert!(!clicked);
        assert!(rect.width() > 900.0 && rect.height() > 300.0, "{rect:?}");
        let r = rect.shrink(3.0);
        let mut tried = 0;
        let mut y = r.top();
        while y < r.bottom() {
            let mut x = r.left();
            while x < r.right() {
                let p = egui::pos2(x, y);
                let (_, closed, taken) = click_help(Some(p));
                assert!(closed, "a click at {p:?} kept the help");
                assert!(taken, "the click at {p:?} was left to the game");
                tried += 1;
                x += 41.0;
            }
            y += 29.0;
        }
        assert!(tried > 300, "{tried}");
    }

    /// Beside the card, on the dimmed view, a click is the game's and the help stays.
    #[test]
    fn click_beside_the_card_is_the_games() {
        let (rect, ..) = click_help(None);
        let p = egui::pos2(rect.left() * 0.5, rect.center().y);
        assert!(rect.left() > 40.0, "{rect:?}");
        let (_, closed, taken) = click_help(Some(p));
        assert!(!closed && !taken, "{rect:?} {p:?} closed {closed} taken {taken}");
    }

    #[test]
    fn sections_are_complete() {
        for col in COLUMNS {
            for s in col {
                assert!(!s.rows.is_empty(), "{} has no rows", s.title);
                for r in s.rows {
                    assert!(
                        r.keys.iter().any(|k| !matches!(k, Or)),
                        "{}: row without keys",
                        s.title
                    );
                    assert!(!r.what.is_empty());
                    assert_ne!(r.keys.first(), Some(&Or));
                    assert_ne!(r.keys.last(), Some(&Or));
                }
            }
        }
        // Every remappable action has a row.
        for a in crate::keymap::OFFERED {
            assert!(
                rows().any(|r| r.keys.iter().any(|k| match *k {
                    Act(x) => x == a,
                    Pair(x, y) => x == a || y == a,
                    _ => false,
                })),
                "{a:?} is not on the help card"
            );
        }
    }

    /// The controller's d-pad: down starts a timed run, up restarts it, left is the car's
    /// own control (on the PC's card and the iPad's alike).
    #[test]
    fn the_d_pad_rows() {
        for s in [&GAMEPAD, &IOS_PAD] {
            let what = |w: &'static str| s.rows.iter().find(|r| r.keys == [Word(w)]).unwrap().what;
            assert_eq!(what("d-pad down"), "start a timed run");
            assert_eq!(what("d-pad up"), "restart the timed run");
            assert_eq!(what("d-pad left"), "car's own control");
        }
    }

    #[test]
    fn ios_pad_card_names_menu() {
        assert!(IOS_PAD
            .rows
            .iter()
            .any(|r| r.keys.first() == Some(&Cap("Menu"))));
        // Not the PC's Start: help (on iOS the Menu button opens the touch menu).
        assert!(!IOS_PAD.rows.iter().any(|r| r.keys.contains(&Cap("Start"))));
    }

    #[test]
    fn ios_pad_card_is_the_gamepad_card_otherwise() {
        let pc: Vec<_> = GAMEPAD
            .rows
            .iter()
            .filter(|r| r.keys != [Cap("Start")])
            .map(|r| (r.keys, r.what, r.on))
            .collect();
        let ios: Vec<_> = IOS_PAD
            .rows
            .iter()
            .filter(|r| r.keys != [Cap("Menu")])
            .map(|r| (r.keys, r.what, r.on))
            .collect();
        assert_eq!(pc, ios);
        assert_eq!(IOS_PAD.rows.len(), GAMEPAD.rows.len());
    }

    #[test]
    fn desktop_rows() {
        // The desktop build lists quitting and the screenshot key, not the web line.
        let shown: Vec<&Row> = rows().filter(|r| shown(r)).collect();
        assert!(shown
            .iter()
            .any(|r| r.on == On::Quit && r.keys == [Fixed(Function::Quit)]));
        assert!(!shown.iter().any(|r| r.on == On::NoQuit));
        assert_eq!(
            shown
                .iter()
                .filter(|r| r.keys.first() == Some(&Act(Function::Screenshot)))
                .count(),
            1
        );
    }

    #[test]
    fn rows_follow_the_bindings() {
        use bevy::prelude::KeyCode;
        let cap = |s: &str| Item::Cap(s.to_string());
        let find = |what: &str| rows().find(|r| r.what == what).unwrap().keys;
        // Defaults.
        let m = KeyMap::default();
        assert_eq!(expand(find("throttle"), &m), [cap(UP), Item::Or, cap("W")]);
        assert_eq!(
            expand(find("steer"), &m),
            [cap(LEFT), cap(RIGHT), Item::Or, cap("A"), cap("D")]
        );
        assert_eq!(expand(find("shift up"), &m), [cap("K"), Item::Or, cap("E")]);
        assert_eq!(expand(find("switch engine"), &m), [cap("L")]);
        assert_eq!(expand(find("engine sound on / off"), &m), [cap("V")]);
        assert_eq!(
            expand(find("screenshot, then pin notes on it"), &m),
            [cap("I"), Item::Or, cap("F12")]
        );
        // Rebound: the card shows the new keys.
        let mut m = KeyMap::default();
        m.take_over(Function::Camera, 0, KeyCode::ShiftRight)
            .unwrap();
        m.clear(Function::Camera, 1).unwrap();
        m.clear(Function::SteerRight, 1).unwrap();
        m.clear(Function::EngineSound, 0).unwrap();
        m.take_over(Function::ShiftUp, 0, KeyCode::KeyX).unwrap();
        assert_eq!(
            expand(find("camera  chase / cockpit / orbit / top"), &m),
            [cap("R Shift")]
        );
        assert_eq!(
            expand(find("steer"), &m),
            [
                cap(LEFT),
                Item::Or,
                cap("A"),
                Item::Word(",".into()),
                cap(RIGHT)
            ]
        );
        assert_eq!(
            expand(find("engine sound on / off"), &m),
            [Item::Word("unbound".into())]
        );
        assert_eq!(expand(find("shift up"), &m), [cap("X"), Item::Or, cap("E")]);
        // Fixed keys stay as they are.
        assert_eq!(expand(find("telemetry plots"), &m), [cap("F3")]);
        assert_eq!(
            expand(find("this help"), &m),
            [cap("H"), Item::Or, cap("F1")]
        );
        assert_eq!(
            expand(find("one frame back / forward"), &m),
            [cap(LEFT), cap(RIGHT)]
        );
        assert_eq!(expand(find("replay speed"), &m), [cap(UP), cap(DOWN)]);
        // (The numpad's Enter is Enter.)
        assert_eq!(expand(find("drive there"), &m), [cap("Enter")]);
        // The car's own control, the start and the run's restart, by default.
        let m = KeyMap::default();
        assert_eq!(
            expand(
                find("car's own control"),
                &m
            ),
            [cap("X"), Item::Or, cap("J")]
        );
        assert_eq!(
            expand(find("start a timed run"), &m),
            [cap("Y")]
        );
        let c = crate::keymap::cmd_name();
        assert_eq!(
            expand(
                find("restart the timed run"),
                &m
            ),
            [cap(&format!("{c}+Y"))]
        );
    }
}
