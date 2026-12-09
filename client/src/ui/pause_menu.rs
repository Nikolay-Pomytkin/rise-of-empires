//! Pause menu UI
//!
//! In-game pause overlay with options

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::{self, palette};
use crate::game_state::GameState;
use crate::save_load::{SaveFrom, SaveGameEvent, SaveReport, AUTOSAVE_MINUTES};

const BUTTON_SIZE: egui::Vec2 = egui::vec2(240.0, 42.0);
const PLAQUE_WIDTH: f32 = 400.0;
/// How long the line saying a quick save was made stays, in seconds.
const NOTE_SECONDS: f32 = 4.0;

/// What the Quick Save button does, for its tooltip.
fn quick_save_hint(autosave: bool) -> String {
    let mut hint = "Save at once, over the last quick save.".to_owned();
    if autosave {
        hint.push_str(&format!(
            "\nThe match is also saved there every {AUTOSAVE_MINUTES} minutes."
        ));
    }
    hint
}

/// State for the pause menu UI
#[derive(Resource, Default)]
pub struct PauseMenuState {
    /// A line under the two save buttons (the match was saved), and whether
    /// it is good news.
    pub save_message: Option<(String, bool)>,
    /// How long the line stays, in seconds.
    pub message_timer: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn ui_pause_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    // Only the desktop build quits: in the browser it would leave a dead
    // tab, and "Main Menu" is the way out of a match.
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut, unused_variables))]
    mut exit: MessageWriter<AppExit>,
    mut menu_state: ResMut<PauseMenuState>,
    mut saves: ResMut<super::SavesMenu>,
    mut save_events: MessageWriter<SaveGameEvent>,
    mut report: ResMut<SaveReport>,
    settings: Res<crate::settings::Settings>,
    time: Res<Time>,
    mut settings_menu: ResMut<crate::settings::SettingsMenu>,
    setup: Res<crate::game_state::GameSetupData>,
    session: bevy::ecs::system::NonSend<crate::session::SimSession>,
) {
    // A match on a server goes on behind this menu, and is the server's to
    // keep: there is nothing here to save or to load over it.
    let remote = session.remote;
    // The tutorial is led by the hand from its first step: a save of it
    // would be a match with nobody leading.
    let tutorial = setup.tutorial && !remote;
    // How the Quick Save button's save went.
    if let Some(went) = report.quick.take() {
        menu_state.save_message = Some(match went {
            Ok(()) => ("Quick saved".to_owned(), true),
            Err(why) => (format!("The match could not be saved: {why}."), false),
        });
        menu_state.message_timer = NOTE_SECONDS;
    }
    // Update message timer
    if menu_state.save_message.is_some() {
        menu_state.message_timer -= time.delta_secs();
        if menu_state.message_timer <= 0.0 {
            menu_state.save_message = None;
        }
    }

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    theme::paint_modal_scrim(ctx);

    egui::Area::new(egui::Id::new("pause_menu"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let plaque = theme::plaque_frame().show(ui, |ui| {
                // Wide enough for the heading and its divider, so the anchor
                // centres the plaque.
                ui.set_width(PLAQUE_WIDTH);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.vertical_centered(|ui| {
                    let (title, subtitle) = if remote {
                        ("Menu", "The match goes on")
                    } else {
                        ("Game Paused", "")
                    };
                    theme::paint_heading(ui, title, subtitle);
                    ui.add_space(14.0);

                    if theme::atlas_button(ui, "Resume Game", BUTTON_SIZE, true).clicked() {
                        next_state.set(GameState::InGame);
                    }

                    if !remote {
                        // At once, with no name to give: into the one save
                        // the autosave writes too.
                        let quick = theme::atlas_button(ui, "Quick Save", BUTTON_SIZE, !tutorial);
                        if tutorial {
                            quick.on_hover_text("The tutorial can't be saved");
                        } else {
                            let quick = quick.on_hover_text(quick_save_hint(settings.autosave));
                            if quick.clicked() {
                                menu_state.save_message = None;
                                save_events.write(SaveGameEvent::quick(SaveFrom::Quick));
                            }
                        }
                        let save = theme::atlas_button(ui, "Save Game", BUTTON_SIZE, !tutorial);
                        if tutorial {
                            save.on_hover_text("The tutorial can't be saved");
                        } else if save.clicked() {
                            menu_state.save_message = None;
                            saves.open_to_save();
                        }
                    }

                    if let Some((ref msg, is_success)) = menu_state.save_message {
                        let color = if is_success {
                            palette::BONUS
                        } else {
                            palette::DANGER
                        };
                        ui.colored_label(color, msg);
                    }

                    if !remote && theme::atlas_button(ui, "Load Game", BUTTON_SIZE, true).clicked()
                    {
                        menu_state.save_message = None;
                        saves.open_to_load();
                    }
                    if theme::atlas_button(ui, "Settings", BUTTON_SIZE, true).clicked() {
                        settings_menu.open = true;
                    }

                    let leave = if remote { "Leave Match" } else { "Main Menu" };
                    if theme::atlas_button(ui, leave, BUTTON_SIZE, true).clicked() {
                        next_state.set(GameState::MainMenu);
                    }

                    #[cfg(not(target_arch = "wasm32"))]
                    if theme::atlas_button(ui, "Exit Game", BUTTON_SIZE, true).clicked() {
                        exit.write(AppExit::Success);
                    }

                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Press Esc to resume")
                            .size(12.0)
                            .color(palette::PARCHMENT_DIM),
                    );
                });
            });
            theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);
        });
}
