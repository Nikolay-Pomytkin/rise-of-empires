//! Empire selection UI
//!
//! Grid of empire cards for the player to choose from.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, FontId};

use super::theme::{self, palette};
use crate::game_state::{GameSetupData, GameState, SetupState};
use sim::EmpireData;

const CARD_SIZE: egui::Vec2 = egui::vec2(280.0, 180.0);
const CARD_GAP: f32 = 20.0;

pub fn ui_empire_select(
    mut contexts: EguiContexts,
    empire_data: Res<EmpireData>,
    mut setup_data: ResMut<GameSetupData>,
    mut next_setup_state: ResMut<NextState<SetupState>>,
    mut next_game_state: ResMut<NextState<GameState>>,
    current_setup_state: Option<Res<State<SetupState>>>,
) {
    // Only show in the EmpireSelect sub-state. On the first frame after the
    // transition the sub-state may not exist yet; EmpireSelect is the default.
    if let Some(state) = &current_setup_state {
        if *state.get() != SetupState::EmpireSelect {
            return;
        }
    }

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);
    let screen_rect = ctx.viewport_rect();

    let window = egui::Window::new("Choose Your Empire")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .min_width(screen_rect.width() * 0.9)
        .min_height(screen_rect.height() * 0.8)
        .title_bar(false)
        .frame(theme::window_frame())
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                theme::paint_heading(
                    ui,
                    "Choose Your Empire",
                    "Each empire has bonuses of its own, and its leaders add more",
                );
                ui.add_space(26.0);

                egui::ScrollArea::vertical()
                    .max_height(screen_rect.height() - 300.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(CARD_GAP, CARD_GAP);
                        let width = ui.available_width();
                        let per_row =
                            (((width + CARD_GAP) / (CARD_SIZE.x + CARD_GAP)) as usize).clamp(1, 4);
                        let empires = empire_data.all_empires();
                        // Centre each row of cards.
                        for row in empires.chunks(per_row) {
                            let row_width = row.len() as f32 * (CARD_SIZE.x + CARD_GAP) - CARD_GAP;
                            ui.horizontal(|ui| {
                                ui.add_space(((width - row_width) / 2.0).max(0.0));
                                for empire in row {
                                    let is_selected = setup_data
                                        .selected_empire
                                        .as_ref()
                                        .is_some_and(|e| e.0 == empire.id.0);
                                    if empire_card(ui, empire, is_selected).clicked() {
                                        setup_data.select_empire(empire.id.clone());
                                    }
                                }
                            });
                        }
                    });

                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    if theme::atlas_button(ui, "Back", vec2(140.0, 42.0), true).clicked() {
                        next_game_state.set(GameState::PlayMenu);
                    }
                    ui.add_space((ui.available_width() - 180.0).max(0.0));
                    let ready = setup_data.selected_empire.is_some();
                    let continue_btn =
                        theme::atlas_button_primary(ui, "Continue", vec2(180.0, 46.0), ready);
                    if continue_btn.clicked() {
                        next_setup_state.set(SetupState::LeaderSelect);
                    } else if !ready {
                        continue_btn.on_hover_text("Select an empire first");
                    }
                });
            });
        });

    if let Some(window) = window {
        theme::paint_plaque_ornaments(
            &ctx.layer_painter(window.response.layer_id),
            window.response.rect,
        );
    }
}

fn empire_card(ui: &mut egui::Ui, empire: &shared::EmpireDef, is_selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(CARD_SIZE, egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter();
    theme::paint_card(painter, rect, response.hovered(), is_selected);
    let inner = rect.shrink(16.0);
    let mut y = inner.top();

    let name = theme::display_galley(ui, &empire.name, 22.0, 1.5, palette::GOLD_BRIGHT);
    let name_height = name.size().y;
    painter.galley(pos2(inner.left(), y), name, palette::GOLD_BRIGHT);
    y += name_height + 2.0;

    // Theme, with the leader count on the right.
    painter.text(
        pos2(inner.left(), y),
        egui::Align2::LEFT_TOP,
        &empire.theme,
        FontId::proportional(13.0),
        palette::GOLD,
    );
    let leaders = empire.leaders.len();
    painter.text(
        pos2(inner.right(), y + 1.0),
        egui::Align2::RIGHT_TOP,
        format!("{leaders} Leader{}", if leaders == 1 { "" } else { "s" }),
        FontId::proportional(12.0),
        palette::PARCHMENT_DIM,
    );
    y += 22.0;

    let description = theme::wrapped_galley(
        ui,
        &empire.description,
        FontId::proportional(12.5),
        palette::PARCHMENT,
        inner.width(),
        3,
    );
    painter.galley(pos2(inner.left(), y), description, palette::PARCHMENT);

    // Bonuses summary along the bottom edge.
    let bonuses = empire_bonus_lines(empire);
    // One line each, the last along the bottom edge.
    let mut bottom = inner.bottom();
    for line in bonuses.iter().rev() {
        let galley = theme::wrapped_galley(
            ui,
            line,
            FontId::proportional(11.5),
            palette::BONUS,
            inner.width(),
            1,
        );
        bottom -= galley.size().y;
        painter.galley(pos2(inner.left(), bottom), galley, palette::BONUS);
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One line per bonus the empire gives its players, and what it adds to
/// their starting stock.
pub(super) fn empire_bonus_lines(empire: &shared::EmpireDef) -> Vec<String> {
    let mut lines: Vec<String> = empire
        .effects
        .iter()
        .filter_map(shared::Effect::describe)
        .collect();
    let extra: Vec<String> = shared::ResourceType::ALL
        .into_iter()
        .filter(|&resource| empire.starting_resources.get(resource) > 0)
        .map(|resource| {
            format!(
                "{} {}",
                empire.starting_resources.get(resource),
                resource.word()
            )
        })
        .collect();
    if !extra.is_empty() {
        lines.push(format!("+{} to start", extra.join(" and +")));
    }
    lines
}
