//! A note in the middle of the screen while a match's art is still
//! arriving (`render::MatchArtLoading`): a match the client runs waits for
//! it, so the player knows why nothing moves yet.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::{self, palette};
use crate::render::MatchArtLoading;

pub fn ui_loading_note(mut contexts: EguiContexts, loading: Res<MatchArtLoading>) {
    if !loading.0 {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let centre = ctx.screen_rect().center();
    theme::map_label("loading_note")
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(centre)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(palette::HUD)
                .stroke(egui::Stroke::new(1.0, palette::GOLD_DIM))
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    let galley = theme::display_galley(
                        ui,
                        "Preparing the empires",
                        18.0,
                        1.0,
                        palette::GOLD,
                    );
                    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, galley, palette::GOLD);
                });
        });
}
