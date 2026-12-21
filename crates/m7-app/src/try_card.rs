//! A developer option: a "Try this" card over the game at a normal start, with a few short
//! lines from whoever opened the game (what to look at, which keys). `--try-card FILE`
//! reads them from a text file (first line the subtitle, then the lines); `--try "line;
//! line"` gives them on the command line. The card is the QR card's frame
//! (`qr::card_frame`) and goes the same way: a click on it. Enter and Esc also end it
//! (Esc does not quit the game while the card shows). It is never drawn in `--screenshot`,
//! `--shots` or `--bench` runs unless `--try-card-shot` asks, and `--selftest` never opens
//! the game.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

/// Most lines the card shows.
pub const MAX_LINES: usize = 8;
/// Longest line kept [characters]; a longer one is cut.
const MAX_CHARS: usize = 120;

/// The card's text, and whether it shows.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct TryCard {
    /// Under the title ("Try this"), if the file gave one.
    pub subtitle: String,
    pub lines: Vec<String>,
    pub shown: bool,
}

pub fn tidy(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.chars().take(MAX_CHARS).collect())
}

/// A card file: the first non-empty line is the subtitle, the next ones (up to
/// `MAX_LINES`) the lines; empty lines are skipped.
pub fn parse_file(text: &str) -> (String, Vec<String>) {
    let mut it = text.lines().filter_map(tidy);
    let subtitle = it.next().unwrap_or_default();
    (subtitle, it.take(MAX_LINES).collect())
}

/// `--try "a; b; c"`: the lines, split at semicolons.
pub fn parse_inline(text: &str) -> Vec<String> {
    text.split(';').filter_map(tidy).take(MAX_LINES).collect()
}

impl TryCard {
    /// The card of a run: the file's, then the command line's lines, up to `MAX_LINES`;
    /// shown only when `show` (a normal start) and there is something to say.
    pub fn build(file: Option<&str>, inline: Option<&str>, show: bool) -> TryCard {
        let (subtitle, mut lines) = file.map(parse_file).unwrap_or_default();
        lines.extend(inline.map(parse_inline).unwrap_or_default());
        lines.truncate(MAX_LINES);
        let shown = show && !(lines.is_empty() && subtitle.is_empty());
        TryCard { subtitle, lines, shown }
    }
}

/// Draws the card until a click, Enter or Esc. (Runs in egui's pass, after the frame's
/// input system, which therefore still sees the card showing on the frame Esc ends it.)
pub fn card_ui(
    mut contexts: EguiContexts,
    mut card: ResMut<TryCard>,
    capture: Res<crate::UiCapture>,
) -> Result {
    if !card.shown {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let (_, clicked) = show(&ctx, &card);
    // (Not while a text field or the Keyboard tab has the keyboard: those keys are theirs.
    // Touches on the card also reach the touch controls under it: not handled.)
    let key = !capture.keyboard
        && ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
    if clicked || key {
        card.shown = false;
    }
    Ok(())
}

/// One pass of the card; where it is and whether it was clicked.
pub fn show(ctx: &egui::Context, card: &TryCard) -> (egui::Rect, bool) {
    crate::qr::card_frame(ctx, "try_this", egui::Align2::CENTER_TOP, [0.0, 84.0], |ui| {
        ui.set_width(420.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        crate::qr::plain(
            ui,
            egui::RichText::new("TRY THIS")
                .size(13.0)
                .color(egui::Color32::from_rgb(255, 140, 13))
                .strong(),
        );
        if !card.subtitle.is_empty() {
            crate::qr::plain(
                ui,
                egui::RichText::new(&card.subtitle)
                    .size(17.0)
                    .color(egui::Color32::from_rgb(242, 242, 247))
                    .strong(),
            );
        }
        for l in &card.lines {
            crate::qr::plain(
                ui,
                egui::RichText::new(format!("•  {l}"))
                    .size(15.0)
                    .color(egui::Color32::from_rgb(220, 222, 232)),
            );
        }
        crate::qr::plain(
            ui,
            egui::RichText::new("Click, Enter or Esc to close.")
                .size(12.0)
                .color(crate::qr::DIM_TEXT),
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_gives_subtitle_then_lines() {
        let (s, l) = parse_file("\n  Brakes at the yard \n\n Press B \r\nLook left\n");
        assert_eq!(s, "Brakes at the yard");
        assert_eq!(l, ["Press B", "Look left"]);
        let many: String = (0..20).map(|i| format!("l{i}\n")).collect();
        assert_eq!(parse_file(&many).1.len(), MAX_LINES);
        assert_eq!(parse_file(""), (String::new(), vec![]));
        let long = "x".repeat(500);
        assert_eq!(parse_file(&format!("s\n{long}")).1[0].chars().count(), MAX_CHARS);
    }

    #[test]
    fn inline_splits_at_semicolons() {
        assert_eq!(parse_inline(" a; b ;; c "), ["a", "b", "c"]);
        assert!(parse_inline(" ; ").is_empty());
    }

    #[test]
    fn file_and_inline_join_and_cap() {
        let c = TryCard::build(Some("Sub\none"), Some("two; three"), true);
        assert_eq!((c.subtitle.as_str(), c.lines.len(), c.shown), ("Sub", 3, true));
        let nine = (0..9).map(|i| i.to_string()).collect::<Vec<_>>().join(";");
        assert_eq!(TryCard::build(None, Some(&nine), true).lines.len(), MAX_LINES);
        assert!(!TryCard::build(None, None, true).shown, "nothing to say");
    }

    /// Tool runs (`--screenshot`, `--shots`, `--bench`) are not "normal runs": no card.
    #[test]
    fn not_shown_in_tool_runs() {
        assert!(!TryCard::build(None, Some("a"), false).shown);
        assert!(TryCard::build(None, Some("a"), true).shown);
    }

    /// A click on the card is sensed (Enter and Esc are read in `card_ui`).
    #[test]
    fn click_on_the_card_is_sensed() {
        let ctx = egui::Context::default();
        let card = TryCard::build(Some("S\nline"), None, true);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let pass = |events: Vec<egui::Event>| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            });
            let r = show(&ctx, &card);
            let _ = ctx.end_pass();
            r
        };
        pass(vec![]);
        let (rect, clicked) = pass(vec![]);
        assert!(!clicked);
        let at = rect.center();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        pass(vec![egui::Event::PointerMoved(at), button(true)]);
        assert!(pass(vec![button(false)]).1);
    }
}
