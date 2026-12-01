//! The command card: the command bar's left section, which changes with the
//! selection, plus the "placing" prompt.
//!
//! - Citizens selected: the build menu.
//! - A town center or barracks: units to train.
//! - A library: the next age and the technologies available now.
//! - A building under construction or a workplace: what's going on there.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{vec2, Align2, Color32, FontId, Stroke};
use shared::{
    BuildingDef, BuildingType, EntityId, EntitySnapshot, EntityType, GameCommand, PlayerSnapshot,
    QueueKind, ResourceBundle, TechId, UnitType, WorldSnapshot,
};

use super::theme::{self, palette};
use crate::input::{BuildingPlacementState, SelectionState};
use crate::session::SimSession;

const TILE: egui::Vec2 = egui::vec2(126.0, 50.0);
const GAP: f32 = 6.0;
const COLUMNS: usize = 4;
/// Inset of the section's contents from its well.
const WELL_MARGIN: egui::Vec2 = egui::vec2(14.0, 10.0);

/// The build menu, in the order it is shown.
const BUILD_MENU: [BuildingType; 8] = [
    BuildingType::Farm,
    BuildingType::LumberCamp,
    BuildingType::Mine,
    BuildingType::Granary,
    BuildingType::LumberMill,
    BuildingType::Library,
    BuildingType::Barracks,
    BuildingType::TownCenter,
];

/// "400 wood · 200 stone"
pub fn cost_label(cost: &ResourceBundle) -> String {
    let parts: Vec<String> = [
        (cost.food, "food"),
        (cost.wood, "wood"),
        (cost.stone, "stone"),
    ]
    .into_iter()
    .filter(|(amount, _)| *amount > 0)
    .map(|(amount, name)| format!("{amount} {name}"))
    .collect();
    if parts.is_empty() {
        "Free".to_owned()
    } else {
        parts.join(" · ")
    }
}

/// What the card shows for the current selection.
enum Card {
    Build,
    Train {
        building: EntityId,
        units: Vec<UnitType>,
    },
    Research {
        library: EntityId,
    },
    Note {
        title: String,
        lines: Vec<String>,
    },
}

/// A clickable entry on the card.
struct Tile {
    title: String,
    subtitle: String,
    tooltip: String,
    enabled: bool,
    selected: bool,
}

pub fn ui_command_card(
    mut contexts: EguiContexts,
    mut placement: ResMut<BuildingPlacementState>,
    selection: Res<SelectionState>,
    mut session: NonSendMut<SimSession>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let well = super::left_well(ctx);
    let Some(snapshot) = session.current.clone() else {
        return;
    };
    let me = selection.active_player;
    let Some(player) = snapshot.players.iter().find(|p| p.id == me).cloned() else {
        return;
    };
    let card = choose_card(&snapshot, &selection, &session);
    // Leaving the citizens' build menu cancels placement.
    if !matches!(card, Card::Build) && placement.placing.is_some() {
        placement.placing = None;
    }

    let mut order: Option<GameCommand> = None;
    egui::Area::new(egui::Id::new("command_card"))
        .fixed_pos(well.min + WELL_MARGIN)
        .show(ctx, |ui| {
            ui.set_clip_rect(well.shrink(1.0));
            let width = well.width() - 2.0 * WELL_MARGIN.x;
            ui.set_width(width);

            match &card {
                Card::Build => {
                    heading(ui, "Build", width);
                    let tiles: Vec<(BuildingType, Tile)> = BUILD_MENU
                        .iter()
                        .filter_map(|&building| {
                            let def = session.runtime.as_ref()?.building_def(building)?;
                            Some((building, build_tile(def, &player, &placement)))
                        })
                        .collect();
                    if let Some(index) = tile_grid(ui, tiles.iter().map(|(_, t)| t)) {
                        let building = tiles[index].0;
                        placement.placing = if placement.placing == Some(building) {
                            None
                        } else {
                            Some(building)
                        };
                    }
                }
                Card::Train { building, units } => {
                    heading(ui, "Train", width);
                    let tiles: Vec<(UnitType, Tile)> = units
                        .iter()
                        .filter_map(|&unit| {
                            let def = session.runtime.as_ref()?.unit_def(unit)?;
                            let cost: ResourceBundle = def.cost.clone().into();
                            let room = player.population + def.population <= player.population_cap;
                            Some((
                                unit,
                                Tile {
                                    title: def.name.clone(),
                                    subtitle: cost_label(&cost),
                                    tooltip: if room {
                                        format!("Train a {} ({})", def.name, cost_label(&cost))
                                    } else {
                                        "Population cap reached: build a Town Center".to_owned()
                                    },
                                    enabled: room && player.resources.can_afford(&cost),
                                    selected: false,
                                },
                            ))
                        })
                        .collect();
                    if let Some(index) = tile_grid(ui, tiles.iter().map(|(_, t)| t)) {
                        order = Some(GameCommand::QueueUnit {
                            building: *building,
                            unit_type: tiles[index].0,
                        });
                    }
                }
                Card::Research { library } => {
                    heading(ui, "Research", width);
                    let tiles = research_tiles(&session, &snapshot, &player);
                    if tiles.is_empty() {
                        note_line(ui, "Everything available has been researched.");
                    }
                    if let Some(index) = tile_grid(ui, tiles.iter().map(|(_, t)| t)) {
                        order = Some(GameCommand::ResearchTech {
                            building: *library,
                            tech_id: TechId::new(tiles[index].0.clone()),
                        });
                    }
                }
                Card::Note { title, lines } => {
                    heading(ui, title, width);
                    for line in lines {
                        note_line(ui, line);
                    }
                }
            }
        });
    if let Some(order) = order {
        session.enqueue(order);
    }

    placement_prompt(ctx, &placement, &session);
}

fn choose_card(snapshot: &WorldSnapshot, selection: &SelectionState, session: &SimSession) -> Card {
    let mine: Vec<&EntitySnapshot> = selection
        .selected
        .iter()
        .filter_map(|id| snapshot.entities.iter().find(|e| e.id == *id))
        .filter(|e| e.owner == Some(selection.active_player))
        .collect();
    if mine
        .iter()
        .any(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
    {
        return Card::Build;
    }
    let [one] = mine[..] else {
        return Card::Note {
            title: "Commands".to_owned(),
            lines: vec![
                "Select citizens to build.".to_owned(),
                "Select a building to train or research.".to_owned(),
            ],
        };
    };
    let EntityType::Building(building) = one.entity_type else {
        return Card::Note {
            title: "Commands".to_owned(),
            lines: vec!["Right click to move.".to_owned()],
        };
    };
    let def: Option<&BuildingDef> = session
        .runtime
        .as_ref()
        .and_then(|runtime| runtime.building_def(building));
    let Some(def) = def else {
        return Card::Note {
            title: String::new(),
            lines: Vec::new(),
        };
    };
    if let Some(progress) = one.construction {
        return Card::Note {
            title: "Under Construction".to_owned(),
            lines: vec![
                format!("{:.0}% built.", progress * 100.0),
                "Right click it with citizens to help build.".to_owned(),
            ],
        };
    }
    if def.researches {
        return Card::Research { library: one.id };
    }
    if !def.trains.is_empty() {
        return Card::Train {
            building: one.id,
            units: def.trains.clone(),
        };
    }
    if let (Some(work), Some(place)) = (def.work, one.workplace.as_ref()) {
        return Card::Note {
            title: def.name.clone(),
            lines: vec![
                format!(
                    "{} of {} workers · {} {} per worker each minute{}.",
                    place.workers,
                    place.slots,
                    work.per_minute * (100 + place.city_boost) / 100,
                    resource_word(work.resource),
                    if place.city_boost > 0 {
                        format!(" (+{}% from this city)", place.city_boost)
                    } else {
                        String::new()
                    }
                ),
                "Right click it with citizens to put them to work.".to_owned(),
            ],
        };
    }
    Card::Note {
        title: def.name.clone(),
        lines: vec![def.description.clone()],
    }
}

fn resource_word(resource: shared::ResourceType) -> &'static str {
    match resource {
        shared::ResourceType::Food => "food",
        shared::ResourceType::Wood => "wood",
        shared::ResourceType::Stone => "stone",
    }
}

fn build_tile(
    def: &BuildingDef,
    player: &PlayerSnapshot,
    placement: &BuildingPlacementState,
) -> Tile {
    Tile {
        title: def.name.clone(),
        subtitle: cost_label(&def.cost),
        tooltip: format!(
            "{}\n{}\n{}",
            def.name,
            cost_label(&def.cost),
            def.description
        ),
        enabled: player.resources.can_afford(&def.cost),
        selected: placement.placing == Some(def.building_type),
    }
}

/// The next age, then every technology that can be researched now and isn't
/// already queued.
fn research_tiles(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
) -> Vec<(String, Tile)> {
    let Some(runtime) = session.runtime.as_ref() else {
        return Vec::new();
    };
    let tree = runtime.tech_tree();
    let queued: Vec<String> = snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player.id))
        .filter_map(|e| e.production_queue.as_ref())
        .flat_map(|queue| queue.items.iter())
        .filter_map(|item| match &item.kind {
            QueueKind::Research(id) => Some(id.clone()),
            QueueKind::Unit(_) => None,
        })
        .collect();
    let current = tree.get_age(&player.current_age.0).map_or(0, |a| a.order);

    let mut tiles = Vec::new();
    if let Some(age) = tree.ages.iter().find(|a| a.order == current + 1) {
        let cost: ResourceBundle = age.cost.clone().into();
        let waiting = queued.contains(&age.id);
        tiles.push((
            age.id.clone(),
            Tile {
                title: age.name.clone(),
                subtitle: if waiting {
                    "In progress".to_owned()
                } else {
                    cost_label(&cost)
                },
                tooltip: format!(
                    "Advance to the {}\n{}\nUnlocks new technologies",
                    age.name,
                    cost_label(&cost)
                ),
                enabled: !waiting && player.resources.can_afford(&cost),
                selected: waiting,
            },
        ));
    }
    for tech in &tree.techs {
        if !tree.can_research(&tech.id, &player.current_age.0, &player.researched_techs) {
            continue;
        }
        let cost: ResourceBundle = tech.cost.clone().into();
        let waiting = queued.contains(&tech.id);
        tiles.push((
            tech.id.clone(),
            Tile {
                title: tech.name.clone(),
                subtitle: if waiting {
                    "In progress".to_owned()
                } else {
                    cost_label(&cost)
                },
                tooltip: format!("{}\n{}\n{}", tech.name, cost_label(&cost), tech.description),
                enabled: !waiting && player.resources.can_afford(&cost),
                selected: waiting,
            },
        ));
    }
    tiles.truncate(2 * COLUMNS);
    tiles
}

fn heading(ui: &mut egui::Ui, title: &str, width: f32) {
    let galley = theme::display_galley(ui, title, 15.0, 1.5, palette::GOLD);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), egui::Sense::hover());
    ui.painter().galley(
        rect.left_center() - vec2(0.0, galley.size().y / 2.0),
        galley,
        palette::GOLD,
    );
    ui.add_space(2.0);
}

fn note_line(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(12.0)
            .color(palette::PARCHMENT_DIM),
    );
}

/// Tiles in rows of [`COLUMNS`]. Returns the index of the one clicked.
fn tile_grid<'a>(ui: &mut egui::Ui, tiles: impl Iterator<Item = &'a Tile>) -> Option<usize> {
    let mut clicked = None;
    let tiles: Vec<&Tile> = tiles.collect();
    for (row, chunk) in tiles.chunks(COLUMNS).enumerate() {
        if row > 0 {
            ui.add_space(GAP);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (col, tile) in chunk.iter().enumerate() {
                if paint_tile(ui, tile).clicked() && tile.enabled {
                    clicked = Some(row * COLUMNS + col);
                }
            }
        });
    }
    clicked
}

/// A two-line tile: name in the display font, cost underneath. Disabled
/// tiles (can't afford) are dimmed.
fn paint_tile(ui: &mut egui::Ui, tile: &Tile) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(TILE, egui::Sense::click());
    let hovered = response.hovered() && tile.enabled;
    let painter = ui.painter();
    let fill = match (tile.selected, hovered) {
        (true, _) => palette::CARD_SELECTED,
        (false, true) => palette::BUTTON_HOVER,
        (false, false) => palette::BUTTON,
    };
    let border = if tile.selected || hovered {
        palette::GOLD
    } else {
        palette::GOLD_DIM
    };
    if tile.selected {
        painter.rect_stroke(
            rect.expand(2.0),
            3.0,
            Stroke::new(2.0, Color32::from_rgba_unmultiplied(212, 176, 104, 50)),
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

    let title_color = match (tile.enabled, tile.selected || hovered) {
        (false, _) => palette::PARCHMENT_DIM,
        (true, true) => palette::GOLD_BRIGHT,
        (true, false) => palette::PARCHMENT,
    };
    let galley = theme::display_galley(ui, &tile.title, 11.5, 0.5, title_color);
    painter.galley(
        rect.center_top() + vec2(-galley.size().x.min(TILE.x - 8.0) / 2.0, 7.0),
        galley,
        title_color,
    );
    painter.text(
        rect.center_bottom() - vec2(0.0, 7.0),
        Align2::CENTER_BOTTOM,
        &tile.subtitle,
        FontId::proportional(10.0),
        if tile.enabled {
            palette::PARCHMENT_DIM
        } else {
            palette::DANGER.gamma_multiply(0.8)
        },
    );

    let response = response.on_hover_text(&tile.tooltip);
    if tile.enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// "Placing Farm", with why the spot under the cursor is refused, if it is.
fn placement_prompt(ctx: &egui::Context, placement: &BuildingPlacementState, session: &SimSession) {
    let Some(building) = placement.placing else {
        return;
    };
    let name = session
        .runtime
        .as_ref()
        .and_then(|runtime| runtime.building_def(building))
        .map_or("building".to_owned(), |def| def.name.clone());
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
                    let (hint, color) = match placement.blocked.as_deref() {
                        Some(reason) => (reason, palette::DANGER),
                        None => (
                            "Click to place · the selected citizens build it · Esc to cancel",
                            palette::PARCHMENT_DIM,
                        ),
                    };
                    ui.label(egui::RichText::new(hint).size(11.5).color(color));
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_labels_skip_zeroes() {
        assert_eq!(
            cost_label(&ResourceBundle::new(0, 300, 150)),
            "300 wood · 150 stone"
        );
        assert_eq!(cost_label(&ResourceBundle::ZERO), "Free");
    }
}
