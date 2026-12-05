//! Pause menu UI
//!
//! In-game pause overlay with options

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::{self, palette};
use crate::game_state::GameState;
use crate::save_load::SaveGameEvent;

const BUTTON_SIZE: egui::Vec2 = egui::vec2(240.0, 42.0);
const SMALL_BUTTON: egui::Vec2 = egui::vec2(105.0, 32.0);
const PLAQUE_WIDTH: f32 = 400.0;

/// State for the pause menu UI
#[derive(Resource, Default)]
pub struct PauseMenuState {
    pub show_save_dialog: bool,
    pub save_name: String,
    pub save_message: Option<(String, bool)>, // (message, is_success)
    pub message_timer: f32,
}

pub fn ui_pause_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    // Only the desktop build quits: in the browser it would leave a dead
    // tab, and "Main Menu" is the way out of a match.
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut, unused_variables))]
    mut exit: MessageWriter<AppExit>,
    mut save_events: MessageWriter<SaveGameEvent>,
    mut menu_state: ResMut<PauseMenuState>,
    time: Res<Time>,
    mut settings_menu: ResMut<crate::settings::SettingsMenu>,
    session: bevy::ecs::system::NonSend<crate::session::SimSession>,
) {
    // A match on a server goes on behind this menu, and is the server's to
    // keep: there is nothing here to save.
    let remote = session.remote;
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
                        menu_state.show_save_dialog = false;
                        next_state.set(GameState::InGame);
                    }

                    if !remote && theme::atlas_button(ui, "Save Game", BUTTON_SIZE, true).clicked()
                    {
                        menu_state.show_save_dialog = !menu_state.show_save_dialog;
                        if menu_state.save_name.is_empty() {
                            // Default save name with timestamp
                            menu_state.save_name = format!("Save {}", chrono_lite_timestamp());
                        }
                    }

                    if menu_state.show_save_dialog {
                        save_dialog(ui, &mut menu_state, &mut save_events);
                    }

                    if let Some((ref msg, is_success)) = menu_state.save_message {
                        let color = if is_success {
                            palette::BONUS
                        } else {
                            palette::DANGER
                        };
                        ui.colored_label(color, msg);
                    }

                    if !remote {
                        // TODO: load dialog.
                        theme::atlas_button(ui, "Load Game", BUTTON_SIZE, false)
                            .on_hover_text("Coming soon");
                    }
                    if theme::atlas_button(ui, "Settings", BUTTON_SIZE, true).clicked() {
                        menu_state.show_save_dialog = false;
                        settings_menu.open = true;
                    }

                    let leave = if remote { "Leave Match" } else { "Main Menu" };
                    if theme::atlas_button(ui, leave, BUTTON_SIZE, true).clicked() {
                        menu_state.show_save_dialog = false;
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

fn save_dialog(
    ui: &mut egui::Ui,
    menu_state: &mut PauseMenuState,
    save_events: &mut MessageWriter<SaveGameEvent>,
) {
    // Same width as the menu buttons, centred under them.
    let indent = ((ui.available_width() - BUTTON_SIZE.x) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(indent);
        egui::Frame::NONE
            .fill(palette::BUTTON)
            .stroke(egui::Stroke::new(1.0_f32, palette::GOLD_DIM))
            .corner_radius(egui::CornerRadius::same(2))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(BUTTON_SIZE.x - 22.0);
                    ui.horizontal(|ui| {
                        ui.colored_label(palette::PARCHMENT, "Name:");
                        let width = ui.available_width();
                        ui.add(
                            egui::TextEdit::singleline(&mut menu_state.save_name)
                                .desired_width(width),
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let can_save = !menu_state.save_name.is_empty();
                        if theme::atlas_button_primary(ui, "Save", SMALL_BUTTON, can_save).clicked()
                        {
                            save_events.write(SaveGameEvent {
                                name: menu_state.save_name.clone(),
                            });
                            menu_state.save_message = Some(("Saving...".to_string(), true));
                            menu_state.message_timer = 3.0;
                            menu_state.show_save_dialog = false;
                        }
                        if theme::atlas_button(ui, "Cancel", SMALL_BUTTON, true).clicked() {
                            menu_state.show_save_dialog = false;
                        }
                    });
                });
            });
    });
}

/// Seconds since the Unix epoch, last 6 digits, for a default save name.
/// `SystemTime::now()` panics on wasm32-unknown-unknown, so the browser
/// build asks JavaScript for the time instead.
fn chrono_lite_timestamp() -> String {
    #[cfg(target_arch = "wasm32")]
    let secs = (js_sys::Date::now() / 1000.0) as u64;

    #[cfg(not(target_arch = "wasm32"))]
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    format!("{}", secs % 1_000_000)
}
