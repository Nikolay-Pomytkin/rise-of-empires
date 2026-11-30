//! Resource bar driven by the latest sim snapshot.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::vec2;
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

    egui::Area::new(egui::Id::new("resources_area"))
        .fixed_pos(egui::pos2(10.0, 10.0))
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (name, amount, color) in [
                        ("Food", resources.food, palette::FOOD),
                        ("Wood", resources.wood, palette::WOOD),
                        ("Gold", resources.gold, palette::GOLD_ORE),
                        ("Stone", resources.stone, palette::STONE),
                    ] {
                        resource_chip(ui, name, amount, color);
                        ui.add_space(10.0);
                    }
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let label = theme::display_galley(ui, empire, 13.0, 1.0, palette::GOLD);
                    let (rect, _) = ui.allocate_exact_size(label.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, label, palette::GOLD);

                    let (dot, _) = ui.allocate_exact_size(vec2(6.0, 14.0), egui::Sense::hover());
                    theme::paint_diamond(ui.painter(), dot.center(), 2.5, palette::GOLD_DIM);

                    let at_cap = player.population >= player.population_cap;
                    ui.label(
                        egui::RichText::new(format!(
                            "Population {}/{}",
                            player.population, player.population_cap
                        ))
                        .size(12.5)
                        .color(if at_cap {
                            palette::DANGER
                        } else {
                            palette::PARCHMENT
                        }),
                    )
                    .on_hover_text(if at_cap {
                        "Population cap reached. Build a Town Center to raise it."
                    } else {
                        "Current population / population cap"
                    });
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

/// Coin icon plus amount, with the resource name as a tooltip.
fn resource_chip(ui: &mut egui::Ui, name: &str, amount: u32, color: egui::Color32) {
    let (icon, icon_response) = ui.allocate_exact_size(vec2(16.0, 20.0), egui::Sense::hover());
    theme::paint_resource_icon(ui.painter(), icon.center(), color);
    let value = theme::display_galley(ui, &amount.to_string(), 17.0, 0.5, palette::PARCHMENT);
    let (rect, value_response) = ui.allocate_exact_size(value.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, value, palette::PARCHMENT);
    icon_response.union(value_response).on_hover_text(name);
}
