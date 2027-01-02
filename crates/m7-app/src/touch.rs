//! Touch controls (pure, no Bevy systems): where the controls sit on the screen, which
//! finger holds which control, and what the fingers ask of the car this frame.
//!
//! Positions are logical points (on the iPad 1 pt = 2 px), origin top-left, y down.
//! Steering goes through the finger's law (the stick's, and past the limit at its end) and the pedals through the analogue pedal path
//! (`shaping`), the finger's travel as a stick's and a
//! trigger's; its throttle is even.

use crate::controls::shaping::RawInput;
use crate::hud::HudRoot;
use bevy::math::{Rect, Vec2};

/// Finger travel from the touch-down point for full lock [pt]. Basis: the owner's test on
/// the iPad Air 11-inch (2026-12-16): the first estimate, 110 pt, steered too sharply;
/// 220 pt, about 42 mm each way, felt right. (The mm figures here take the iPad Air
/// 11-inch at Apple's published 264 pixels per inch, 2 pixels per point: 132 pt per inch.)
pub const STEER_FULL_PT: f32 = 220.0;
/// The same on a low screen (`TouchLayout::low`) [pt], where the thumb steers while its hand holds
/// the phone at the end. Estimate, from the hand: such a thumb lands some 25 mm from the glass's
/// edge (150 pt at the 153 points an inch of an 852 x 393 pt phone), and its pad, about 10 mm
/// wide, is whole on the glass down to 5 mm from that edge (30 pt). Between the two are 120 pt, 20 mm.
pub const LOW_STEER_FULL_PT: f32 = 120.0;
/// Pedal width [pt]. Estimate: a thumb pad with room to slide, about 18.5 mm.
pub const PEDAL_W: f32 = 96.0;
/// Pedal height, the whole travel 0..1 [pt]. Estimate: a thumb's reach up the right edge
/// without the hand moving, about 48 mm.
pub const PEDAL_H: f32 = 250.0;
/// Gap between neighbouring controls [pt]. Estimate: enough that a thumb on one does not
/// land on the next.
pub const PEDAL_GAP: f32 = 12.0;
/// Distance of the pedals from the screen edge (inside the safe area) [pt]. Estimate.
pub const EDGE: f32 = 16.0;
/// Height of the shift up / down buttons [pt]. Estimate.
pub const SHIFT_H: f32 = 72.0;
/// Height of the handbrake bar [pt]. Estimate.
pub const HANDBRAKE_H: f32 = 56.0;
/// Width and height of the handbrake beside the brake (`TouchLayout::low`) [pt]. Estimates: as
/// wide as a shift button is high, about 12 mm on a phone of some 153 points an inch, and taller
/// than one, to be found without looking.
pub const LOW_HANDBRAKE: Vec2 = Vec2::new(72.0, 100.0);
/// Side of a corner button (menu, help, camera, reset, pause) [pt]. Estimate, above the
/// 44 pt minimum.
pub const CORNER_BTN: f32 = 56.0;
/// Gap between corner buttons [pt]. Estimate.
pub const CORNER_GAP: f32 = 8.0;
/// Distance of the corner buttons from the safe-area edges [pt]. Estimate.
pub const CORNER_MARGIN: f32 = 12.0;
/// Smallest touch target [pt]: Apple's Human Interface Guidelines, 44 x 44 pt.
pub const MIN_TARGET: f32 = 44.0;

/// Safe-area insets [pt]: the screen strips the system keeps for itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// The insets of an iPad without a home button in landscape, used off the device
/// (`--touch`); the device reads its own. Basis: the status bar is hidden
/// (`UIStatusBarHidden` in `scripts/package-ios.sh`), so 0 at the top; 20 pt at the bottom
/// for the home indicator (estimate, the figure such iPads report in landscape).
pub const IPAD_LANDSCAPE_INSETS: Insets = Insets {
    top: 0.0,
    bottom: 20.0,
    left: 0.0,
    right: 0.0,
};

/// The corner buttons, and the ROOF button (`TouchLayout::roof`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Menu,
    Help,
    Camera,
    Reset,
    Pause,
    /// The car's own control: the roof, the 4x4 lever (only on a car that has one,
    /// `cars::has_own_control`).
    Roof,
}

/// What a finger can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Steer,
    Throttle,
    Brake,
    ShiftUp,
    ShiftDown,
    Handbrake,
    Button(Button),
}

/// Where the controls are on a screen of this size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchLayout {
    pub screen: Vec2,
    /// The screen is too low (a phone's) for the handbrake over the shift buttons and the
    /// pedals: it stands beside the brake, and of the corner buttons the menu's alone is left,
    /// which has the others (`touch_menu::quick_items`).
    pub low: bool,
    pub steer: Rect,
    pub throttle: Rect,
    pub brake: Rect,
    pub shift_up: Rect,
    pub shift_down: Rect,
    pub handbrake: Rect,
    /// The corner buttons.
    pub buttons: [(Button, Rect); 5],
    /// The ROOF button, on a car with its own control (`cars::has_own_control`; labelled
    /// by `cars::own_control_label`): left of the brake, level with its top; none on a low
    /// screen, where the menu has it. Not one of the corner clusters (the HUD's top bar is
    /// fitted between those).
    pub roof: Option<Rect>,
}

/// The controls on a screen of `screen` points with these safe-area insets: pedals at the
/// bottom right (throttle outboard), the shift buttons over them (up over the throttle),
/// steering on the open left half below the corner buttons. Where the rest goes depends on the
/// room below the corner buttons alone:
///
/// - Room for the handbrake over the shift buttons (from 518 pt of height with an iPad's
///   insets): menu and help top left, camera, reset and pause top right. With `roof` (a car with
///   its own control) the ROOF button, a corner button's size, `PEDAL_GAP` left of the brake and
///   level with its top: in reach of the right thumb, and clear of the column's help labels
///   (beside the handbrake and the shift buttons) and of the HUD's centre panel (tested,
///   `hud_clear_of_touch_controls`).
/// - Less (`low`): the menu's button alone at the top left (the menu has the others and ROOF),
///   so the shift buttons reach up to the top edge; the handbrake beside the brake, level with its
///   foot; the pedals as tall as the room, at most `PEDAL_H`.
pub fn layout(screen: Vec2, insets: Insets, roof: bool) -> TouchLayout {
    let (w, h) = (screen.x, screen.y);
    let right = w - insets.right - EDGE;
    let bottom = h - insets.bottom - EDGE;
    let top = insets.top + CORNER_MARGIN;
    let room = bottom - (top + CORNER_BTN + PEDAL_GAP);
    let low = room < PEDAL_H + SHIFT_H + HANDBRAKE_H + 2.0 * PEDAL_GAP;
    let pedal_h = if low {
        (bottom - top - SHIFT_H - PEDAL_GAP).min(PEDAL_H)
    } else {
        PEDAL_H
    };
    let throttle = Rect::new(right - PEDAL_W, bottom - pedal_h, right, bottom);
    let brake_right = throttle.min.x - PEDAL_GAP;
    let brake = Rect::new(brake_right - PEDAL_W, bottom - pedal_h, brake_right, bottom);
    let shift_bottom = throttle.min.y - PEDAL_GAP;
    let shift =
        |over: Rect| Rect::new(over.min.x, shift_bottom - SHIFT_H, over.max.x, shift_bottom);
    let (shift_up, shift_down) = (shift(throttle), shift(brake));

    let left = insets.left + CORNER_MARGIN;
    // (On a low screen there is the menu's button alone, and the rest are in the menu.)
    let side = if low { MIN_TARGET } else { CORNER_BTN };
    let btn = |x: f32| Rect::new(x, top, x + side, top + side);
    let step = side + CORNER_GAP;
    let right_end = w - insets.right - CORNER_MARGIN;
    let other = |x: f32| if low { Rect::default() } else { btn(x) };
    let from_right = |n: f32| other(right_end - side - n * step);
    let buttons = [
        (Button::Menu, btn(left)),
        (Button::Help, other(left + step)),
        (Button::Camera, from_right(2.0)),
        (Button::Reset, from_right(1.0)),
        (Button::Pause, from_right(0.0)),
    ];
    let beside = brake.min.x - PEDAL_GAP;
    let (handbrake, roof_rect) = if low {
        let size = LOW_HANDBRAKE.min(Vec2::new(LOW_HANDBRAKE.x, pedal_h));
        (
            Rect::new(beside - size.x, bottom - size.y, beside, bottom),
            Rect::default(),
        )
    } else {
        let hb_bottom = shift_up.min.y - PEDAL_GAP;
        (
            Rect::new(
                brake.min.x,
                hb_bottom - HANDBRAKE_H,
                throttle.max.x,
                hb_bottom,
            ),
            Rect::new(
                beside - CORNER_BTN,
                brake.min.y,
                beside,
                brake.min.y + CORNER_BTN,
            ),
        )
    };
    let steer = Rect::new(
        insets.left,
        top + side + CORNER_GAP,
        // (On a narrow low screen the handbrake reaches into the left half.)
        if low {
            (w / 2.0).min(handbrake.min.x - PEDAL_GAP)
        } else {
            w / 2.0
        },
        h - insets.bottom,
    );
    TouchLayout {
        screen,
        low,
        steer,
        throttle,
        brake,
        shift_up,
        shift_down,
        handbrake,
        buttons,
        roof: (roof && !low).then_some(roof_rect),
    }
}

impl TouchLayout {
    /// The finger's travel from where it landed to full lock [pt].
    pub fn steer_full(&self) -> f32 {
        if self.low {
            LOW_STEER_FULL_PT
        } else {
            STEER_FULL_PT
        }
    }

    /// The left edge of the right hand's controls, ROOF left out [pt].
    pub fn controls_left(&self) -> f32 {
        self.handbrake.min.x
    }

    /// Where control `c` is (for a corner button not in the layout, an empty rect).
    pub fn rect(&self, c: Control) -> Rect {
        match c {
            Control::Steer => self.steer,
            Control::Throttle => self.throttle,
            Control::Brake => self.brake,
            Control::ShiftUp => self.shift_up,
            Control::ShiftDown => self.shift_down,
            Control::Handbrake => self.handbrake,
            Control::Button(b) => self
                .all_buttons()
                .find(|(k, _)| *k == b)
                .map_or(Rect::default(), |(_, r)| r),
        }
    }

    /// The corner buttons and, when it shows, the ROOF button.
    pub fn all_buttons(&self) -> impl Iterator<Item = (Button, Rect)> + '_ {
        self.buttons
            .iter()
            .copied()
            .filter(|(_, r)| !r.is_empty())
            .chain(self.roof.map(|r| (Button::Roof, r)))
    }

    /// The control under `p`: the buttons first, then the pedal column, then steering.
    pub fn hit(&self, p: Vec2) -> Option<Control> {
        if let Some((b, _)) = self.all_buttons().find(|(_, r)| r.contains(p)) {
            return Some(Control::Button(b));
        }
        [
            (self.throttle, Control::Throttle),
            (self.brake, Control::Brake),
            (self.shift_up, Control::ShiftUp),
            (self.shift_down, Control::ShiftDown),
            (self.handbrake, Control::Handbrake),
            (self.steer, Control::Steer),
        ]
        .into_iter()
        .find(|(r, _)| r.contains(p))
        .map(|(_, c)| c)
    }
}

/// A touch event's phase (Bevy's `Canceled` is passed in as `End`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Start,
    Move,
    End,
}

/// What touches may do: drive, press only the corner buttons (paused), or nothing (a menu
/// or the help picture is open and takes the touches).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gate {
    #[default]
    Drive,
    ButtonsOnly,
    Off,
}

pub fn gate(menu_open: bool, help: bool, paused: bool) -> Gate {
    if menu_open || help {
        Gate::Off
    } else if paused {
        Gate::ButtonsOnly
    } else {
        Gate::Drive
    }
}

/// Whether a touch may take `c` under the gate. While paused, the corner buttons and ROOF,
/// but not RESET: the live car stays as it stopped, so a reset is not queued then
/// (`input::act`) and the button would do nothing.
pub fn allowed(c: Control, g: Gate) -> bool {
    match g {
        Gate::Drive => true,
        Gate::ButtonsOnly => matches!(c, Control::Button(b) if b != Button::Reset),
        Gate::Off => false,
    }
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    /// The control taken at touch-down, kept until the finger lifts (`None`: landed on
    /// nothing, or its control was taken away by a stricter gate).
    control: Option<Control>,
    down: Vec2,
    at: Vec2,
}

/// The fingers on the screen, in touch-down order, and the taps not yet reported.
#[derive(Clone, Debug, Default)]
pub struct TouchControls {
    fingers: Vec<Finger>,
    taps: TouchFrame,
}

impl TouchControls {
    /// Button `b` tapped: on the screen, or in the menu, which has most of them on a phone.
    pub fn tap(&mut self, b: Button) {
        match b {
            Button::Menu => self.taps.menu = true,
            Button::Help => self.taps.help = true,
            Button::Camera => self.taps.camera = true,
            Button::Reset => self.taps.reset = true,
            Button::Pause => self.taps.pause = true,
            Button::Roof => self.taps.own_control = true,
        }
    }

    /// One touch event. A finger takes the control under its touch-down point (if `gate`
    /// allows it) and keeps it wherever it slides until it lifts.
    pub fn event(&mut self, id: u64, phase: Phase, pos: Vec2, layout: &TouchLayout, gate: Gate) {
        match phase {
            Phase::Start => {
                // (A repeated id means its end was lost: the new touch replaces it.)
                self.fingers.retain(|f| f.id != id);
                let control = layout.hit(pos).filter(|c| allowed(*c, gate));
                match control {
                    Some(Control::ShiftUp) => self.taps.shift_up = true,
                    Some(Control::ShiftDown) => self.taps.shift_down = true,
                    Some(Control::Button(b)) => self.tap(b),
                    _ => {}
                }
                self.fingers.push(Finger {
                    id,
                    control,
                    down: pos,
                    at: pos,
                });
            }
            Phase::Move => {
                if let Some(f) = self.fingers.iter_mut().find(|f| f.id == id) {
                    f.at = pos;
                }
            }
            Phase::End => self.fingers.retain(|f| f.id != id),
        }
    }

    /// A new gate: fingers holding a control it forbids let go of it, and take nothing new
    /// until they lift.
    pub fn set_gate(&mut self, gate: Gate) {
        for f in &mut self.fingers {
            if f.control.is_some_and(|c| !allowed(c, gate)) {
                f.control = None;
            }
        }
    }

    /// Every finger lets go (focus lost, app to the background).
    pub fn clear(&mut self) {
        self.fingers.clear();
        self.taps = TouchFrame::default();
    }

    pub fn held(&self, c: Control) -> bool {
        self.fingers.iter().any(|f| f.control == Some(c))
    }

    /// The newest finger holding `c`.
    fn newest(&self, c: Control) -> Option<&Finger> {
        self.fingers.iter().rev().find(|f| f.control == Some(c))
    }

    /// What the fingers ask for now, measured on `layout` (the current one, so a held
    /// pedal follows a resized screen); the taps are reported once and cleared.
    pub fn frame(&mut self, layout: &TouchLayout) -> TouchFrame {
        let travel = |f: &Finger, r: Rect| ((r.max.y - f.at.y) / r.height()).clamp(0.0, 1.0) as f64;
        let steer_f = self.newest(Control::Steer);
        TouchFrame {
            steer: steer_f
                .map(|f| ((f.at.x - f.down.x) / layout.steer_full()).clamp(-1.0, 1.0) as f64),
            steer_points: steer_f.map(|f| (f.down, f.at)),
            throttle: self
                .newest(Control::Throttle)
                .map(|f| travel(f, layout.throttle)),
            brake: self.newest(Control::Brake).map(|f| travel(f, layout.brake)),
            handbrake: self.held(Control::Handbrake),
            ..std::mem::take(&mut self.taps)
        }
    }
}

/// What touch asks of the car this frame. Continuous values are `None` while no finger
/// holds the control; the bools other than `handbrake` and `enabled` are one-frame taps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchFrame {
    /// The touch layer is on (iOS or `--touch`), set by `track_touches`.
    pub enabled: bool,
    /// −1 (left) .. 1 (right).
    pub steer: Option<f64>,
    /// The steering finger's touch-down point and where it is now.
    pub steer_points: Option<(Vec2, Vec2)>,
    /// Pedal travel 0..1.
    pub throttle: Option<f64>,
    pub brake: Option<f64>,
    pub handbrake: bool,
    pub shift_up: bool,
    pub shift_down: bool,
    pub menu: bool,
    pub help: bool,
    pub camera: bool,
    pub reset: bool,
    pub pause: bool,
    /// The ROOF button: the car's own control (`input::car_control`).
    pub own_control: bool,
}

/// Merges touch into the raw input as the keyboard and pad blocks left it: steering as a
/// stick, only while a finger steers and no steering key is held;
/// the pedals as a pair of analogue triggers, as the pad block takes them: while a
/// finger holds either pedal and no pedal key is held, both are written, so a lone pedal
/// finger sets the other pedal to 0. Returns true when touch steered.
pub fn apply_to_raw(f: &TouchFrame, r: &mut RawInput, keys_steer: bool, keys_pedals: bool) -> bool {
    let mut steered = false;
    if let (Some(s), false) = (f.steer, keys_steer) {
        r.steer = s;
        r.analog_steer = true;
        r.finger = true;
        r.direct_steer = false;
        steered = true;
    }
    if (f.throttle.is_some() || f.brake.is_some()) && !keys_pedals {
        r.throttle = f.throttle.unwrap_or(0.0);
        r.brake = f.brake.unwrap_or(0.0);
        r.analog_pedals = true;
        r.direct_pedals = false;
    }
    if f.handbrake {
        r.handbrake = 1.0;
    }
    steered
}

/// Whether the overlay shows next frame: a touch shows it, other input (a key, a button,
/// a stick) hides it, nothing leaves it as it is.
pub fn next_visible(visible: bool, touched: bool, other_input: bool) -> bool {
    if touched {
        true
    } else if other_input {
        false
    } else {
        visible
    }
}

/// Safe-area insets from the safe rect `inner` inside the screen rect `outer`, both in
/// physical pixels, at `scale` pixels per point. (winit 0.30.13 reports the iOS safe area
/// as the window's inner rect and the screen as its outer rect,
/// `platform_impl/ios/window.rs` 158-193.)
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub fn insets_between(inner: Rect, outer: Rect, scale: f32) -> Insets {
    Insets {
        top: (inner.min.y - outer.min.y).max(0.0) / scale,
        bottom: (outer.max.y - inner.max.y).max(0.0) / scale,
        left: (inner.min.x - outer.min.x).max(0.0) / scale,
        right: (outer.max.x - inner.max.x).max(0.0) / scale,
    }
}

/// Which of winit's rects Bevy's window is: the whole screen (outer rect), the safe area
/// (inner rect), or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub enum WindowFrame {
    Screen,
    Safe,
    Unknown,
}

/// The insets to lay the controls out with, in the frame the window, the drawing and the
/// touches share. `window` is Bevy's window [pt]; `inner` (safe area) and `outer` (screen)
/// are winit's rects [px] at `scale` px per pt.
///
/// - The window is the screen (what winit 0.30.13's source gives, see `touch_view::
///   read_insets`): the insets as measured, subtracted once by `layout`.
/// - The window is already the safe area: no insets, or `layout` would subtract them a
///   second time.
/// - Neither (a size within 1 pt of neither rect): the measured insets, flagged.
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub fn layout_insets(window: Vec2, inner: Rect, outer: Rect, scale: f32) -> (Insets, WindowFrame) {
    // (1 pt: the rects are whole pixels, the window's logical size may round.)
    let near = |r: Rect| (r.size() / scale - window).abs().max_element() < 1.0;
    if near(outer) {
        (insets_between(inner, outer, scale), WindowFrame::Screen)
    } else if near(inner) {
        (Insets::default(), WindowFrame::Safe)
    } else {
        (insets_between(inner, outer, scale), WindowFrame::Unknown)
    }
}

/// The window height the HUD was laid out for [px]: the default 1600 x 900 window
/// (`main.rs`, `--size`).
pub const HUD_BASE_H: f32 = 900.0;

/// The HUD's scale: 1 on the PC; on the touch layer the screen height over the height the
/// HUD was laid out for, held to 0.6..1.5 (estimate: below that the 11 px labels blur,
/// above it the panels crowd the controls).
pub fn hud_scale(touch: bool, height_pt: f32) -> f32 {
    if touch {
        (height_pt / HUD_BASE_H).clamp(0.6, 1.5)
    } else {
        1.0
    }
}

/// The HUD panels' sizes [UI px, before the scale], measured on a 1600 x 900 PC screenshot
/// of the roadster (`--size 1600x900 --screenshot`): the dial panel 390 x 200 (two 180 px
/// dials, 10 px padding and gap: as `hud.rs` builds it), the centre panel 240 x 148; for
/// the top bar the width of the status line's text, 745, and its two text lines, 40 (text
/// measured 8..43 px down the screen, rounded up to the 14 px lines' boxes: estimate). The
/// status line's width is the roadster's in keyboard mode; another car or input changes it
/// a little (estimate). (The clock and inclinometer panel is hidden on the touch layer: no entry.)
pub const HUD_NOMINAL: [(HudRoot, Vec2); 3] = [
    (HudRoot::Dials, Vec2::new(390.0, 200.0)),
    (HudRoot::Centre, Vec2::new(240.0, 148.0)),
    (HudRoot::TopBar, Vec2::new(745.0, 40.0)),
];

/// The PC HUD's distance of the bottom panels from the window edges [UI px] (`hud.rs`).
const HUD_EDGE: f32 = 16.0;
/// The PC top bar's distance from the top of the window [UI px] (`hud.rs`).
const HUD_TOP: f32 = 8.0;

/// Where the HUD's root nodes go on the touch layer [UI px, i.e. pt / scale], each from
/// the screen edge its pair names. The clock and inclinometer panel has no place: the touch layer
/// hides it (the owner's choice; the pedal column has the bottom right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudPlace {
    /// Dial panel: left, bottom of the panel at its full size.
    pub dials: (f32, f32),
    /// The dial panel's size as a share of the full one, about its middle.
    pub dials_scale: f32,
    /// Centre panel: left, its bottom the dials' (`None`: no room for it, it is left out).
    pub centre_left: Option<f32>,
    /// Whether the top bar has its lines of text (status, frame rate).
    pub lines: bool,
    /// Top bar: left, right, top.
    pub top_bar: (f32, f32, f32),
}

/// Width of the dial panel on a low screen [pt]: dials of 62 pt, as the layout was drawn and
/// chosen.
pub const LOW_DIALS_W: f32 = 134.0;
/// How far the small dial panel reaches under the pedals' foot [pt] (as drawn).
const LOW_DIALS_UNDER: f32 = 6.0;

/// A root's size [UI px] (`HUD_NOMINAL`).
fn nominal(r: HudRoot) -> Vec2 {
    HUD_NOMINAL
        .iter()
        .find(|n| n.0 == r)
        .map_or(Vec2::ZERO, |n| n.1)
}

/// The HUD on the touch layer: the dials bottom left at the PC's 16 px inside the safe
/// area; the centre panel centred in the free span between the dials and the right hand's
/// controls, left out where the span is narrower than the panel; the top bar narrowed to the
/// gap between the two corner clusters. (The clock and
/// inclinometer panel is hidden on the touch layer, `touch_view::fit_hud`.)
///
/// On a low screen the dials show over a replay alone (`touch_view::fit_hud`), small and in the
/// middle; there is no centre panel (the thumbs are on what it shows) and no line of text. What
/// is said while driving is in `top_strip`; the top bar, under the menu's button and left of the
/// pedals, has the tags of a replay or a pause and the toasts over them.
///
/// It fits (tested, `hud_fits_other_touch_screens`) on a landscape screen from 320 pt
/// of height, the lowest phone's, up, and with the status line on one line, where there is one, at least 344 + 745 x
/// height / 900 pt wide: 868 x 632, 960 x 744, 1023 x 820. Narrower, the status line wraps and
/// the top bar grows downwards. Every iPad's full screen in landscape is above both; a
/// split-view or Stage Manager window may not be.
pub fn hud_place(screen: Vec2, insets: Insets, l: &TouchLayout, scale: f32) -> HudPlace {
    let k = scale;
    let d = nominal(HudRoot::Dials);
    if l.low {
        let half = LOW_DIALS_W / 2.0;
        let mid = (screen.x / 2.0).min(l.handbrake.min.x - PEDAL_GAP - half);
        let dials_scale = LOW_DIALS_W / (d.x * k);
        let bottom = screen.y - l.brake.max.y - LOW_DIALS_UNDER;
        return HudPlace {
            dials: (
                mid / k - d.x / 2.0,
                bottom / k - d.y * (1.0 - dials_scale) / 2.0,
            ),
            dials_scale,
            centre_left: None,
            lines: false,
            top_bar: (
                (insets.left + EDGE) / k,
                (screen.x - l.brake.min.x + PEDAL_GAP) / k,
                (l.buttons[0].1.max.y + RUN_GAP) / k,
            ),
        };
    }
    let dials = (HUD_EDGE + insets.left / k, HUD_EDGE + insets.bottom / k);
    // The free span between the dials' right edge and the right hand's controls [pt].
    let dials_right = (dials.0 + d.x) * k;
    let centre = nominal(HudRoot::Centre);
    let mid = (dials_right + l.controls_left()) / 2.0;
    let centre_left =
        (l.controls_left() - dials_right >= centre.x * k).then(|| mid / k - centre.x / 2.0);
    // The corner clusters: the buttons left and right of the middle [pt].
    let half = screen.x / 2.0;
    let left_end = l
        .buttons
        .iter()
        .filter(|b| b.1.center().x < half)
        .map(|b| b.1.max.x)
        .fold(insets.left, f32::max);
    let right_start = l
        .buttons
        .iter()
        .filter(|b| b.1.center().x >= half)
        .map(|b| b.1.min.x)
        .fold(screen.x - insets.right, f32::min);
    HudPlace {
        dials,
        dials_scale: 1.0,
        centre_left,
        lines: true,
        top_bar: (
            (left_end + CORNER_GAP) / k,
            (screen.x - right_start + CORNER_GAP) / k,
            HUD_TOP + insets.top / k,
        ),
    }
}

/// Height of the replay bar [pt]: the plan's figure (decided), room for 48 pt buttons
/// (above Apple's 44 pt minimum) with 8 pt above and below.
pub const REPLAY_BAR_H: f32 = 64.0;

/// The replay bar on the touch layer: along the bottom of the safe area, `EDGE` in from its
/// left and bottom edges as the pedals are from theirs, up to the pedal column (the brake's
/// left edge, which the shift-down button and the handbrake share) less `PEDAL_GAP`. On a low
/// screen, up to the gas pedal's right edge: what is left of a phone's width
/// is too narrow for the bar, and the driving controls are hidden while it shows (`allowed`).
pub fn replay_bar(l: &TouchLayout, insets: Insets) -> Rect {
    let bottom = l.screen.y - insets.bottom - EDGE;
    Rect::new(
        insets.left + EDGE,
        bottom - REPLAY_BAR_H,
        if l.low {
            l.throttle.max.x
        } else {
            l.brake.min.x - PEDAL_GAP
        },
        bottom,
    )
}

/// The replayed-input panel (`telemetry::inputs_overlay`) [pt]: measured 233 x 87 on a
/// 1180 x 820 `--touch --rewind` picture (a 64 pt wheel and four text rows in 8 pt
/// margins), rounded up for the fifth ("handbrake") row it adds while the handbrake is
/// pulled and for a wider wheel figure (estimate).
pub const REPLAY_INPUTS: Vec2 = Vec2::new(240.0, 100.0);

/// The HUD while replaying on the touch layer: as `hud_place`, with the dial and centre
/// panels lifted to `PEDAL_GAP` above the replay bar. Also the replayed-input panel's place:
/// its left edge and its distance from the bottom of the screen [pt], `PEDAL_GAP` above the
/// dials, flush with their left edge. On a low screen there is no height for that, and the
/// driving controls are hidden: the panel stands on the dials' bottom line at the bar's right
/// end.
pub fn hud_place_replay(
    screen: Vec2,
    insets: Insets,
    l: &TouchLayout,
    scale: f32,
) -> (HudPlace, (f32, f32)) {
    let k = scale;
    let mut p = hud_place(screen, insets, l, k);
    let bar = replay_bar(l, insets);
    let lifted = screen.y - bar.min.y + PEDAL_GAP;
    let d = nominal(HudRoot::Dials);
    p.dials.1 = lifted / k - d.y * (1.0 - p.dials_scale) / 2.0;
    let inputs = if l.low {
        (bar.max.x - REPLAY_INPUTS.x, lifted)
    } else {
        (p.dials.0 * k, lifted + d.y * k + PEDAL_GAP)
    };
    (p, inputs)
}

/// The dials' and the centre panel's rects at `p`, on a screen `height` points high [pt].
#[cfg(test)]
fn panels_at(p: &HudPlace, height: f32, scale: f32) -> (Rect, Option<Rect>) {
    let rect = |r: HudRoot, left: f32| {
        let size = nominal(r) * scale;
        let bottom = height - p.dials.1 * scale;
        Rect::new(left * scale, bottom - size.y, left * scale + size.x, bottom)
    };
    let full = rect(HudRoot::Dials, p.dials.0);
    (
        Rect::from_center_size(full.center(), full.size() * p.dials_scale),
        p.centre_left.map(|x| rect(HudRoot::Centre, x)),
    )
}

/// The dials' and the centre panel's rects on the touch layer while driving [pt] (`hud_place`).
#[cfg(test)]
pub fn hud_panels(l: &TouchLayout, insets: Insets, scale: f32) -> (Rect, Option<Rect>) {
    panels_at(&hud_place(l.screen, insets, l, scale), l.screen.y, scale)
}

/// On a low screen the strip along the top, between the menu's button and the shift buttons
/// [pt]: what a run, a toast and the car's figures say while driving, over the road ahead.
pub fn top_strip(l: &TouchLayout) -> Rect {
    let menu = l.buttons[0].1;
    Rect::new(
        menu.max.x + CORNER_GAP,
        menu.min.y,
        l.shift_down.min.x - PEDAL_GAP,
        menu.max.y,
    )
}

/// On a low screen the button that starts a run, shown while the car stands in a start box
/// (`run_hud::StartButton`) [pt]: in the handbrake's column, over it by the controls' gap, up to
/// the top of the pedals. No control is under it, and the right thumb reaches it from the brake.
pub fn start_button(l: &TouchLayout) -> Rect {
    let bar = l.handbrake;
    Rect::new(bar.min.x, l.brake.min.y, bar.max.x, bar.min.y - PEDAL_GAP)
}

/// The part of a low screen that stays clear while driving, as a share of its height from the top:
/// under it, left of the handbrake, are the car and the road ahead. Basis: pictures of every
/// camera on the lot and the real roads; the road reached highest, to 30 % from the top, on the
/// loop's climb.
#[cfg(test)]
pub const CLEAR_FROM: f32 = 0.22;

/// The room a run's summary or finish card has on a low screen, read at rest [pt]: from the
/// menu's button down to the pedals' foot, left of the handbrake.
pub fn card_room(l: &TouchLayout, insets: Insets) -> Rect {
    Rect::new(
        insets.left + EDGE + ARROW_ROOM,
        l.buttons[0].1.max.y + RUN_GAP,
        l.controls_left() - CORNER_GAP,
        l.brake.max.y,
    )
}

/// What an arrow to a start takes at an end of the strip [pt]: its 18 and a little air.
pub const ARROW_ROOM: f32 = 22.0;

/// The gap between the parts of a timed run's HUD and what is above and under them [pt]: the
/// run HUD's own between its parts.
const RUN_GAP: f32 = 6.0;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::controls::shaping::RawInput;
    use bevy::math::Vec2;

    const IPAD: Vec2 = Vec2::new(1180.0, 820.0);
    const WIDE: Vec2 = Vec2::new(1280.0, 720.0); // 16:9
    /// Half lock to the right of a finger put down at x = 300.
    const HALF_RIGHT: f32 = 300.0 + STEER_FULL_PT / 2.0;

    /// Insets in the order top, bottom, left, right.
    const fn insets(top: f32, bottom: f32, left: f32, right: f32) -> Insets {
        Insets {
            top,
            bottom,
            left,
            right,
        }
    }

    /// Phones in landscape [pt]. Sizes: Apple's published screens. Insets of the first two
    /// and the fourth: published measurements of the safe areas (0, 21, 59, 59, and with a later
    /// system 20 at the top too). The third, the first screen with that 20: put together from the
    /// two (estimate). The fifth, a phone without a notch: no insets while the status bar is
    /// hidden (estimate). Then the first two screens with the notch's strip on one side only,
    /// either way round. The last two, the lowest phone with a notch: published measurements, and
    /// with the later system's 20 (estimate).
    pub(crate) const PHONES: [(Vec2, Insets); 9] = [
        (Vec2::new(852.0, 393.0), insets(0.0, 21.0, 59.0, 59.0)),
        (Vec2::new(932.0, 430.0), insets(0.0, 21.0, 59.0, 59.0)),
        (Vec2::new(852.0, 393.0), insets(20.0, 20.0, 59.0, 59.0)),
        (Vec2::new(874.0, 402.0), insets(20.0, 20.0, 62.0, 62.0)),
        (Vec2::new(667.0, 375.0), insets(0.0, 0.0, 0.0, 0.0)),
        (Vec2::new(852.0, 393.0), insets(0.0, 21.0, 59.0, 0.0)),
        (Vec2::new(932.0, 430.0), insets(0.0, 21.0, 0.0, 59.0)),
        (Vec2::new(812.0, 375.0), insets(0.0, 21.0, 50.0, 50.0)),
        (Vec2::new(812.0, 375.0), insets(20.0, 20.0, 50.0, 50.0)),
    ];

    /// Screens the stacked column fits on: the full screens of iPads in landscape (Apple's
    /// published sizes), 16:9 and the narrowest window `hud_place` names, with and without the
    /// home indicator's strip.
    fn stacked_screens() -> Vec<(Vec2, Insets)> {
        [
            IPAD,
            WIDE,
            Vec2::new(1133.0, 744.0),
            Vec2::new(1024.0, 768.0),
            Vec2::new(868.0, 632.0),
        ]
        .into_iter()
        .flat_map(|s| [(s, IPAD_LANDSCAPE_INSETS), (s, Insets::default())])
        .collect()
    }

    /// The iPad's layout with the ROOF button (the city car), so every control is in it.
    fn ipad() -> TouchLayout {
        layout(IPAD, IPAD_LANDSCAPE_INSETS, true)
    }

    /// The point `frac` of the way up a pedal (0 = bottom, 1 = top), at its centre line.
    fn on_pedal(r: bevy::math::Rect, frac: f32) -> Vec2 {
        Vec2::new(r.center().x, r.max.y - frac * r.height())
    }

    fn close(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-6)
    }

    /// The controls a finger can hold, steering left out (it is the open left half).
    fn targets(l: &TouchLayout) -> Vec<Rect> {
        [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake]
            .into_iter()
            .chain(l.all_buttons().map(|b| b.1))
            .collect()
    }

    /// On every screen, phones too: each control inside the safe area, big enough for a
    /// thumb, on no other control, and steering clear of the right hand's.
    #[test]
    fn layout_fits_and_targets_are_big_enough() {
        for ((s, i), roof) in stacked_screens()
            .into_iter()
            .chain(PHONES)
            .flat_map(|si| [(si, false), (si, true)])
        {
            let l = layout(s, i, roof);
            assert_eq!(l.roof.is_some(), roof && !l.low);
            let all = targets(&l);
            for r in &all {
                assert!(
                    r.width() >= MIN_TARGET && r.height() >= MIN_TARGET,
                    "{s}: {r:?}"
                );
                assert!(r.min.x >= i.left && r.max.x <= s.x - i.right, "{s}: {r:?}");
                assert!(r.min.y >= i.top && r.max.y <= s.y - i.bottom, "{s}: {r:?}");
            }
            for (a, ra) in all.iter().enumerate() {
                for rb in &all[a + 1..] {
                    assert!(ra.intersect(*rb).is_empty(), "{s}: {ra:?} overlaps {rb:?}");
                }
            }
            // The driving controls start PEDAL_GAP below the corner buttons, or right of them.
            let corner = l.all_buttons().fold(0.0, |x: f32, b| x.max(b.1.max.x));
            for r in [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake] {
                assert!(
                    r.min.y >= l.buttons[0].1.max.y + PEDAL_GAP
                        || (l.low && r.min.x >= corner + PEDAL_GAP),
                    "{s}: {r:?}"
                );
            }
            // Up over the throttle, down over the brake.
            for (shift, pedal) in [(l.shift_up, l.throttle), (l.shift_down, l.brake)] {
                assert_eq!((shift.min.x, shift.max.x), (pedal.min.x, pedal.max.x));
                assert_eq!(pedal.min.y - shift.max.y, PEDAL_GAP);
                assert_eq!(shift.height(), SHIFT_H);
            }
            // Brake inboard of throttle, as tall.
            assert_eq!(l.throttle.min.x - l.brake.max.x, PEDAL_GAP);
            assert_eq!(l.brake.height(), l.throttle.height());
            assert!(l.throttle.height() <= PEDAL_H);
            // Steering: in the left half, below the corner buttons, off every other control.
            assert!(l.steer.max.x <= s.x / 2.0 + 0.01);
            for r in all {
                assert!(
                    r.intersect(l.steer).is_empty(),
                    "{s}: {r:?} on {:?}",
                    l.steer
                );
            }
        }
    }

    /// Where the column fits under the corner buttons it is stacked over the pedals: to the
    /// point what it is on the iPad Air 11-inch, held by the bottom right corner.
    #[test]
    fn the_stacked_column_stays_as_it_is() {
        let l = ipad();
        let at = |x0, y0, x1, y1| Rect::new(x0, y0, x1, y1);
        assert_eq!(l.throttle, at(1068.0, 534.0, 1164.0, 784.0));
        assert_eq!(l.brake, at(960.0, 534.0, 1056.0, 784.0));
        assert_eq!(l.shift_up, at(1068.0, 450.0, 1164.0, 522.0));
        assert_eq!(l.shift_down, at(960.0, 450.0, 1056.0, 522.0));
        assert_eq!(l.handbrake, at(960.0, 382.0, 1164.0, 438.0));
        assert_eq!(l.roof, Some(at(892.0, 534.0, 948.0, 590.0)));
        assert_eq!(l.steer, at(0.0, 76.0, 590.0, 800.0));
        let corner: Vec<(f32, f32)> = l.buttons.iter().map(|b| (b.1.min.x, b.1.min.y)).collect();
        assert_eq!(
            corner,
            [
                (12.0, 12.0),
                (76.0, 12.0),
                (984.0, 12.0),
                (1048.0, 12.0),
                (1112.0, 12.0)
            ]
        );
        for (s, i) in stacked_screens() {
            let m = layout(s, i, true);
            assert!(!m.low, "{s}");
            let by = s - Vec2::new(0.0, i.bottom) - (IPAD - Vec2::new(0.0, 20.0));
            for (r, was) in [
                (m.throttle, l.throttle),
                (m.brake, l.brake),
                (m.shift_up, l.shift_up),
                (m.shift_down, l.shift_down),
                (m.handbrake, l.handbrake),
                (m.roof.unwrap(), l.roof.unwrap()),
            ] {
                assert_eq!((r.min, r.max), (was.min + by, was.max + by), "{s}");
            }
            assert_eq!(m.steer, Rect::new(0.0, 76.0, s.x / 2.0, s.y - i.bottom));
        }
        // The lowest screen it fits on, with the home indicator's strip, and 1 pt less.
        let h = |h: f32| layout(Vec2::new(1180.0, h), IPAD_LANDSCAPE_INSETS, true);
        assert!(!h(518.0).low);
        assert_eq!(
            h(518.0).handbrake.min.y,
            h(518.0).buttons[0].1.max.y + PEDAL_GAP
        );
        assert!(h(517.0).low);
    }

    /// On a phone: the places the layout was drawn with and chosen for, at 852 x 393 pt; on
    /// every one the handbrake alone beside the brake, and the menu's button alone at the top
    /// left, on a car with a ROOF too.
    #[test]
    fn a_low_screen_has_the_handbrake_beside_the_brake() {
        let at = |x, y, w, h| Rect::new(x, y, x + w, y + h);
        let l = layout(PHONES[0].0, PHONES[0].1, true);
        assert_eq!(l.shift_down, at(573.0, 22.0, 96.0, 72.0));
        assert_eq!(l.shift_up, at(681.0, 22.0, 96.0, 72.0));
        assert_eq!(l.brake, at(573.0, 106.0, 96.0, 250.0));
        assert_eq!(l.throttle, at(681.0, 106.0, 96.0, 250.0));
        assert_eq!(l.handbrake, at(489.0, 256.0, 72.0, 100.0));
        assert!(l
            .all_buttons()
            .eq([(Button::Menu, at(71.0, 12.0, 44.0, 44.0))]));
        assert_eq!(top_strip(&l), at(123.0, 12.0, 438.0, 44.0));
        assert_eq!(start_button(&l), at(489.0, 106.0, 72.0, 138.0));
        let (dials, centre) = hud_panels(&l, PHONES[0].1, 0.6);
        // (Drawn 70 high; the panel's own shape gives 68.7.)
        assert!(
            (dials.min - Vec2::new(343.0, 293.3)).abs().max_element() < 0.1,
            "{dials:?}"
        );
        assert!(
            (dials.max - Vec2::new(477.0, 362.0)).abs().max_element() < 0.1,
            "{dials:?}"
        );
        assert_eq!(centre, None);
        for (s, i) in PHONES {
            let l = layout(s, i, true);
            assert!(l.low, "{s}");
            assert_eq!(l.throttle.max, s - Vec2::new(i.right, i.bottom) - EDGE);
            // As tall as on the iPad, or a little less: 27 pt on the screen with the least room.
            assert!(l.throttle.height() >= PEDAL_H - 27.0, "{s}");
            assert_eq!(
                l.handbrake.max,
                Vec2::new(l.brake.min.x - PEDAL_GAP, l.brake.max.y)
            );
            assert_eq!(l.handbrake.size(), LOW_HANDBRAKE);
            for (_, r) in l.all_buttons() {
                assert_eq!(
                    (r.size(), r.min.y),
                    (Vec2::splat(MIN_TARGET), i.top + CORNER_MARGIN)
                );
            }
            assert_eq!(l, layout(s, i, false));
        }
        // A screen too low even for that: the pedals give, every target stays big enough.
        let l = layout(Vec2::new(568.0, 320.0), Insets::default(), true);
        assert!(l.throttle.height() < PEDAL_H);
        for (a, r) in targets(&l).iter().enumerate() {
            assert!(r.width() >= MIN_TARGET && r.height() >= MIN_TARGET, "{r:?}");
            for o in &targets(&l)[a + 1..] {
                assert!(r.intersect(*o).is_empty(), "{r:?} on {o:?}");
            }
        }
    }

    /// The ROOF button is the car's own control: the city car and the hatchback 4x4 have
    /// it, the roadster not (its place is open road and its rect empty).
    #[test]
    fn the_roof_button_on_cars_with_their_own_control() {
        use crate::cars::{has_own_control, CarKind};
        for k in [CarKind::Piera, CarKind::Camoscio] {
            let l = layout(IPAD, IPAD_LANDSCAPE_INSETS, has_own_control(k));
            assert_eq!(l, ipad(), "{k:?}");
        }
        let with = ipad();
        let without = layout(
            IPAD,
            IPAD_LANDSCAPE_INSETS,
            has_own_control(CarKind::Scheggia),
        );
        let r = with.roof.unwrap();
        assert_eq!(with.hit(r.center()), Some(Control::Button(Button::Roof)));
        assert_eq!(without.hit(r.center()), None);
        assert_eq!(without.rect(Control::Button(Button::Roof)), Rect::default());
        assert_eq!(without.all_buttons().count(), 5);
        // Everything else is where it was.
        assert_eq!(without.brake, with.brake);
        assert_eq!(without.buttons, with.buttons);
        assert_eq!(without.steer, with.steer);
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, r.center(), &without, Gate::Drive);
        assert_eq!(t.frame(&without), TouchFrame::default());
    }

    #[test]
    fn hit_finds_each_control() {
        let l = ipad();
        let mut cases = vec![
            (l.steer, Control::Steer),
            (l.throttle, Control::Throttle),
            (l.brake, Control::Brake),
            (l.shift_up, Control::ShiftUp),
            (l.shift_down, Control::ShiftDown),
            (l.handbrake, Control::Handbrake),
        ];
        cases.extend(l.all_buttons().map(|(b, r)| (r, Control::Button(b))));
        for (r, c) in cases {
            assert_eq!(l.hit(r.center()), Some(c), "{c:?}");
        }
        // The six buttons are the six kinds, once each.
        let kinds: Vec<Button> = l.all_buttons().map(|b| b.0).collect();
        for b in [
            Button::Menu,
            Button::Help,
            Button::Camera,
            Button::Reset,
            Button::Pause,
            Button::Roof,
        ] {
            assert_eq!(kinds.iter().filter(|k| **k == b).count(), 1, "{b:?}");
        }
        // The top-right corner above the pedals is open road: nothing.
        assert_eq!(l.hit(Vec2::new(IPAD.x - 30.0, IPAD.y / 2.0 - 150.0)), None);
    }

    #[test]
    fn rect_is_where_hit_finds_the_control() {
        let l = ipad();
        let mut all = vec![
            Control::Steer,
            Control::Throttle,
            Control::Brake,
            Control::ShiftUp,
            Control::ShiftDown,
            Control::Handbrake,
        ];
        all.extend(l.all_buttons().map(|b| Control::Button(b.0)));
        for c in all {
            assert_eq!(l.hit(l.rect(c).center()), Some(c), "{c:?}");
        }
    }

    #[test]
    fn steer_is_linear_from_touch_down() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        assert!(close(t.frame(&l).steer, 0.0));
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        let f = t.frame(&l);
        assert!(close(f.steer, 0.5), "{f:?}");
        assert_eq!(
            f.steer_points,
            Some((Vec2::new(300.0, 500.0), Vec2::new(HALF_RIGHT, 500.0)))
        );
        t.event(
            1,
            Phase::Move,
            Vec2::new(300.0 - STEER_FULL_PT, 500.0),
            &l,
            Gate::Drive,
        );
        assert!(close(t.frame(&l).steer, -1.0));
    }

    /// The steering track (`STEER_FULL_PT` either way, the full-lock travel) fits inside the
    /// steering area on the full screens of the iPads in landscape (Apple's published
    /// sizes): a thumb put down in the middle of it reaches full lock both ways on it. (On
    /// the smallest window `hud_place` names, 868 x 632, it does not: the
    /// finger may slide past the area, it keeps steering.)
    #[test]
    fn full_lock_fits_in_the_steering_area() {
        for s in [IPAD, Vec2::new(1133.0, 744.0), Vec2::new(1024.0, 768.0)] {
            let l = layout(s, IPAD_LANDSCAPE_INSETS, false);
            let st = l.steer;
            assert_eq!(l.steer_full(), STEER_FULL_PT, "{s}");
            assert!(st.width() >= 2.0 * STEER_FULL_PT, "{s}: {st:?}");
        }
    }

    /// A thumb that holds the phone reaches full lock both ways from where it lands, 150 pt from the
    /// edge of the glass (`LOW_STEER_FULL_PT`), on every phone: to the left with 30 pt of glass to
    /// spare, to the right short of the handbrake.
    #[test]
    fn where_a_thumb_reaches_full_lock_on_a_phone() {
        const LANDS: f32 = 150.0;
        const PAD: f32 = 30.0;
        for (s, i) in PHONES {
            let l = layout(s, i, false);
            let full = l.steer_full();
            assert_eq!(full, LOW_STEER_FULL_PT, "{s}");
            let y = l.handbrake.center().y;
            let down = Vec2::new(LANDS, y);
            assert_eq!(l.hit(down), Some(Control::Steer), "{s}");
            let (left, right) = (LANDS - full, LANDS + full);
            assert!(left >= PAD, "{s}: {left}");
            assert!(right + PAD <= l.controls_left(), "{s}: {right}");
            let mut t = TouchControls::default();
            t.event(1, Phase::Start, down, &l, Gate::Drive);
            for (x, steer) in [(left, -1.0), (LANDS + full / 2.0, 0.5), (right, 1.0)] {
                t.event(1, Phase::Move, Vec2::new(x, y), &l, Gate::Drive);
                let f = t.frame(&l);
                assert!(close(f.steer, steer), "{s}, {x}: {f:?}");
            }
        }
        // The room for the landing: from the travel itself to as much short of the handbrake.
        let room = |(s, i): (Vec2, Insets)| {
            let l = layout(s, i, false);
            (l.steer_full(), l.controls_left() - l.steer_full())
        };
        assert_eq!(room(PHONES[0]), (120.0, 369.0));
        assert_eq!(room(PHONES[4]), (120.0, 243.0));
    }

    /// A thumb that lands far in and slides over the handbrake goes on steering and does not pull it.
    #[test]
    fn a_steering_thumb_over_the_handbrake_steers_on() {
        let l = layout(PHONES[4].0, PHONES[4].1, false);
        let at = l.handbrake.center();
        let down = Vec2::new(l.steer.max.x - 10.0, at.y);
        assert_eq!(l.hit(down), Some(Control::Steer));
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, down, &l, Gate::Drive);
        t.event(1, Phase::Move, at, &l, Gate::Drive);
        let f = t.frame(&l);
        let steer = f64::from((at.x - down.x) / l.steer_full()).min(1.0);
        assert!(steer > 0.0 && close(f.steer, steer), "{f:?}");
        assert!(!f.handbrake);
    }

    #[test]
    fn steer_and_pedal_together() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.75), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        let f = t.frame(&l);
        assert!(close(f.steer, 0.5), "{f:?}");
        assert!(close(f.throttle, 0.75), "{f:?}");
        assert_eq!(f.brake, None);
    }

    #[test]
    fn throttle_and_brake_together() {
        // Heel-and-toe with two thumbs: both pedals held at once reach the raw input.
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, on_pedal(l.throttle, 0.4), &l, Gate::Drive);
        t.event(2, Phase::Start, on_pedal(l.brake, 0.8), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(close(f.throttle, 0.4), "{f:?}");
        assert!(close(f.brake, 0.8), "{f:?}");
        let mut r = RawInput::default();
        assert!(!apply_to_raw(&f, &mut r, false, false));
        assert!(
            (r.throttle - 0.4).abs() < 1e-6 && (r.brake - 0.8).abs() < 1e-6,
            "{r:?}"
        );
        assert!(r.analog_pedals && !r.direct_pedals);
    }

    #[test]
    fn slide_off_pedal_keeps_control() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, on_pedal(l.throttle, 0.5), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(200.0, l.throttle.min.y - 100.0),
            &l,
            Gate::Drive,
        );
        assert!(t.held(Control::Throttle));
        assert!(close(t.frame(&l).throttle, 1.0));
        t.event(
            1,
            Phase::Move,
            Vec2::new(200.0, IPAD.y + 50.0),
            &l,
            Gate::Drive,
        );
        let f = t.frame(&l);
        assert!(close(f.throttle, 0.0), "{f:?}");
        assert_eq!(f.steer, None);
    }

    /// Steering, throttle and handbrake held, then all lifted with `lift`.
    fn hold_three_then(lift: impl Fn(&mut TouchControls, &TouchLayout)) {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.9), &l, Gate::Drive);
        t.event(3, Phase::Start, l.handbrake.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(f.steer.is_some() && f.throttle.is_some() && f.handbrake);
        lift(&mut t, &l);
        let f = t.frame(&l);
        assert_eq!(
            (f.steer, f.throttle, f.brake, f.handbrake),
            (None, None, None, false)
        );
        assert_eq!(f.steer_points, None);
        for c in [Control::Steer, Control::Throttle, Control::Handbrake] {
            assert!(!t.held(c));
        }
    }

    #[test]
    fn release_returns_none() {
        hold_three_then(|t, l| {
            t.event(1, Phase::End, Vec2::new(360.0, 500.0), l, Gate::Drive);
            t.event(2, Phase::End, l.throttle.center(), l, Gate::Drive);
            t.event(3, Phase::End, l.handbrake.center(), l, Gate::Drive);
        });
    }

    #[test]
    fn cancel_releases_like_end() {
        // A touch the system takes away (Control Center, a call) ends as `Canceled`, which
        // `track_touches` passes in as `End`, often at a point away from the control: the
        // control lets go all the same.
        hold_three_then(|t, l| {
            for id in 1..=3 {
                t.event(id, Phase::End, Vec2::ZERO, l, Gate::Drive);
            }
        });
    }

    #[test]
    fn clear_releases_everything() {
        hold_three_then(|t, _| t.clear());
        // Edges queued before a clear are dropped too.
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, l.shift_up.center(), &l, Gate::Drive);
        t.clear();
        assert_eq!(t.frame(&l), TouchFrame::default());
    }

    #[test]
    fn newest_finger_steers() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        t.event(2, Phase::Start, Vec2::new(100.0, 300.0), &l, Gate::Drive);
        // The second counts from its own anchor.
        assert!(close(t.frame(&l).steer, 0.0));
        t.event(
            2,
            Phase::Move,
            Vec2::new(100.0 - STEER_FULL_PT / 4.0, 300.0),
            &l,
            Gate::Drive,
        );
        assert!(close(t.frame(&l).steer, -0.25));
        // It lifts: the first counts again.
        t.event(
            2,
            Phase::End,
            Vec2::new(100.0 - STEER_FULL_PT / 4.0, 300.0),
            &l,
            Gate::Drive,
        );
        assert!(close(t.frame(&l).steer, 0.5));
        // Pedals likewise: the newest finger on the throttle counts.
        t.event(3, Phase::Start, on_pedal(l.throttle, 0.2), &l, Gate::Drive);
        t.event(4, Phase::Start, on_pedal(l.throttle, 0.6), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.6));
        t.event(4, Phase::End, on_pedal(l.throttle, 0.6), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.2));
    }

    #[test]
    fn buttons_fire_once() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, l.shift_up.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(f.shift_up && !f.shift_down);
        assert!(!t.frame(&l).shift_up, "still held, no second shift");
        let menu = l.buttons.iter().find(|b| b.0 == Button::Menu).unwrap().1;
        t.event(2, Phase::Start, menu.center(), &l, Gate::Drive);
        assert!(t.frame(&l).menu);
        assert!(!t.frame(&l).menu);
        t.event(3, Phase::Start, l.handbrake.center(), &l, Gate::Drive);
        for _ in 0..3 {
            assert!(t.frame(&l).handbrake);
        }
        // Each button reports its own edge.
        for (b, r) in l.all_buttons() {
            let mut t = TouchControls::default();
            t.event(9, Phase::Start, r.center(), &l, Gate::Drive);
            let f = t.frame(&l);
            let got = [f.menu, f.help, f.camera, f.reset, f.pause, f.own_control];
            assert_eq!(got.iter().filter(|x| **x).count(), 1, "{b:?}");
            let want = match b {
                Button::Menu => f.menu,
                Button::Help => f.help,
                Button::Camera => f.camera,
                Button::Reset => f.reset,
                Button::Pause => f.pause,
                Button::Roof => f.own_control,
            };
            assert!(want, "{b:?}");
            assert!(!t.frame(&l).own_control, "{b:?}: once");
        }
        // Shift down too.
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, l.shift_down.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert!(f.shift_down && !f.shift_up);
    }

    #[test]
    fn touch_in_gap_takes_nothing() {
        let l = ipad();
        let mut t = TouchControls::default();
        let gap = Vec2::new(l.brake.max.x + PEDAL_GAP / 2.0, l.throttle.center().y);
        assert_eq!(l.hit(gap), None);
        t.event(1, Phase::Start, gap, &l, Gate::Drive);
        t.event(1, Phase::Move, l.throttle.center(), &l, Gate::Drive);
        let f = t.frame(&l);
        assert_eq!((f.throttle, f.brake), (None, None));
        assert!(!t.held(Control::Throttle));
        // Between two corner buttons as well.
        let a = l.buttons[0].1;
        let b = l.buttons[1].1;
        let between = Vec2::new((a.max.x + b.min.x) / 2.0, a.center().y);
        assert_eq!(l.hit(between), None);
        t.event(2, Phase::Start, between, &l, Gate::Drive);
        t.event(2, Phase::Move, b.center(), &l, Gate::Drive);
        assert_eq!(t.frame(&l), TouchFrame::default());
    }

    #[test]
    fn gate_change_drops_held_controls() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, on_pedal(l.throttle, 0.8), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.8));
        t.set_gate(Gate::Off);
        assert_eq!(t.frame(&l).throttle, None);
        t.set_gate(Gate::Drive);
        t.event(1, Phase::Move, on_pedal(l.throttle, 0.9), &l, Gate::Drive);
        assert_eq!(t.frame(&l).throttle, None, "the finger took nothing back");
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.4), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.4), "a new finger works");
        t.event(1, Phase::End, on_pedal(l.throttle, 0.9), &l, Gate::Drive);
        assert!(close(t.frame(&l).throttle, 0.4));
        // ButtonsOnly strips driving controls but keeps a held button.
        let pause = l.buttons.iter().find(|b| b.0 == Button::Pause).unwrap().1;
        t.event(3, Phase::Start, pause.center(), &l, Gate::Drive);
        t.set_gate(Gate::ButtonsOnly);
        assert!(t.held(Control::Button(Button::Pause)));
        assert!(!t.held(Control::Throttle));
    }

    #[test]
    fn buttons_only_gate() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(
            1,
            Phase::Start,
            on_pedal(l.throttle, 0.5),
            &l,
            Gate::ButtonsOnly,
        );
        t.event(
            2,
            Phase::Start,
            Vec2::new(300.0, 500.0),
            &l,
            Gate::ButtonsOnly,
        );
        t.event(3, Phase::Start, l.shift_up.center(), &l, Gate::ButtonsOnly);
        t.event(4, Phase::Start, l.handbrake.center(), &l, Gate::ButtonsOnly);
        let pause = l.buttons.iter().find(|b| b.0 == Button::Pause).unwrap().1;
        t.event(5, Phase::Start, pause.center(), &l, Gate::ButtonsOnly);
        // RESET does nothing while paused (the live car stays as it stopped): refused.
        let reset = l.buttons.iter().find(|b| b.0 == Button::Reset).unwrap().1;
        t.event(7, Phase::Start, reset.center(), &l, Gate::ButtonsOnly);
        assert!(!t.held(Control::Button(Button::Reset)));
        // (The ROOF button is let through while paused, as its key is: the roof works then,
        // the 4x4 lever does not, `input::act`.)
        t.event(
            6,
            Phase::Start,
            l.roof.unwrap().center(),
            &l,
            Gate::ButtonsOnly,
        );
        let f = t.frame(&l);
        assert_eq!(
            f,
            TouchFrame {
                pause: true,
                own_control: true,
                ..Default::default()
            }
        );
        // Off: not even a button.
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, pause.center(), &l, Gate::Off);
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.5), &l, Gate::Off);
        t.event(3, Phase::Start, l.roof.unwrap().center(), &l, Gate::Off);
        assert_eq!(t.frame(&l), TouchFrame::default());
    }

    #[test]
    fn layout_change_keeps_held_fingers() {
        let l = ipad();
        let mut t = TouchControls::default();
        t.event(1, Phase::Start, Vec2::new(300.0, 500.0), &l, Gate::Drive);
        t.event(
            1,
            Phase::Move,
            Vec2::new(HALF_RIGHT, 500.0),
            &l,
            Gate::Drive,
        );
        t.event(2, Phase::Start, on_pedal(l.throttle, 0.5), &l, Gate::Drive);
        let w = layout(WIDE, Insets::default(), false);
        let f = t.frame(&w);
        assert!(close(f.steer, 0.5), "{f:?}");
        // The throttle finger measures its travel on the new throttle rect.
        let y = l.throttle.max.y - 0.5 * l.throttle.height();
        let want = ((w.throttle.max.y - y) / w.throttle.height()).clamp(0.0, 1.0) as f64;
        assert!(close(f.throttle, want), "{f:?} want {want}");
        // New touches hit the new layout.
        t.event(3, Phase::Start, on_pedal(w.brake, 0.25), &w, Gate::Drive);
        assert!(close(t.frame(&w).brake, 0.25));
    }

    #[test]
    fn gate_rules() {
        assert_eq!(gate(true, false, false), Gate::Off);
        assert_eq!(gate(false, true, true), Gate::Off);
        assert_eq!(gate(false, false, true), Gate::ButtonsOnly);
        assert_eq!(gate(false, false, false), Gate::Drive);
    }

    #[test]
    fn apply_to_raw_maps_linearly() {
        let f = TouchFrame {
            steer: Some(0.5),
            throttle: Some(0.6),
            handbrake: true,
            ..Default::default()
        };
        let mut r = RawInput::default();
        assert!(apply_to_raw(&f, &mut r, false, false));
        assert_eq!((r.steer, r.analog_steer, r.finger), (0.5, true, true));
        assert_eq!(
            (r.throttle, r.brake, r.analog_pedals, r.handbrake),
            (0.6, 0.0, true, 1.0)
        );
        assert!(!r.direct_steer && !r.direct_pedals);
    }

    #[test]
    fn keys_win_over_touch() {
        let f = TouchFrame {
            steer: Some(-0.7),
            throttle: Some(0.3),
            brake: Some(0.4),
            ..Default::default()
        };
        // As the key block leaves it: right arrow and throttle key held.
        let keys = RawInput {
            steer: 1.0,
            throttle: 1.0,
            ..Default::default()
        };
        let mut r = keys;
        assert!(!apply_to_raw(&f, &mut r, true, true));
        assert_eq!((r.steer, r.analog_steer), (keys.steer, false));
        assert_eq!(
            (r.throttle, r.brake, r.analog_pedals),
            (keys.throttle, keys.brake, false)
        );
        // Keys on one function only: touch keeps the other.
        let mut r = keys;
        assert!(apply_to_raw(&f, &mut r, false, true));
        assert_eq!((r.steer, r.throttle), (-0.7, 1.0));
        let mut r = keys;
        assert!(!apply_to_raw(&f, &mut r, true, false));
        assert_eq!((r.steer, r.throttle, r.brake), (1.0, 0.3, 0.4));
    }

    #[test]
    fn touch_overrides_pad_only_while_held() {
        // As the pad block leaves it.
        let pad = RawInput {
            steer: 0.3,
            analog_steer: true,
            throttle: 0.2,
            analog_pedals: true,
            ..Default::default()
        };
        let mut r = pad;
        assert!(!apply_to_raw(&TouchFrame::default(), &mut r, false, false));
        assert_eq!(r, pad);
        let mut r = pad;
        let f = TouchFrame {
            steer: Some(-0.4),
            ..Default::default()
        };
        assert!(apply_to_raw(&f, &mut r, false, false));
        let want = RawInput {
            steer: -0.4,
            finger: true,
            ..pad
        };
        assert_eq!(r, want);
        // A pedal finger alone takes both pedals, the stick keeps steering.
        let mut r = pad;
        let f = TouchFrame {
            brake: Some(0.5),
            ..Default::default()
        };
        assert!(!apply_to_raw(&f, &mut r, false, false));
        let want = RawInput {
            throttle: 0.0,
            brake: 0.5,
            ..pad
        };
        assert_eq!(r, want);
    }

    /// The lines the status line takes in the top bar.
    fn status_lines(screen: Vec2, p: &HudPlace, k: f32) -> u32 {
        let need = HUD_NOMINAL
            .iter()
            .find(|n| n.0 == HudRoot::TopBar)
            .unwrap()
            .1
            .x;
        let room = screen.x / k - p.top_bar.0 - p.top_bar.1;
        (need / room).ceil() as u32
    }

    /// What is drawn over the road besides the controls: a HUD panel, or while replaying
    /// the replay bar and the replayed-input panel.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Part {
        Hud(HudRoot),
        ReplayBar,
        ReplayInputs,
    }

    /// The HUD panels' rects in points, as `fit_hud` places them from `hud_place` (or
    /// `hud_place_replay` while replaying) and `HUD_NOMINAL` (the clock and inclinometer panel
    /// is hidden on the touch layer); while replaying, the replay bar and the replayed-input
    /// panel too. The top bar is a 14 px line taller for each line the status line wraps to.
    fn hud_rects(screen: Vec2, insets: Insets, l: &TouchLayout, replay: bool) -> Vec<(Part, Rect)> {
        let k = hud_scale(true, screen.y);
        let (p, inputs) = if replay {
            hud_place_replay(screen, insets, l, k)
        } else {
            (hud_place(screen, insets, l, k), (0.0, 0.0))
        };
        let (w, h) = (screen.x, screen.y);
        let (dials, centre) = panels_at(&p, h, k);
        let lines = status_lines(screen, &p, k) as f32;
        // (Without lines of text the bar has nothing of its own.)
        let t = (p.lines).then(|| nominal(HudRoot::TopBar).y * k + 14.0 * k * (lines - 1.0));
        let mut v = vec![(Part::Hud(HudRoot::Dials), dials)];
        v.extend(t.map(|t| {
            let (left, right, top) = p.top_bar;
            let r = Rect::new(left * k, top * k, w - right * k, top * k + t);
            (Part::Hud(HudRoot::TopBar), r)
        }));
        v.extend(centre.map(|c| (Part::Hud(HudRoot::Centre), c)));
        if replay {
            v.push((Part::ReplayBar, replay_bar(l, insets)));
            let (x, from_bottom) = inputs;
            v.push((
                Part::ReplayInputs,
                Rect::new(
                    x,
                    h - from_bottom - REPLAY_INPUTS.y,
                    x + REPLAY_INPUTS.x,
                    h - from_bottom,
                ),
            ));
        }
        v
    }

    #[test]
    fn hud_scale_is_one_off_touch() {
        assert_eq!(hud_scale(false, 820.0), 1.0);
        assert_eq!(hud_scale(false, 2000.0), 1.0);
        assert!((hud_scale(true, 820.0) - 820.0 / 900.0).abs() < 1e-6);
        // The clamp keeps text legible on a small or a very tall screen.
        assert_eq!(hud_scale(true, 300.0), 0.6);
        assert_eq!(hud_scale(true, 3000.0), 1.5);
    }

    /// The first way the HUD fails to fit on a screen of `s` with insets `i`: a panel out of
    /// the safe area, on another panel or under a control other than steering, or a top bar
    /// too narrow for the status line on one line, where it has one. While replaying, the replay bar and the replayed-input panel are held to the
    /// same; on a phone against the buttons that show then. With `roof`, the ROOF button is one
    /// of the controls. `None`: it fits.
    fn hud_fault(s: Vec2, i: Insets, replay: bool, roof: bool) -> Option<String> {
        let l = layout(s, i, roof);
        let hud = hud_rects(s, i, &l, replay);
        let controls: Vec<Rect> = if replay && l.low {
            l.all_buttons().map(|b| b.1).collect()
        } else {
            targets(&l)
        };
        for (a, (ra_k, ra)) in hud.iter().enumerate() {
            if ra.min.x < i.left
                || ra.max.x > s.x - i.right
                || ra.min.y < i.top
                || ra.max.y > s.y - i.bottom
            {
                return Some(format!("{ra_k:?} {ra:?} outside the safe area ({s})"));
            }
            for (rb_k, rb) in &hud[a + 1..] {
                if !ra.intersect(*rb).is_empty() {
                    return Some(format!("{ra_k:?} {ra:?} overlaps {rb_k:?} {rb:?} ({s})"));
                }
            }
            for c in &controls {
                if !ra.intersect(*c).is_empty() {
                    return Some(format!("{ra_k:?} {ra:?} under {c:?} ({s})"));
                }
            }
        }
        let k = hud_scale(true, s.y);
        let lines = status_lines(s, &hud_place(s, i, &l, k), k);
        (!l.low && lines > 1).then(|| format!("top bar: {lines} status lines ({s})"))
    }

    #[test]
    fn hud_clear_of_touch_controls() {
        // Every placed root has its nominal size, once; the hidden clock and inclinometer panel none.
        assert!(HUD_NOMINAL.iter().all(|n| n.0 != HudRoot::Instruments));
        for r in [HudRoot::Dials, HudRoot::Centre, HudRoot::TopBar] {
            assert_eq!(HUD_NOMINAL.iter().filter(|n| n.0 == r).count(), 1, "{r:?}");
        }
        for (s, i) in [(IPAD, IPAD_LANDSCAPE_INSETS), (WIDE, Insets::default())]
            .into_iter()
            .chain(PHONES)
        {
            // Driving and replaying (the replay bar, the replayed-input panel, the lifted
            // dials and centre panel held to the same), with and without the ROOF button.
            for roof in [false, true] {
                assert_eq!(hud_fault(s, i, false, roof), None);
                assert_eq!(hud_fault(s, i, true, roof), None);
            }
            // Dials at the PC's 16 px from the bottom-left corner of the safe area, but for a
            // phone's; the ROOF button moves no HUD panel.
            let k = hud_scale(true, s.y);
            let l = layout(s, i, false);
            let p = hud_place(s, i, &l, k);
            assert_eq!(p, hud_place(s, i, &layout(s, i, true), k));
            assert_eq!((p.lines, p.dials_scale == 1.0), (!l.low, !l.low));
            if !l.low {
                assert!((p.dials.0 - (16.0 + i.left / k)).abs() < 1e-4);
                assert!((p.dials.1 - (16.0 + i.bottom / k)).abs() < 1e-4);
            }
        }
    }

    /// A phone's dials are small, the steering thumb's side of the screen left free: in the
    /// middle, or against the handbrake where that is nearer. Driving or replaying, there is no
    /// centre panel.
    #[test]
    fn a_phones_dials_are_small_and_in_the_middle() {
        for (s, i) in PHONES {
            let l = layout(s, i, false);
            let k = hud_scale(true, s.y);
            let (dials, centre) = hud_panels(&l, i, k);
            assert!((dials.width() - LOW_DIALS_W).abs() < 1e-3);
            let gap = l.handbrake.min.x - dials.max.x;
            let middle = (dials.center().x - s.x / 2.0).abs() < 0.01;
            assert!(
                (gap - PEDAL_GAP).abs() < 0.01 || middle && gap > PEDAL_GAP,
                "{s}: {gap}"
            );
            assert_eq!(centre, None);
            assert_eq!(hud_place_replay(s, i, &l, k).0.centre_left, None);
        }
        for (s, i) in stacked_screens() {
            let (_, centre) = hud_panels(&layout(s, i, false), i, hud_scale(true, s.y));
            assert!(centre.is_some(), "{s}");
        }
    }

    /// On a phone the strip for words, the button that starts a run and the room of a card at rest
    /// are on the screen and on no control; the strip ends above what stays clear. The button is
    /// off the steering area too, in reach of the brake's thumb, and no smaller than a thumb wants.
    #[test]
    fn the_rooms_on_a_phone_are_clear() {
        for (s, i) in PHONES {
            let l = layout(s, i, true);
            let (strip, start, card) = (top_strip(&l), start_button(&l), card_room(&l, i));
            for r in [strip, start, card] {
                assert!(r.min.x >= i.left && r.max.x <= s.x - i.right, "{s}: {r:?}");
                assert!(r.min.y >= i.top && r.max.y <= s.y - i.bottom, "{s}: {r:?}");
                for o in targets(&l) {
                    assert!(r.intersect(o).is_empty(), "{s}: {r:?} on {o:?}");
                }
            }
            assert!(strip.max.y <= CLEAR_FROM * s.y, "{s}: {strip:?}");
            assert!(start.intersect(l.steer).is_empty(), "{s}: {start:?}");
            assert!(start.min.y > strip.max.y, "{s}: {start:?}");
            // In line with the controls: the handbrake's two edges, the pedals' top, one gap.
            assert_eq!(
                (start.min.x, start.max.x),
                (l.handbrake.min.x, l.handbrake.max.x)
            );
            assert_eq!(start.min.y, l.brake.min.y);
            assert_eq!(
                l.handbrake.min.y - start.max.y,
                l.brake.min.y - l.shift_down.max.y
            );
            assert!(start.height() >= 2.0 * MIN_TARGET, "{s}: {start:?}");
        }
    }

    #[test]
    fn hud_fits_other_touch_screens() {
        // Other iPads in landscape (iPad mini 1133 x 744 pt, a 9.7-inch iPad 1024 x 768 pt;
        // Apple's published screen sizes), with and without the home-indicator inset, and
        // the smallest window `hud_place` names, and a lower one, which has the phone's layout.
        for s in [
            Vec2::new(1133.0, 744.0),
            Vec2::new(1024.0, 768.0),
            Vec2::new(868.0, 632.0),
            Vec2::new(792.0, 467.0),
        ] {
            for i in [IPAD_LANDSCAPE_INSETS, Insets::default()] {
                for replay in [false, true] {
                    for roof in [false, true] {
                        assert_eq!(
                            hud_fault(s, i, replay, roof),
                            None,
                            "replay {replay} roof {roof}"
                        );
                    }
                }
            }
        }
        // The limits are where `hud_place` says: 1 pt narrower, the status line no longer fits
        // on one line. From the lowest phone's height up every panel fits.
        let i = IPAD_LANDSCAPE_INSETS;
        for (r, roof) in [(false, false), (true, false), (false, true), (true, true)] {
            let fault = |w: f32, h: f32, i: Insets| hud_fault(Vec2::new(w, h), i, r, roof);
            assert!(fault(867.0, 632.0, i).is_some_and(|f| f.contains("top bar")));
            for h in 320..=520 {
                assert_eq!(fault(1180.0, h as f32, i), None, "{h} {r} {roof}");
            }
        }
    }

    #[test]
    fn replay_bar_along_the_bottom_left_of_the_pedals() {
        for (s, i) in [(IPAD, IPAD_LANDSCAPE_INSETS), (WIDE, Insets::default())] {
            let l = layout(s, i, false);
            let bar = replay_bar(&l, i);
            assert_eq!(bar.height(), REPLAY_BAR_H);
            assert!(bar.height() >= MIN_TARGET);
            // On the pedals' bottom line, clear of the whole pedal column.
            assert_eq!(bar.max.y, l.brake.max.y);
            for c in [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake] {
                assert!(bar.max.x + PEDAL_GAP <= c.min.x, "{c:?}");
            }
            assert_eq!(bar.min.x, i.left + EDGE);
            // The dials and the centre panel sit above it while it shows.
            let k = hud_scale(true, s.y);
            let (p, _) = hud_place_replay(s, i, &l, k);
            assert!((s.y - p.dials.1 * k - (bar.min.y - PEDAL_GAP)).abs() < 1e-3);
            // Driving, they are where `hud_place` puts them.
            assert_eq!(hud_place(s, i, &l, k).dials.1, 16.0 + i.bottom / k);
        }
    }

    /// On a phone the replay bar runs to the right edge, over the place
    /// of the driving controls, which are hidden while paused; the corner buttons stay clear.
    #[test]
    fn replay_bar_over_the_whole_width_on_a_phone() {
        for (s, i) in PHONES {
            let l = layout(s, i, true);
            let bar = replay_bar(&l, i);
            assert_eq!((bar.min.x, bar.max.x), (i.left + EDGE, l.throttle.max.x));
            assert_eq!((bar.height(), bar.max.y), (REPLAY_BAR_H, l.brake.max.y));
            for (_, r) in l.all_buttons() {
                assert!(r.max.y + PEDAL_GAP <= bar.min.y, "{s}: {r:?}");
            }
        }
    }

    #[test]
    fn insets_count_once_in_the_window_frame() {
        let outer = Rect::new(0.0, 0.0, 2360.0, 1640.0);
        let inner = Rect::new(0.0, 0.0, 2360.0, 1600.0);
        // A window the size of the screen: the controls keep clear of the home indicator.
        let (i, f) = layout_insets(Vec2::new(1180.0, 820.0), inner, outer, 2.0);
        assert_eq!((i.bottom, f), (20.0, WindowFrame::Screen));
        let l = layout(Vec2::new(1180.0, 820.0), i, false);
        assert_eq!(l.throttle.max.y, 820.0 - 20.0 - EDGE);
        // A window that is already the safe area: no second subtraction, the controls sit
        // as far from its edge as from the screen's above.
        let (i, f) = layout_insets(Vec2::new(1180.0, 800.0), inner, outer, 2.0);
        assert_eq!((i, f), (Insets::default(), WindowFrame::Safe));
        let l = layout(Vec2::new(1180.0, 800.0), i, false);
        assert_eq!(l.throttle.max.y, 800.0 - EDGE);
        // No insets at all: the screen, whichever rect matches.
        let (i, f) = layout_insets(Vec2::new(1180.0, 820.0), outer, outer, 2.0);
        assert_eq!((i, f), (Insets::default(), WindowFrame::Screen));
        // Neither: the measured insets, flagged.
        let (i, f) = layout_insets(Vec2::new(1000.0, 700.0), inner, outer, 2.0);
        assert_eq!((i.bottom, f), (20.0, WindowFrame::Unknown));
    }

    #[test]
    fn insets_are_the_safe_area_inside_the_screen() {
        // A landscape screen of 1180 x 820 pt with the home indicator's 20 pt at the bottom,
        // as winit reports it on iOS (the inner rect is the safe area), at scale 2.
        let outer = Rect::new(0.0, 0.0, 2360.0, 1640.0);
        let inner = Rect::new(0.0, 0.0, 2360.0, 1600.0);
        assert_eq!(
            insets_between(inner, outer, 2.0),
            Insets {
                bottom: 20.0,
                ..Default::default()
            }
        );
        let inner = Rect::new(88.0, 48.0, 2360.0 - 88.0, 1640.0 - 42.0);
        assert_eq!(
            insets_between(inner, outer, 2.0),
            Insets {
                top: 24.0,
                bottom: 21.0,
                left: 44.0,
                right: 44.0,
            }
        );
    }

    #[test]
    fn visibility_rules() {
        assert!(next_visible(false, true, true)); // a touch wins
        assert!(!next_visible(true, false, true)); // key / button / stick hides
        assert!(next_visible(true, false, false));
        assert!(!next_visible(false, false, false));
    }
}
