//! While a match's art is still arriving (`render::MatchArtLoading`), a
//! match the client runs waits for it: the screen dims a little, with a
//! note in the middle saying why nothing moves yet, and takes the pointer,
//! so nothing is selected, placed or ordered on a map half drawn. Not over
//! the pause menu: paused, the menu says what there is to say.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::{self, palette};
use crate::game_state::GameState;
use crate::render::MatchArtLoading;

pub fn ui_loading_note(
    mut contexts: EguiContexts,
    loading: Res<MatchArtLoading>,
    state: Res<State<GameState>>,
    tips: Res<super::Tips>,
    session: bevy::ecs::system::NonSend<crate::session::SimSession>,
) {
    // Under the tips, the match waits all the same; the note comes once
    // they are put away.
    if !loading.0 || tips.holds() || session.remote || *state.get() != GameState::InGame {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let screen = ctx.viewport_rect();
    egui::Area::new(egui::Id::new("loading_note"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // The whole screen, so the pointer reaches nothing beneath.
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            ui.painter()
                .rect_filled(rect, 0.0, theme::with_alpha(palette::INK_DEEP, 110));
            let galley =
                theme::display_galley(ui, "Preparing the empires", 18.0, 1.0, palette::GOLD);
            let plaque =
                egui::Rect::from_center_size(rect.center(), galley.size() + egui::vec2(28.0, 16.0));
            ui.painter().rect(
                plaque,
                3.0,
                palette::HUD,
                egui::Stroke::new(1.0_f32, palette::GOLD_DIM),
                egui::StrokeKind::Inside,
            );
            ui.painter()
                .galley(plaque.center() - galley.size() / 2.0, galley, palette::GOLD);
        });
}
