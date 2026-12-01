//! Resource bar driven by the latest sim snapshot.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::vec2;
use shared::ResourceType;
use sim::EmpireData;

use super::theme::{self, palette};
use crate::game_state::GameSetupData;
use crate::input::SelectionState;
use crate::session::SimSession;

pub fn ui_resources_panel(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    setup: Res<GameSetupData>,
    empire_data: Res<EmpireData>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Some(player) = snapshot
        .players
        .iter()
        .find(|player| player.id == selection.active_player)
    else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    let empire = setup
        .player_setup
        .as_ref()
        .and_then(|setup| empire_data.get_empire(&setup.empire))
        .map_or("Skirmish", |empire| empire.name.as_str());
    let resources = &player.resources;

    let at_cap = player.population >= player.population_cap;
    egui::Area::new(egui::Id::new("resources_area"))
        .fixed_pos(egui::pos2(10.0, 10.0))
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.set_width(PANEL_WIDTH);
                let label = theme::display_galley(ui, empire, 13.0, 1.0, palette::GOLD);
                let (rect, _) = ui.allocate_exact_size(label.size(), egui::Sense::hover());
                ui.painter().galley(rect.min, label, palette::GOLD);
                ui.add_space(4.0);

                for (resource, name, amount) in [
                    (ResourceType::Food, "Food", resources.food),
                    (ResourceType::Wood, "Wood", resources.wood),
                    (ResourceType::Stone, "Stone", resources.stone),
                ] {
                    row(
                        ui,
                        |painter, at| theme::paint_resource_glyph(painter, at, resource),
                        &amount.to_string(),
                        name,
                        palette::PARCHMENT,
                    )
                    .on_hover_text(name);
                }
                row(
                    ui,
                    |painter, at| theme::paint_population_glyph(painter, at, palette::PARCHMENT),
                    &format!("{}/{}", player.population, player.population_cap),
                    "Pop",
                    if at_cap {
                        palette::DANGER
                    } else {
                        palette::PARCHMENT
                    },
                )
                .on_hover_text(if at_cap {
                    "Population cap reached. Build a Town Center to raise it."
                } else {
                    "Population / population cap"
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

const PANEL_WIDTH: f32 = 132.0;

/// One line: an icon, the amount, and a quiet label on the right.
fn row(
    ui: &mut egui::Ui,
    icon: impl FnOnce(&egui::Painter, egui::Pos2),
    value: &str,
    label: &str,
    color: egui::Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(PANEL_WIDTH, 24.0), egui::Sense::hover());
    let painter = ui.painter();
    icon(painter, rect.left_center() + vec2(10.0, 0.0));
    let galley = theme::display_galley(ui, value, 16.0, 0.5, color);
    painter.galley(
        rect.left_center() + vec2(28.0, -galley.size().y / 2.0),
        galley,
        color,
    );
    painter.text(
        rect.right_center(),
        egui::Align2::RIGHT_CENTER,
        label,
        egui::FontId::proportional(11.0),
        palette::PARCHMENT_DIM,
    );
    response
}
