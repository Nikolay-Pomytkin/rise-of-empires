//! Selection panel fed by snapshot fields, not sim components.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use shared::EntityType;

use crate::input::SelectionState;
use crate::session::SimSession;

const PANEL_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(20, 20, 30, 230);

pub fn ui_selection_panel(
    mut contexts: EguiContexts,
    selection: Res<SelectionState>,
    session: NonSend<SimSession>,
) {
    if selection.is_empty() {
        return;
    }
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let screen = ctx.screen_rect();

    egui::Area::new(egui::Id::new("selection_panel"))
        .fixed_pos(egui::pos2(screen.width() - 280.0, screen.height() - 160.0))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(PANEL_BG)
                .corner_radius(4.0)
                .inner_margin(10.0)
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 60, 80)))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} selected", selection.selected.len()))
                            .strong()
                            .color(egui::Color32::from_rgb(255, 220, 150)),
                    );
                    for id in selection.selected.iter().take(6) {
                        let Some(entity) = snapshot.entities.iter().find(|entity| entity.id == *id)
                        else {
                            continue;
                        };
                        let health = entity
                            .health
                            .map(|(current, max)| format!("  {current}/{max}"))
                            .unwrap_or_default();
                        ui.label(format!(
                            "{} #{}  ({:.1}, {:.1}){health}",
                            kind_label(entity.entity_type),
                            entity.id.0,
                            entity.position[0],
                            entity.position[2]
                        ));
                    }
                    ui.label(
                        egui::RichText::new("Right click: move or gather. Drag: box select.")
                            .size(11.0)
                            .color(egui::Color32::from_rgb(160, 160, 170)),
                    );
                });
        });
}

fn kind_label(kind: EntityType) -> &'static str {
    match kind {
        EntityType::Unit(shared::UnitType::Villager) => "Villager",
        EntityType::Unit(shared::UnitType::Soldier) => "Soldier",
        EntityType::Building(shared::BuildingType::TownCenter) => "Town Center",
        EntityType::Building(shared::BuildingType::Barracks) => "Barracks",
        EntityType::ResourceNode(shared::ResourceType::Food) => "Food",
        EntityType::ResourceNode(shared::ResourceType::Wood) => "Wood",
        EntityType::ResourceNode(shared::ResourceType::Gold) => "Gold",
        EntityType::ResourceNode(shared::ResourceType::Stone) => "Stone",
    }
}
