//! The player's two limits, in a small strip at the top right: population
//! (of the cap their houses, age and research allow) and cities (of the
//! number they may found). Each turns red when it is reached.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{vec2, Align2, Color32, FontId};
use shared::{BuildingType, EntityType, PlayerSnapshot, WorldSnapshot};

use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::session::SimSession;

/// Height of a count, and the room its icon takes before the number.
const HEIGHT: f32 = 24.0;
const ICON: f32 = 24.0;

/// How many cities `player` has (town centers, founded or going up) and how
/// many they may have.
pub fn cities(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
) -> Option<(usize, usize)> {
    let info = session.info.as_ref()?;
    let limit = info.modifiers(player, snapshot).city_limit() as usize;
    let towns = snapshot
        .entities
        .iter()
        .filter(|e| {
            e.owner == Some(player.id)
                && e.entity_type == EntityType::Building(BuildingType::TownCenter)
        })
        .count();
    Some((towns, limit))
}

pub fn ui_limits_panel(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    settings: Res<crate::settings::Settings>,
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
    let at_cap = player.population >= player.population_cap;
    let cities = cities(&session, snapshot, player);

    egui::Area::new(egui::Id::new("limits_panel"))
        // Top right, beside the leave-full-screen button; below the debug
        // window's title bar when that is shown.
        .anchor(
            Align2::RIGHT_TOP,
            [
                -10.0 - super::fullscreen::corner_room(),
                if settings.show_debug { 46.0 } else { 10.0 },
            ],
        )
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.horizontal(|ui| {
                    cell(
                        ui,
                        |painter, at, colour| theme::paint_population_glyph(painter, at, colour),
                        player.population as usize,
                        player.population_cap as usize,
                    )
                    .on_hover_ui(|ui| {
                        title(ui, "Population");
                        line(
                            ui,
                            &format!("{} of {}", player.population, player.population_cap),
                        );
                        if at_cap {
                            warning(
                                ui,
                                "Population cap reached. Advance to the next age, or research Military at a library, to raise it.",
                            );
                        }
                    });
                    if let Some((towns, limit)) = cities {
                        separator(ui);
                        cell(
                            ui,
                            |painter, at, colour| theme::paint_city_glyph(painter, at, colour),
                            towns,
                            limit,
                        )
                        .on_hover_ui(|ui| {
                            title(ui, "Cities");
                            line(ui, &format!("{towns} of {limit}"));
                            if towns >= limit {
                                warning(
                                    ui,
                                    "At the city limit. Civic research at a library raises it.",
                                );
                            } else {
                                line(
                                    ui,
                                    "Citizens found a city by building a town center anywhere inside your borders.",
                                );
                            }
                        });
                    }
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

/// One count: an icon, then "used/limit", red once the limit is reached.
fn cell(
    ui: &mut egui::Ui,
    icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
    used: usize,
    limit: usize,
) -> egui::Response {
    let full = used >= limit;
    let colour = if full {
        palette::DANGER
    } else {
        palette::PARCHMENT
    };
    let value = theme::display_galley(ui, &used.to_string(), 15.0, 0.5, colour);
    let of = ui.painter().layout_no_wrap(
        format!("/{limit}"),
        FontId::proportional(11.5),
        palette::PARCHMENT_DIM,
    );
    let width = ICON + value.size().x + 2.0 + of.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), egui::Sense::hover());
    let painter = ui.painter();
    icon(painter, rect.left_center() + vec2(9.0, 0.0), colour);
    let value_size = value.size();
    painter.galley(
        rect.left_center() + vec2(ICON, -value_size.y / 2.0),
        value,
        colour,
    );
    painter.galley(
        rect.left_center() + vec2(ICON + value_size.x + 2.0, 1.0 - of.size().y / 2.0),
        of,
        palette::PARCHMENT_DIM,
    );
    response
}

fn separator(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, HEIGHT - 6.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.0, palette::GOLD.gamma_multiply(0.35));
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .color(palette::GOLD_BRIGHT)
            .strong(),
    );
}

fn line(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .color(palette::PARCHMENT)
            .size(12.0),
    );
}

fn warning(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(palette::DANGER).size(12.0));
}
