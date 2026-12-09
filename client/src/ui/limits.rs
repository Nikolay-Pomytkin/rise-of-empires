//! The player's two limits, in a small strip in the top right corner of the
//! screen: population (of the cap their houses, age and research allow) and
//! cities (of the number they may found). Each turns red when it is
//! reached. Then the rare resources they hold, each one's bonus under it. In a browser's full screen the strip's end is where the button
//! that leaves it is drawn (`fullscreen`).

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
/// Between the last separator and the leave-full-screen button's square.
const BEFORE_BUTTON: f32 = 7.0;

/// The key the panel's bottom edge is kept under in egui's memory, for the
/// debug window under it.
pub const PANEL_BOTTOM: &str = "limits_panel_bottom";

/// The key the bottom of what is stacked under the strip (the goals panel
/// or the pin tracker, if up; else the strip itself) is kept under this
/// frame, for the plaques drawn below it (hints, the tutorial's step).
const COLUMN_BOTTOM: &str = "right_column_bottom";

/// Note that something stacked under the strip reaches down to `bottom`.
pub fn column_reaches(ctx: &egui::Context, bottom: f32) {
    let id = egui::Id::new(COLUMN_BOTTOM);
    ctx.data_mut(|data| {
        let lowest = data.get_temp::<f32>(id).unwrap_or(0.0).max(bottom);
        data.insert_temp(id, lowest);
    });
}

/// Where a plaque in the top right corner goes: `at` from the top, or
/// under whatever is stacked under the strip if that reaches lower.
pub fn below_column(ctx: &egui::Context, at: f32) -> f32 {
    let bottom = ctx.data(|data| data.get_temp::<f32>(egui::Id::new(COLUMN_BOTTOM)));
    bottom.map_or(at, |bottom| at.max(bottom + 8.0))
}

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
    mut goals: ResMut<super::goals_panel::GoalsPanel>,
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

    // The leave-full-screen button is drawn over the panel's end, so the
    // panel reaches the corner under it and keeps its counts clear of it.
    let button = super::fullscreen::corner_room();
    let mut frame = theme::hud_corner_frame();
    if button > 0.0 {
        frame.inner_margin.right = 0;
    }

    egui::Area::new(egui::Id::new("limits_panel"))
        // Right in the top right corner, with no border along the screen's
        // edges.
        .anchor(Align2::RIGHT_TOP, [0.0, 0.0])
        .show(ctx, |ui| {
            let panel = frame.show(ui, |ui| {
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
                    separator(ui);
                    rares_cell(ui, &session, player);
                    if let Some(info) = session.info.as_ref().filter(|i| !i.goals().is_empty()) {
                        separator(ui);
                        let reached = info
                            .goals()
                            .iter()
                            .filter(|goal| player.goals.contains(&goal.id))
                            .count();
                        let cell = goals_cell(ui, reached, info.goals().len(), goals.open);
                        if cell.clicked() {
                            goals.open = !goals.open;
                        }
                    }
                    if button > 0.0 {
                        separator(ui);
                        ui.add_space(BEFORE_BUTTON + button - ui.spacing().item_spacing.x);
                    }
                });
            });
            theme::paint_corner_border(ui.painter(), panel.response.rect, egui::Align::Max);
            let bottom = panel.response.rect.bottom();
            ui.ctx().data_mut(|data| {
                data.insert_temp(egui::Id::new(PANEL_BOTTOM), bottom);
                // The column starts over every frame at the strip.
                data.insert_temp(egui::Id::new(COLUMN_BOTTOM), bottom);
            });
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

/// The rare resources `player` holds: how many, and each with what it
/// gives under the pointer.
fn rares_cell(ui: &mut egui::Ui, session: &SimSession, player: &PlayerSnapshot) {
    let colour = if player.rares.is_empty() {
        palette::PARCHMENT_DIM
    } else {
        palette::PARCHMENT
    };
    let value = theme::display_galley(ui, &player.rares.len().to_string(), 15.0, 0.5, colour);
    let width = ICON + value.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), egui::Sense::hover());
    let painter = ui.painter();
    paint_gem(painter, rect.left_center() + vec2(9.0, 0.0), colour);
    let value_size = value.size();
    painter.galley(
        rect.left_center() + vec2(ICON, -value_size.y / 2.0),
        value,
        colour,
    );
    response.on_hover_ui(|ui| {
        title(ui, "Rare resources");
        let Some(info) = session.info.as_ref() else {
            return;
        };
        if player.rares.is_empty() {
            line(
                ui,
                "None yet. Train merchants at a market and right-click a rare resource with them: while one is camped there, you hold it.",
            );
            return;
        }
        for &rare in &player.rares {
            let Some(def) = info.rare_def(rare) else {
                continue;
            };
            ui.label(
                egui::RichText::new(&def.name)
                    .color(palette::GOLD)
                    .size(12.5),
            );
            for effect in &def.effects {
                if let Some(text) = effect.describe() {
                    line(ui, &format!("• {text}"));
                }
            }
        }
    });
}

/// The goals reached, of all the match's: opens the goals panel.
fn goals_cell(ui: &mut egui::Ui, reached: usize, all: usize, open: bool) -> egui::Response {
    let colour = if open {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    };
    let value = theme::display_galley(ui, &reached.to_string(), 15.0, 0.5, colour);
    let of = ui.painter().layout_no_wrap(
        format!("/{all}"),
        FontId::proportional(11.5),
        palette::PARCHMENT_DIM,
    );
    let width = ICON + value.size().x + 2.0 + of.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), egui::Sense::click());
    let painter = ui.painter();
    paint_flag(painter, rect.left_center() + vec2(9.0, 0.0), colour);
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
    response.on_hover_ui(|ui| {
        title(ui, "Goals");
        line(ui, &format!("{reached} of {all} reached"));
        line(
            ui,
            &format!(
                "Click, or press {}, for the list.",
                super::goals_panel::GOALS_KEY.1
            ),
        );
    })
}

/// A pennant on a pole: the goals' glyph.
fn paint_flag(painter: &egui::Painter, at: egui::Pos2, colour: Color32) {
    let stroke = egui::Stroke::new(1.5_f32, colour);
    painter.line_segment([at + vec2(-5.0, -7.0), at + vec2(-5.0, 7.0)], stroke);
    painter.add(egui::Shape::convex_polygon(
        vec![
            at + vec2(-5.0, -7.0),
            at + vec2(6.0, -3.5),
            at + vec2(-5.0, 0.0),
        ],
        colour.gamma_multiply(0.35),
        stroke,
    ));
}

/// A cut gem: the rare resources' glyph.
fn paint_gem(painter: &egui::Painter, at: egui::Pos2, colour: Color32) {
    let points = vec![
        at + vec2(-7.0, -2.5),
        at + vec2(-3.5, -6.0),
        at + vec2(3.5, -6.0),
        at + vec2(7.0, -2.5),
        at + vec2(0.0, 7.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        points,
        colour.gamma_multiply(0.35),
        egui::Stroke::new(1.5_f32, colour),
    ));
    painter.line_segment(
        [at + vec2(-7.0, -2.5), at + vec2(7.0, -2.5)],
        egui::Stroke::new(1.0_f32, colour),
    );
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
