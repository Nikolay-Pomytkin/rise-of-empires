//! Full screen in the browser. The page asks for it on the player's first
//! click or key press (`client/index.html`: a browser allows it only in
//! answer to one), and this draws a faint button in the top right corner
//! that leaves it, whatever screen is up. Panels anchored to that corner
//! make room for it ([`corner_room`]). The desktop game has no such button.

use bevy_egui::{egui, EguiContexts};

use super::theme::palette;

/// The button's side, and its distance from the window's edges.
const SIZE: f32 = 26.0;
const MARGIN: f32 = 6.0;

/// Whether the page is shown full screen.
fn is_fullscreen() -> bool {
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

fn leave_fullscreen() {
    #[cfg(target_arch = "wasm32")]
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.exit_fullscreen();
    }
}

/// How far left of the corner a panel anchored to the top right goes, so
/// the button stays clear: nothing unless it is shown.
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
    egui::Area::new(egui::Id::new("leave_fullscreen"))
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
            if response.on_hover_text("Leave full screen").clicked() {
                leave_fullscreen();
            }
        });
}
