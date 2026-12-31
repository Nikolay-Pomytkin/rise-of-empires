//! Full screen in the browser. The page asks for it on the player's first
//! click or key press (`client/index.html`: a browser allows it only in
//! answer to one). F11 and the top right button let the player leave
//! and return on any screen. Esc is the game's key, so the
//! page keeps it from leaving full screen where the browser lets it (Chrome,
//! Edge, newer versions of Firefox): there this button is the way out,
//! with Esc held down or pressed twice, which its tooltip says
//! ([`esc_kept`]); a sign-in (on the Profile page or in the account panel)
//! also leaves by one press of Esc while it waits for an emailed code, which
//! the player must leave to read.
//! During a match the top bar reserves room in the corner ([`corner_room`]).
//! The desktop game has no such button.

use bevy_egui::{egui, EguiContexts};

use super::theme::palette;

/// The button's side and its distance from the window's edges.
const SIZE: f32 = 26.0;
const MARGIN: f32 = 8.0;

/// The browser can forbid full screen, for example in an embedded page.
pub(super) fn available() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.document())
            .is_some_and(|document| document.fullscreen_enabled())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// Whether the page is shown full screen.
pub(super) fn is_fullscreen() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.document())
            .is_some_and(|document| document.fullscreen_element().is_some())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// Whether the page is keeping Esc for the game, so that one press no
/// longer leaves full screen: `client/index.html` marks itself while it
/// does.
fn esc_kept() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
            .is_some_and(|page| page.has_attribute("data-esc-kept"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// The page handles every request with the same Esc and keyboard lock
/// options. Only the browser can tell us whether it took effect.
pub(super) fn set_fullscreen(enabled: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        let init = web_sys::CustomEventInit::new();
        init.set_detail(&enabled.into());
        if let Ok(event) = web_sys::CustomEvent::new_with_event_init_dict("game-fullscreen", &init)
        {
            let _ = window.dispatch_event(&event);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = enabled;
}

/// How much of its right end a panel in the top right corner keeps clear
/// for the button, which is drawn over it: nothing unless it is shown.
pub fn corner_room() -> f32 {
    if available() {
        SIZE + MARGIN
    } else {
        0.0
    }
}

pub fn ui_fullscreen(mut contexts: EguiContexts) {
    if !available() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let fullscreen = is_fullscreen();
    if corner_button(ctx, fullscreen) {
        set_fullscreen(!fullscreen);
    }
}

fn corner_button(ctx: &egui::Context, fullscreen: bool) -> bool {
    // The pause modal covers the HUD, but the browser control stays usable.
    let id = egui::Id::new("fullscreen");
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_TOP, [-MARGIN, MARGIN])
        .show(ctx, |ui| {
            // The first click can already have entered full screen by
            // the time egui sees the release. Don't click the new button.
            let (_, rect) = ui.allocate_space(egui::vec2(SIZE, SIZE));
            let response = ui
                .interact(rect, id.with(fullscreen), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hovered = response.hovered() || response.has_focus();
            let painter = ui.painter();
            // Keep the corners legible over the lightest menu paintings.
            let (fill, colour) = if hovered {
                (palette::BUTTON_HOVER, palette::GOLD_BRIGHT)
            } else {
                (palette::BUTTON, palette::PARCHMENT)
            };
            painter.rect_filled(rect, 3.0, fill);
            // Point the corners inward to leave and outward to enter.
            let stroke = egui::Stroke::new(2.0_f32, colour);
            let c = rect.center();
            let (tip, end) = if fullscreen { (2.5, 8.0) } else { (8.0, 2.5) };
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = c + egui::vec2(sx * tip, sy * tip);
                painter.line_segment([corner, c + egui::vec2(sx * end, sy * tip)], stroke);
                painter.line_segment([corner, c + egui::vec2(sx * tip, sy * end)], stroke);
            }
            let about = if !fullscreen {
                "Enter full screen (F11)"
            } else if esc_kept() {
                "Leave full screen (F11)\nEsc pressed twice, or held down, leaves it too"
            } else {
                "Leave full screen (F11)"
            };
            response.on_hover_text(about).clicked()
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Event, Modifiers, PointerButton, RawInput, Rect};

    #[test]
    fn corner_click_toggles_unless_the_page_already_did_it() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_max(pos2(0., 0.), pos2(1200., 800.));
        let pos = screen.right_top() + egui::vec2(-21., 21.);
        let frame = |fullscreen, events| {
            ctx.begin_pass(RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            });
            let clicked = corner_button(&ctx, fullscreen);
            ctx.end_pass().drop_without_applying_deltas();
            clicked
        };
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for (before, after) in [(false, true), (true, true), (false, false)] {
            frame(before, vec![]);
            frame(before, vec![Event::PointerMoved(pos)]);
            assert!(!frame(before, vec![press(true)]));
            assert_eq!(frame(after, vec![press(false)]), before == after);
        }
    }
}
