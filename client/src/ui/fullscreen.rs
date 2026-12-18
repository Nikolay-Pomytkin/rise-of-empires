//! Full screen in the browser. The page asks for it on the player's first
//! click or key press (`client/index.html`: a browser allows it only in
//! answer to one), and this draws a faint button in the top right corner
//! that leaves it, whatever screen is up. Esc is the game's key, so the
//! page keeps it from leaving full screen where the browser lets it (a
//! keyboard lock, in `client/index.html`): there this button is the way
//! out, with Esc held down or pressed twice, which its tooltip says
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
/// longer leaves full screen: `client/index.html` marks itself while its
/// keyboard lock holds.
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

/// Leave full screen, if the page is shown so: the button here, and Esc
/// where the game has no use of its own for it (a sign-in, while it waits
/// for an emailed code).
pub(super) fn leave_fullscreen() {
    #[cfg(target_arch = "wasm32")]
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        if document.fullscreen_element().is_some() {
            document.exit_fullscreen();
        }
    }
}

/// How much of its right end a panel in the top right corner keeps clear
/// for the button, which is drawn over it: nothing unless it is shown.
pub fn corner_room() -> f32 {
    if is_fullscreen() {
        SIZE + MARGIN
    } else {
        0.0
    }
}

pub fn ui_leave_fullscreen(mut contexts: EguiContexts) {
    if !is_fullscreen() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    // The pause modal covers the HUD, but the browser control stays usable.
    let id = egui::Id::new("leave_fullscreen");
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_TOP, [-MARGIN, MARGIN])
        .show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(SIZE, SIZE), egui::Sense::click());
            let hovered = response.hovered();
            let painter = ui.painter();
            if hovered {
                painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(110));
            }
            // Four corners pointing inward: "smaller".
            let colour = if hovered {
                palette::GOLD_BRIGHT
            } else {
                palette::PARCHMENT.gamma_multiply(0.45)
            };
            let stroke = egui::Stroke::new(2.0_f32, colour);
            let c = rect.center();
            let (near, far) = (2.5, 8.0);
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = c + egui::vec2(sx * near, sy * near);
                painter.line_segment([corner, c + egui::vec2(sx * far, sy * near)], stroke);
                painter.line_segment([corner, c + egui::vec2(sx * near, sy * far)], stroke);
            }
            let about = if esc_kept() {
                "Leave full screen\nEsc pressed twice, or held down, leaves it too"
            } else {
                "Leave full screen"
            };
            if response.on_hover_text(about).clicked() {
                leave_fullscreen();
            }
        });
}
