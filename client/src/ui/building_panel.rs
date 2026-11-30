//! Building placement panel
//!
//! Bottom-left build bar and the "placing" prompt.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{vec2, Align2, Color32, FontId, Stroke};
use shared::BuildingType;

use super::theme::{self, palette};
use crate::input::BuildingPlacementState;

const TILE_SIZE: egui::Vec2 = egui::vec2(122.0, 52.0);

/// (building, name, short cost, tooltip)
const BUILDINGS: [(BuildingType, &str, &str, &str); 2] = [
    (
        BuildingType::TownCenter,
        "Town Center",
        "400 wood · 200 stone",
        "Town Center\n400 Wood, 200 Stone\nRaises the population cap",
    ),
    (
        BuildingType::Barracks,
        "Barracks",
        "200 wood · 100 stone",
        "Barracks\n200 Wood, 100 Stone\nTrains soldiers",
    ),
];

pub fn ui_building_panel(
    mut contexts: EguiContexts,
    mut placement: ResMut<BuildingPlacementState>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    egui::Area::new(egui::Id::new("building_panel"))
        .anchor(Align2::LEFT_BOTTOM, [10.0, -10.0])
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let label = theme::display_galley(ui, "Build", 14.0, 1.5, palette::GOLD);
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(label.size().x + 6.0, TILE_SIZE.y),
                        egui::Sense::hover(),
                    );
                    ui.painter().galley(
                        rect.left_center() - vec2(0.0, label.size().y / 2.0),
                        label,
                        palette::GOLD,
                    );

                    for (building, name, cost, tooltip) in BUILDINGS {
                        let selected = placement.placing == Some(building);
                        if build_tile(ui, name, cost, selected, false)
                            .on_hover_text(tooltip)
                            .clicked()
                        {
                            placement.placing = if selected { None } else { Some(building) };
                        }
                    }

                    if placement.placing.is_some()
                        && build_tile(ui, "Cancel", "Esc", false, true)
                            .on_hover_text("Cancel placement (Esc)")
                            .clicked()
                    {
                        placement.placing = None;
                    }
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });

    // Placement prompt
    if let Some(building) = placement.placing {
        let name = BUILDINGS
            .iter()
            .find(|(b, ..)| *b == building)
            .map_or("building", |(_, name, ..)| *name);
        egui::Area::new(egui::Id::new("placement_indicator"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -96.0])
            .show(ctx, |ui| {
                let panel = theme::hud_frame().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let title = theme::display_galley(
                            ui,
                            &format!("Placing {name}"),
                            15.0,
                            1.0,
                            palette::GOLD_BRIGHT,
                        );
                        let (rect, _) = ui.allocate_exact_size(title.size(), egui::Sense::hover());
                        ui.painter().galley(rect.min, title, palette::GOLD_BRIGHT);
                        ui.label(
                            egui::RichText::new("Click to place · Esc to cancel")
                                .size(11.5)
                                .color(palette::PARCHMENT_DIM),
                        );
                    });
                });
                theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
            });
    }
}

/// A two-line build tile: name in the display font, cost underneath.
fn build_tile(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    selected: bool,
    cancel: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(TILE_SIZE, egui::Sense::click());
    let hovered = response.hovered();
    let painter = ui.painter();

    let accent = if cancel {
        palette::DANGER
    } else {
        palette::GOLD
    };
    let fill = match (selected, hovered) {
        (true, _) => palette::CARD_SELECTED,
        (false, true) => palette::BUTTON_HOVER,
        (false, false) => palette::BUTTON,
    };
    let border = if selected || hovered {
        accent
    } else {
        palette::GOLD_DIM
    };
    if selected {
        painter.rect_stroke(
            rect.expand(2.0),
            3.0,
            Stroke::new(
                2.0,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 50),
            ),
            egui::StrokeKind::Outside,
        );
    }
    painter.rect(
        rect,
        2.0,
        fill,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    let title_color = if cancel {
        palette::DANGER
    } else if selected || hovered {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    };
    let galley = theme::display_galley(ui, title, 13.0, 0.8, title_color);
    painter.galley(
        rect.center_top() + vec2(-galley.size().x / 2.0, 9.0),
        galley,
        title_color,
    );
    painter.text(
        rect.center_bottom() - vec2(0.0, 9.0),
        Align2::CENTER_BOTTOM,
        subtitle,
        FontId::proportional(11.0),
        palette::PARCHMENT_DIM,
    );

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
