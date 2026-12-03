//! Resource bar driven by the latest sim snapshot.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::vec2;
use shared::{BuildingType, ResourceType};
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
    // The buildings that raise each resource's storage, for the tooltip:
    // "Granary +300, Town Center +500".
    let storehouses = |resource: ResourceType| -> String {
        let Some(info) = session.info.as_ref() else {
            return String::new();
        };
        let mut defs: Vec<_> = BuildingType::ALL
            .into_iter()
            .filter_map(|b| info.building_def(b))
            .filter(|def| def.storage.get(resource) > 0)
            .collect();
        // The resource's own storehouse before the town center.
        defs.sort_by_key(|def| def.building_type == BuildingType::TownCenter);
        let mut parts: Vec<String> = defs
            .iter()
            .map(|def| format!("{} +{}", def.name, def.storage.get(resource)))
            .collect();
        parts.push("Commerce research".to_owned());
        parts.join(", ")
    };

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

                for resource in ResourceType::ALL {
                    let amount = resources.get(resource);
                    let limit = player.storage.get(resource);
                    let rate = player.income.get(resource);
                    let full = amount >= limit;
                    let response = row(
                        ui,
                        |painter, at| theme::paint_resource_glyph(painter, at, resource),
                        &amount.to_string(),
                        &format!("/{limit}"),
                        &format!("+{rate}/min"),
                        if full {
                            palette::DANGER
                        } else {
                            palette::PARCHMENT
                        },
                    );
                    let more = storehouses(resource);
                    response.on_hover_ui(|ui| {
                        tooltip_title(ui, resource_name(resource));
                        tooltip_line(ui, &format!("{amount} stored of {limit}"));
                        tooltip_line(ui, &format!("+{rate} per minute from your workers"));
                        if full {
                            ui.label(
                                egui::RichText::new("Storage full: anything more is lost.")
                                    .color(palette::DANGER)
                                    .size(12.0),
                            );
                        }
                        if !more.is_empty() {
                            tooltip_line(ui, &format!("Store more with: {more}"));
                        }
                    });
                }
                row(
                    ui,
                    |painter, at| theme::paint_population_glyph(painter, at, palette::PARCHMENT),
                    &player.population.to_string(),
                    &format!("/{}", player.population_cap),
                    "",
                    if at_cap {
                        palette::DANGER
                    } else {
                        palette::PARCHMENT
                    },
                )
                .on_hover_ui(|ui| {
                    tooltip_title(ui, "Population");
                    tooltip_line(
                        ui,
                        &format!("{} of {}", player.population, player.population_cap),
                    );
                    if at_cap {
                        ui.label(
                            egui::RichText::new(
                                "Population cap reached. Advance to the next age, or research Military at a library, to raise it.",
                            )
                            .color(palette::DANGER)
                            .size(12.0),
                        );
                    }
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
            // Where the panel ends, for the event log under it.
            let bottom = panel.response.rect.bottom();
            ui.ctx()
                .data_mut(|data| data.insert_temp(egui::Id::new(PANEL_BOTTOM), bottom));
        });
}

/// The key the panel's bottom edge is kept under in egui's memory.
pub const PANEL_BOTTOM: &str = "resources_panel_bottom";

const PANEL_WIDTH: f32 = 172.0;

fn resource_name(resource: ResourceType) -> &'static str {
    match resource {
        ResourceType::Food => "Food",
        ResourceType::Wood => "Wood",
        ResourceType::Stone => "Stone",
        ResourceType::Gold => "Gold",
        ResourceType::Knowledge => "Knowledge",
    }
}

fn tooltip_title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .color(palette::GOLD_BRIGHT)
            .strong(),
    );
}

fn tooltip_line(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .color(palette::PARCHMENT)
            .size(12.0),
    );
}

/// One line: an icon, the amount and its limit, and the rate on the right.
/// Words are left to the tooltip.
fn row(
    ui: &mut egui::Ui,
    icon: impl FnOnce(&egui::Painter, egui::Pos2),
    value: &str,
    limit: &str,
    rate: &str,
    color: egui::Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(PANEL_WIDTH, 24.0), egui::Sense::hover());
    let painter = ui.painter();
    icon(painter, rect.left_center() + vec2(10.0, 0.0));
    let galley = theme::display_galley(ui, value, 16.0, 0.5, color);
    let value_width = galley.size().x;
    painter.galley(
        rect.left_center() + vec2(28.0, -galley.size().y / 2.0),
        galley,
        color,
    );
    painter.text(
        rect.left_center() + vec2(30.0 + value_width, 1.0),
        egui::Align2::LEFT_CENTER,
        limit,
        egui::FontId::proportional(11.0),
        palette::PARCHMENT_DIM,
    );
    painter.text(
        rect.right_center(),
        egui::Align2::RIGHT_CENTER,
        rate,
        egui::FontId::proportional(11.0),
        // Green while something is coming in.
        if rate.starts_with("+0/") {
            palette::PARCHMENT_DIM
        } else {
            palette::BONUS
        },
    );
    response
}
