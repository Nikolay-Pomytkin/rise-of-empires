//! Building placement panel
//!
//! Build commands in the command bar's left section, and the "placing" prompt.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{vec2, Align2, Color32, FontId, Rect, Stroke};
use shared::BuildingType;

use super::theme::{self, palette};
use super::TechPanelState;
use crate::input::BuildingPlacementState;

const TILE_SIZE: egui::Vec2 = egui::vec2(122.0, 52.0);
const TECH_BUTTON: egui::Vec2 = egui::vec2(132.0, 24.0);
/// Inset of the section's contents from its well.
const WELL_MARGIN: egui::Vec2 = egui::vec2(14.0, 10.0);

/// (building, name, what it's for). Costs come from the shared placement
/// rules, so the buttons always match what the sim charges.
const BUILDINGS: [(BuildingType, &str, &str); 2] = [
    (
        BuildingType::TownCenter,
        "Town Center",
        "Raises the population cap",
    ),
    (BuildingType::Barracks, "Barracks", "Trains soldiers"),
];

/// "400 wood · 200 stone"
fn cost_label(building: BuildingType) -> String {
    let cost = building.cost();
    [
        (cost.food, "food"),
        (cost.wood, "wood"),
        (cost.gold, "gold"),
        (cost.stone, "stone"),
    ]
    .into_iter()
    .filter(|(amount, _)| *amount > 0)
    .map(|(amount, name)| format!("{amount} {name}"))
    .collect::<Vec<_>>()
    .join(" · ")
}

pub fn ui_building_panel(
    mut contexts: EguiContexts,
    mut placement: ResMut<BuildingPlacementState>,
    mut tech_panel: ResMut<TechPanelState>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let well = super::left_well(ctx);

    egui::Area::new(egui::Id::new("building_panel"))
        .fixed_pos(well.min + vec2(WELL_MARGIN.x, WELL_MARGIN.y))
        .show(ctx, |ui| {
            ui.set_clip_rect(well.shrink(1.0));
            let width = well.width() - 2.0 * WELL_MARGIN.x;
            ui.set_width(width);

            // Section title on the left, the technologies toggle on the right.
            let (header, _) = ui.allocate_exact_size(vec2(width, 24.0), egui::Sense::hover());
            let label = theme::display_galley(ui, "Build", 15.0, 1.5, palette::GOLD);
            ui.painter().galley(
                header.left_center() - vec2(0.0, label.size().y / 2.0),
                label,
                palette::GOLD,
            );
            let toggle_rect =
                Rect::from_min_size(header.right_top() - vec2(TECH_BUTTON.x, 0.0), TECH_BUTTON);
            let toggle = ui
                .scope_builder(egui::UiBuilder::new().max_rect(toggle_rect), |ui| {
                    if tech_panel.open {
                        theme::atlas_button_primary(ui, "Technologies", TECH_BUTTON, true)
                    } else {
                        theme::atlas_button(ui, "Technologies", TECH_BUTTON, true)
                    }
                })
                .inner;
            if toggle
                .on_hover_text("Ages and researched technologies")
                .clicked()
            {
                tech_panel.open = !tech_panel.open;
            }
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (building, name, purpose) in BUILDINGS {
                    let cost = cost_label(building);
                    let tooltip = format!("{name}\n{cost}\n{purpose}");
                    let selected = placement.placing == Some(building);
                    if build_tile(ui, name, &cost, selected, false)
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
            ui.add_space(8.0);

            let hint = if placement.placing.is_some() {
                "Click the map to place it · Esc to cancel"
            } else {
                "Choose a building, then click the map to place it"
            };
            ui.label(
                egui::RichText::new(hint)
                    .size(11.5)
                    .color(palette::PARCHMENT_DIM),
            );
        });

    // Placement prompt
    if let Some(building) = placement.placing {
        let name = BUILDINGS
            .iter()
            .find(|(b, ..)| *b == building)
            .map_or("building", |(_, name, ..)| *name);
        egui::Area::new(egui::Id::new("placement_indicator"))
            .anchor(
                Align2::CENTER_BOTTOM,
                [0.0, -(super::MINIMAP_FOOTPRINT + 8.0)],
            )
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
                        let (hint, color) = match placement.blocked {
                            Some(reason) => (reason, palette::DANGER),
                            None => ("Click to place · Esc to cancel", palette::PARCHMENT_DIM),
                        };
                        ui.label(egui::RichText::new(hint).size(11.5).color(color));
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
