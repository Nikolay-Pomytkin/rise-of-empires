//! Leader selection UI
//!
//! Shows available leaders for the selected empire.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, FontId};
use shared::{LeaderDef, LeaderId, UnitCategory};

use super::theme::{self, palette};
use crate::game_state::{GameSetupData, GameState, SetupState};
use crate::render::ArtAssets;
use sim::EmpireData;

const CARD_SIZE: egui::Vec2 = egui::vec2(350.0, 340.0);
/// Leader portrait radius on a card.
const PORTRAIT_RADIUS: f32 = 30.0;
const CARD_SPACING: f32 = 40.0;

pub fn ui_leader_select(
    mut contexts: EguiContexts,
    mut next_game_state: ResMut<NextState<GameState>>,
    mut next_setup_state: ResMut<NextState<SetupState>>,
    mut setup_data: ResMut<GameSetupData>,
    empire_data: Res<EmpireData>,
    art: Option<Res<ArtAssets>>,
    current_setup_state: Option<Res<State<SetupState>>>,
) {
    // Only show in the LeaderSelect sub-state.
    match &current_setup_state {
        Some(state) if *state.get() == SetupState::LeaderSelect => {}
        _ => return,
    }

    // Portrait textures for this empire's leaders, registered before the
    // egui context is borrowed.
    let portraits: Vec<(LeaderId, egui::TextureId)> = setup_data
        .selected_empire
        .as_ref()
        .map(|id| empire_data.get_leaders_for_empire(id))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|leader| {
            let image = art.as_ref()?.leader_portrait(&leader.id)?;
            Some((
                leader.id.clone(),
                contexts.add_image(EguiTextureHandle::Strong(image)),
            ))
        })
        .collect();

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);
    let screen_rect = ctx.screen_rect();

    let empire = setup_data
        .selected_empire
        .as_ref()
        .and_then(|id| empire_data.get_empire(id));

    let window = egui::Window::new("Choose Your Leader")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .min_width(screen_rect.width() * 0.9)
        .min_height(screen_rect.height() * 0.85)
        .title_bar(false)
        .frame(theme::window_frame())
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                let empire_name = empire.map_or("Unknown Empire", |e| e.name.as_str());
                theme::paint_heading(
                    ui,
                    "Choose Your Leader",
                    &format!("Leading the {empire_name}"),
                );
                ui.add_space(36.0);

                let Some(empire) = empire else {
                    notice(ui, "No empire selected. Go back and select an empire.");
                    return;
                };
                let leaders = &empire.leaders;
                if leaders.is_empty() {
                    notice(ui, "No leaders available for this empire");
                    return;
                }

                let count = leaders.len() as f32;
                let total_width = count * CARD_SIZE.x + (count - 1.0) * CARD_SPACING;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = CARD_SPACING;
                    ui.add_space(((ui.available_width() - total_width) / 2.0).max(0.0));
                    for leader in leaders {
                        let is_selected = setup_data.selected_leader.as_ref() == Some(&leader.id);
                        let portrait = portraits
                            .iter()
                            .find(|(id, _)| *id == leader.id)
                            .map(|(_, texture)| *texture);
                        if leader_card(ui, leader, portrait, is_selected).clicked() {
                            setup_data.select_leader(leader.id.clone());
                        }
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

    // Bottom buttons, in their own area above the setup window.
    egui::Area::new(egui::Id::new("leader_buttons"))
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -40.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                if theme::atlas_button(ui, "Back", vec2(150.0, 42.0), true).clicked() {
                    next_setup_state.set(SetupState::EmpireSelect);
                }
                let ready = setup_data.is_ready();
                let start = theme::atlas_button_primary(ui, "Start Game", vec2(200.0, 46.0), ready);
                if start.clicked() {
                    next_game_state.set(GameState::InGame);
                } else if !ready {
                    start.on_hover_text("Select a leader first");
                }
            });
        });
}

fn notice(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(16.0).color(palette::DANGER));
}

/// One line per bonus or trait, for the card's lists.
pub(super) fn bonus_lines(leader: &LeaderDef) -> Vec<String> {
    let bonuses = &leader.military_bonuses;
    let mut lines = Vec::new();
    for (category, bonus) in &bonuses.attack_bonus {
        lines.push(format!("+{bonus} Attack ({})", format_category(category)));
    }
    for (category, bonus) in &bonuses.defense_bonus {
        lines.push(format!("+{bonus} Defense ({})", format_category(category)));
    }
    for (category, bonus) in &bonuses.speed_bonus {
        lines.push(format!(
            "+{:.0}% Speed ({})",
            bonus * 100.0,
            format_category(category)
        ));
    }
    if bonuses.training_speed != 1.0 {
        lines.push(format!(
            "{:.0}% faster training",
            (1.0 - bonuses.training_speed) * 100.0
        ));
    }
    lines
}

fn leader_card(
    ui: &mut egui::Ui,
    leader: &LeaderDef,
    portrait: Option<egui::TextureId>,
    is_selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(CARD_SIZE, egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter();
    theme::paint_card(painter, rect, response.hovered(), is_selected);
    let inner = rect.shrink(20.0);

    // Portrait medallion on the left, name and title beside it.
    let medallion = pos2(
        inner.left() + PORTRAIT_RADIUS + 6.0,
        inner.top() + PORTRAIT_RADIUS + 6.0,
    );
    theme::paint_medallion(
        painter,
        medallion,
        PORTRAIT_RADIUS,
        portrait,
        response.hovered(),
    );
    let text_left = medallion.x + PORTRAIT_RADIUS + 18.0;
    let mut y = inner.top() + 8.0;

    let name = theme::display_galley(ui, &leader.name, 24.0, 1.5, palette::GOLD_BRIGHT);
    let height = name.size().y;
    painter.galley(pos2(text_left, y), name, palette::GOLD_BRIGHT);
    y += height;

    if !leader.title.is_empty() {
        painter.text(
            pos2(text_left, y),
            egui::Align2::LEFT_TOP,
            &leader.title,
            FontId::proportional(14.0),
            palette::GOLD,
        );
    }
    y = y.max(medallion.y + PORTRAIT_RADIUS + 10.0);

    y += 6.0;
    painter.line_segment(
        [pos2(inner.left(), y), pos2(inner.right(), y)],
        egui::Stroke::new(1.0, palette::GOLD_DIM),
    );
    theme::paint_diamond(painter, pos2(inner.center().x, y), 3.5, palette::GOLD);
    y += 14.0;

    let description = theme::wrapped_galley(
        ui,
        &leader.description,
        FontId::proportional(12.5),
        palette::PARCHMENT,
        inner.width(),
        3,
    );
    let height = description.size().y;
    painter.galley(pos2(inner.left(), y), description, palette::PARCHMENT);
    y += height + 14.0;

    let traits: Vec<String> = leader
        .passive_traits
        .iter()
        .map(|t| t.to_string())
        .collect();
    for (label, lines) in [
        ("Military Bonuses", bonus_lines(leader)),
        ("Passive Traits", traits),
    ] {
        if lines.is_empty() {
            continue;
        }
        let heading = theme::display_galley(ui, label, 12.0, 1.0, palette::PARCHMENT_DIM);
        let height = heading.size().y;
        painter.galley(pos2(inner.left(), y), heading, palette::PARCHMENT_DIM);
        y += height + 4.0;
        for line in lines {
            theme::paint_diamond(
                painter,
                pos2(inner.left() + 4.0, y + 7.0),
                2.5,
                palette::GOLD_DIM,
            );
            painter.text(
                pos2(inner.left() + 14.0, y),
                egui::Align2::LEFT_TOP,
                line,
                FontId::proportional(12.0),
                palette::BONUS,
            );
            y += 16.0;
        }
        y += 8.0;
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn format_category(category: &UnitCategory) -> &'static str {
    match category {
        UnitCategory::Infantry => "Infantry",
        UnitCategory::Cavalry => "Cavalry",
        UnitCategory::Ranged => "Ranged",
        UnitCategory::Siege => "Siege",
        UnitCategory::Naval => "Naval",
        UnitCategory::Citizen => "Citizen",
    }
}
