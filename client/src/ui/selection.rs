//! Selection panel fed by snapshot fields, not sim components.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, FontId, Rect};
use shared::{EntitySnapshot, EntityType};

use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::session::SimSession;

const WIDTH: f32 = 250.0;
const MAX_ROWS: usize = 6;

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

    let selected: Vec<&EntitySnapshot> = selection
        .selected
        .iter()
        .filter_map(|id| snapshot.entities.iter().find(|entity| entity.id == *id))
        .collect();
    if selected.is_empty() {
        return;
    }

    egui::Area::new(egui::Id::new("selection_panel"))
        .anchor(Align2::RIGHT_BOTTOM, [-10.0, -10.0])
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                let title = match selected.as_slice() {
                    [one] => kind_label(one.entity_type).to_owned(),
                    many => format!("{} Selected", many.len()),
                };
                let galley = theme::display_galley(ui, &title, 16.0, 1.0, palette::GOLD_BRIGHT);
                let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                ui.painter().galley(rect.min, galley, palette::GOLD_BRIGHT);
                ui.add_space(2.0);

                for entity in selected.iter().take(MAX_ROWS) {
                    entity_row(ui, entity);
                }
                if selected.len() > MAX_ROWS {
                    ui.label(
                        egui::RichText::new(format!("+{} more", selected.len() - MAX_ROWS))
                            .size(11.5)
                            .color(palette::PARCHMENT_DIM),
                    );
                }

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Right click: move or gather · Drag: box select")
                        .size(11.0)
                        .color(palette::PARCHMENT_DIM),
                );
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

/// One line per selected entity: name on the left, status on the right.
fn entity_row(ui: &mut egui::Ui, entity: &EntitySnapshot) {
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, 20.0), egui::Sense::hover());
    let painter = ui.painter();
    let y = rect.center().y;
    painter.text(
        pos2(rect.left(), y),
        Align2::LEFT_CENTER,
        format!("{} #{}", kind_label(entity.entity_type), entity.id.0),
        FontId::proportional(13.0),
        palette::PARCHMENT,
    );

    let status = FontId::proportional(11.5);
    if let Some(remaining) = entity.resource_remaining {
        painter.text(
            pos2(rect.right(), y),
            Align2::RIGHT_CENTER,
            format!("{remaining} left"),
            status,
            palette::PARCHMENT_DIM,
        );
    } else if let Some((current, max)) = entity.health {
        let meter = Rect::from_min_size(pos2(rect.right() - 90.0, y - 3.0), vec2(90.0, 6.0));
        theme::paint_meter(painter, meter, current as f32 / max.max(1) as f32);
        if let Some(gatherer) = entity
            .gatherer_state
            .as_ref()
            .filter(|gatherer| gatherer.carry_amount > 0)
        {
            painter.text(
                pos2(meter.left() - 8.0, y),
                Align2::RIGHT_CENTER,
                format!("{} {:?}", gatherer.carry_amount, gatherer.carrying),
                status,
                palette::BONUS,
            );
        }
    }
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
