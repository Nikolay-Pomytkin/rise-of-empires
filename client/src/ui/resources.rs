//! Resource bar driven by the latest sim snapshot.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use crate::game_state::GameSetupData;
use crate::input::SelectionState;
use crate::session::SimSession;

const PANEL_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(20, 20, 30, 230);

pub fn ui_resources_panel(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    setup: Res<GameSetupData>,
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
        .map(|setup| setup.empire.0.as_str())
        .unwrap_or("skirmish");

    egui::Area::new(egui::Id::new("resources_area"))
        .fixed_pos(egui::pos2(10.0, 10.0))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(PANEL_BG)
                .corner_radius(4.0)
                .inner_margin(8.0)
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 60, 80)))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Food {}   Wood {}   Gold {}   Stone {}",
                            player.resources.food,
                            player.resources.wood,
                            player.resources.gold,
                            player.resources.stone
                        ))
                        .color(egui::Color32::from_rgb(235, 230, 210)),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{empire}  ·  pop {}/{}  ·  tick {}  ·  {} Hz",
                            player.population,
                            player.population_cap,
                            snapshot.tick,
                            session.tick_rate
                        ))
                        .size(12.0)
                        .color(egui::Color32::from_rgb(180, 190, 210)),
                    );
                });
        });
}
