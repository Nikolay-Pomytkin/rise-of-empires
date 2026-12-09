//! Play menu UI
//!
//! Choose between starting a new game or loading a saved game.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::{self, palette};
use crate::game_state::GameState;

const WIDTH: f32 = 320.0;

pub fn ui_play_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    mut saves: ResMut<super::SavesMenu>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);

    egui::Area::new(egui::Id::new("play_menu"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                theme::paint_heading(
                    ui,
                    "Choose Your Path",
                    "Begin a new conquest or continue your legacy",
                );
                ui.add_space(26.0);

                let plaque = theme::plaque_frame().show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.vertical_centered(|ui| {
                        if theme::atlas_button_primary(
                            ui,
                            "New Game",
                            egui::vec2(WIDTH, 64.0),
                            true,
                        )
                        .clicked()
                        {
                            next_state.set(GameState::GameSetup);
                        }
                        ui.add_space(6.0);
                        caption(
                            ui,
                            "Choose an empire, a leader, and the rivals you will face",
                        );
                        ui.add_space(22.0);

                        if theme::atlas_button(ui, "Load Game", egui::vec2(WIDTH, 50.0), true)
                            .clicked()
                        {
                            saves.open_to_load();
                        }
                        ui.add_space(6.0);
                        caption(ui, "Carry on a saved match");
                    });
                });
                theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);

                ui.add_space(20.0);
                if theme::atlas_button(ui, "Back", egui::vec2(160.0, 38.0), true).clicked() {
                    next_state.set(GameState::MainMenu);
                }
            });
        });
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(13.0)
            .color(palette::PARCHMENT_DIM),
    );
}
