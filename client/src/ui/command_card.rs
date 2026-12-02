//! The command card: the command bar's left section, which changes with the
//! selection, plus the "placing" prompt.
//!
//! - Citizens selected: the build menu.
//! - A town center or barracks: units to train.
//! - A library: the next age, and the next level of each research line.
//! - A granary, lumber mill or smelter: its next upgrade.
//! - A building under construction or a workplace: what's going on there.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{vec2, Align2, Color32, FontId, Stroke};
use shared::{
    BuildingDef, BuildingType, EntityId, EntitySnapshot, EntityType, GameCommand, PlayerId,
    PlayerSnapshot, QueueKind, ResourceBundle, TechId, UnitType, WorldSnapshot,
};

use super::theme::{self, palette};
use crate::input::{BuildingPlacementState, SelectionState};
use crate::render::ArtAssets;
use crate::session::SimSession;

use shared::PRODUCTION_QUEUE_SIZE as QUEUE_SIZE;

/// Population of every unit queued in `player`'s buildings: the sim counts
/// it against the cap when queueing.
fn queued_population(snapshot: &WorldSnapshot, session: &SimSession, player: PlayerId) -> u32 {
    let Some(runtime) = session.runtime.as_ref() else {
        return 0;
    };
    snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player))
        .filter_map(|e| e.production_queue.as_ref())
        .flat_map(|queue| &queue.items)
        .filter_map(|item| match item.kind {
            QueueKind::Unit(unit) => runtime.unit_def(unit).map(|def| def.population),
            QueueKind::Research(_) => None,
        })
        .sum()
}

const TILE: egui::Vec2 = egui::vec2(126.0, 50.0);
/// Tiles get no shorter than this when a third row has to fit.
const MIN_TILE_HEIGHT: f32 = 36.0;
const GAP: f32 = 6.0;
const COLUMNS: usize = 4;
/// Inset of the section's contents from its well.
const WELL_MARGIN: egui::Vec2 = egui::vec2(14.0, 10.0);

/// The build menu, in the order it is shown.
const BUILD_MENU: [BuildingType; 11] = [
    BuildingType::Farm,
    BuildingType::LumberCamp,
    BuildingType::Mine,
    BuildingType::Granary,
    BuildingType::LumberMill,
    BuildingType::Smelter,
    BuildingType::Library,
    BuildingType::University,
    BuildingType::Barracks,
    BuildingType::Dockyard,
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
        /// What the building does with them, under the tiles.
        note: String,
    },
    Research {
        building: EntityId,
        building_type: BuildingType,
        /// What the building does now, under the tiles.
        notes: Vec<String>,
    },
    Note {
        title: String,
        lines: Vec<String>,
    },
}

/// A clickable entry on the card.
#[derive(Default)]
struct Tile {
    title: String,
    subtitle: String,
    tooltip: String,
    enabled: bool,
    selected: bool,
    /// How many are queued, drawn as a count in the corner.
    badge: Option<usize>,
    /// Keyboard shortcut, drawn in the other corner.
    hotkey: Option<&'static str>,
    /// Art for icon tiles (the build menu).
    icon: Option<theme::Portrait>,
    /// Why it can't be used now, for the tooltip.
    blocker: Option<String>,
}

/// A click on a tile: left to use it, right to undo one (cancel training).
enum TileClick {
    Primary(usize),
    Secondary(usize),
}

/// Keyboard shortcut for training a unit.
fn train_hotkey(unit: UnitType) -> Option<(KeyCode, &'static str)> {
    match unit {
        UnitType::Citizen => Some((KeyCode::KeyC, "C")),
        UnitType::FishingBoat => Some((KeyCode::KeyF, "F")),
        UnitType::Scholar => Some((KeyCode::KeyR, "R")),
        UnitType::Soldier | UnitType::Warship => None,
    }
}

/// Why a unit can't be trained right now, if it can't.
fn train_blocker(
    queued: usize,
    room: bool,
    cost: &ResourceBundle,
    have: &ResourceBundle,
) -> Option<String> {
    if queued >= QUEUE_SIZE {
        return Some("Queue full".to_owned());
    }
    if !room {
        return Some("Population cap reached".to_owned());
    }
    missing(cost, have)
}

/// "Need 40 wood · 10 stone" when `have` falls short of `cost`.
fn missing(cost: &ResourceBundle, have: &ResourceBundle) -> Option<String> {
    let short: Vec<String> = [
        (cost.food, have.food, "food"),
        (cost.wood, have.wood, "wood"),
        (cost.stone, have.stone, "stone"),
    ]
    .into_iter()
    .filter(|(need, have, _)| need > have)
    .map(|(need, have, name)| format!("{} {name}", need - have))
    .collect();
    (!short.is_empty()).then(|| format!("Need {}", short.join(" · ")))
}

pub fn ui_command_card(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    state: Res<State<crate::game_state::GameState>>,
    mut placement: ResMut<BuildingPlacementState>,
    selection: Res<SelectionState>,
    mut session: NonSendMut<SimSession>,
    art: Option<Res<ArtAssets>>,
) {
    // Build menu art: every culture sees the same (European) buildings, in
    // the player's colour. Registered before borrowing the egui context.
    let icons: Vec<Option<theme::Portrait>> = BUILD_MENU
        .iter()
        .map(|&building| {
            let layers = art
                .as_ref()?
                .portrait(EntityType::Building(building), shared::Culture::European)?;
            Some(theme::Portrait::register(
                &mut contexts,
                &layers,
                Some(selection.active_player),
            ))
        })
        .collect();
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
                        .zip(&icons)
                        .filter_map(|(&building, &icon)| {
                            let def = session.runtime.as_ref()?.building_def(building)?;
                            let mut tile = build_tile(def, &player, &placement);
                            tile.icon = icon;
                            if building == BuildingType::TownCenter {
                                if let Some(full) = city_limit_reached(&session, &snapshot, &player)
                                {
                                    tile.enabled = false;
                                    tile.blocker = Some(full);
                                }
                            }
                            Some((building, tile))
                        })
                        .collect();
                    if let Some(index) = icon_grid(ui, tiles.iter().map(|(_, t)| t), width) {
                        let building = tiles[index].0;
                        placement.placing = if placement.placing == Some(building) {
                            None
                        } else {
                            Some(building)
                        };
                    }
                }
                Card::Train {
                    building,
                    units,
                    note,
                } => {
                    heading(ui, "Train", width);
                    let queue = snapshot
                        .entities
                        .iter()
                        .find(|e| e.id == *building)
                        .and_then(|e| e.production_queue.clone())
                        .unwrap_or_default();
                    let queued_population = queued_population(&snapshot, &session, me);
                    let tiles: Vec<(UnitType, Tile)> = units
                        .iter()
                        .filter_map(|&unit| {
                            let def = session.runtime.as_ref()?.unit_def(unit)?;
                            // The price of the next one: some units grow dearer
                            // with every one ordered.
                            let cost = def.cost_for(player.ordered(unit));
                            let room = player.population + queued_population + def.population
                                <= player.population_cap;
                            let here = queue
                                .items
                                .iter()
                                .filter(|item| item.kind == QueueKind::Unit(unit))
                                .count();
                            let blocker =
                                train_blocker(queue.items.len(), room, &cost, &player.resources);
                            let mut tooltip =
                                format!("Train a {} ({})", def.name, cost_label(&cost));
                            let step: ResourceBundle = def.cost_step.clone().into();
                            if step != ResourceBundle::ZERO {
                                tooltip.push_str(&format!(
                                    "\nEach one ordered adds {} to the price",
                                    cost_label(&step)
                                ));
                            }
                            if let Some(reason) = &blocker {
                                tooltip = format!("{reason}\n{tooltip}");
                            }
                            if here > 0 {
                                tooltip.push_str("\nRight click to cancel one (refunded)");
                            }
                            Some((
                                unit,
                                Tile {
                                    title: def.name.clone(),
                                    subtitle: blocker.clone().unwrap_or_else(|| cost_label(&cost)),
                                    tooltip,
                                    enabled: blocker.is_none(),
                                    badge: Some(here),
                                    hotkey: train_hotkey(unit).map(|(_, label)| label),
                                    ..Default::default()
                                },
                            ))
                        })
                        .collect();
                    match tile_grid_clicks(ui, tiles.iter().map(|(_, t)| t)) {
                        Some(TileClick::Primary(index)) => {
                            order = Some(GameCommand::QueueUnit {
                                building: *building,
                                unit_type: tiles[index].0,
                            });
                        }
                        Some(TileClick::Secondary(index)) => {
                            // Cancel the most recently queued one of this unit.
                            let unit = tiles[index].0;
                            if let Some(queue_index) = queue
                                .items
                                .iter()
                                .rposition(|item| item.kind == QueueKind::Unit(unit))
                            {
                                order = Some(GameCommand::CancelProduction {
                                    building: *building,
                                    queue_index,
                                });
                            }
                        }
                        None => {}
                    }
                    // Keyboard shortcuts, unless a text field has the keyboard.
                    // (Orders are dropped while paused; see below.)
                    if !ctx.wants_keyboard_input() {
                        for (unit, tile) in &tiles {
                            let pressed = train_hotkey(*unit)
                                .is_some_and(|(key, _)| keyboard.just_pressed(key));
                            if pressed && tile.enabled && order.is_none() {
                                order = Some(GameCommand::QueueUnit {
                                    building: *building,
                                    unit_type: *unit,
                                });
                            }
                        }
                    }
                    ui.add_space(6.0);
                    note_line(ui, note);
                }
                Card::Research {
                    building,
                    building_type,
                    notes,
                } => {
                    let title = if *building_type == BuildingType::Library {
                        "Research"
                    } else {
                        "Upgrades"
                    };
                    heading(ui, title, width);
                    let tiles = research_tiles(&session, &snapshot, &player, *building_type);
                    if tiles.is_empty() {
                        note_line(ui, "Everything here has been researched.");
                    }
                    if let Some(index) = tile_grid(ui, tiles.iter().map(|(_, t)| t)) {
                        order = Some(GameCommand::ResearchTech {
                            building: *building,
                            tech_id: TechId::new(tiles[index].0.clone()),
                        });
                    }
                    for line in notes {
                        ui.add_space(4.0);
                        note_line(ui, line);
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
    // The card stays visible behind the pause menu, but takes no orders
    // there: the snapshot doesn't move while paused, so repeated presses
    // would all look affordable and pile up for when the game resumes.
    let running = *state.get() == crate::game_state::GameState::InGame;
    if let (Some(order), true) = (order, running) {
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
        let lines = match one.entity_type {
            EntityType::Unit(UnitType::FishingBoat) => vec![
                "Right click a fish site to cast nets there: 24 food and 12 gold a minute."
                    .to_owned(),
                "Right click the water to sail there.".to_owned(),
            ],
            EntityType::Unit(UnitType::Warship) => vec![
                "Right click the water to sail there.".to_owned(),
                "Galleys can't fight yet.".to_owned(),
            ],
            _ => vec!["Right click to move.".to_owned()],
        };
        return Card::Note {
            title: "Commands".to_owned(),
            lines,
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
        let researched = one
            .owner
            .and_then(|owner| snapshot.players.iter().find(|p| p.id == owner))
            .map(|p| p.researched_techs.as_slice())
            .unwrap_or_default();
        let notes = match (def.boost, session.runtime.as_ref()) {
            (Some(boost), Some(runtime)) => {
                let mods = sim::Modifiers::from_techs(researched, runtime.tech_tree());
                vec![format!(
                    "{} in this city produce {}% more. Upgrades researched here count for every {} you have.",
                    workplaces_word(boost.resource),
                    boost.percent + mods.boost_bonus(boost.resource),
                    building.noun(),
                )]
            }
            _ => Vec::new(),
        };
        return Card::Research {
            building: one.id,
            building_type: building,
            notes,
        };
    }
    if !def.trains.is_empty() {
        let note = match (def.work, one.workplace.as_ref()) {
            // Units that work inside (scholars at a university).
            (Some(work), Some(place)) if work.workers != UnitType::Citizen => format!(
                "{} of {} scholars inside · {} {} a minute.",
                place.workers,
                place.slots,
                place.workers * work.per_minute,
                resource_word(work.resource)
            ),
            _ if building == BuildingType::Dockyard => {
                "Right click the water to set a rally point.".to_owned()
            }
            _ => "Right click the map or a farm, camp or mine to set a rally point.".to_owned(),
        };
        return Card::Train {
            building: one.id,
            units: def.trains.clone(),
            note,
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

/// "Farms", "Lumber camps", "Mines": the workplaces a resource's city
/// building boosts.
fn workplaces_word(resource: shared::ResourceType) -> &'static str {
    match resource {
        shared::ResourceType::Food => "Farms",
        shared::ResourceType::Wood => "Lumber camps",
        shared::ResourceType::Stone => "Mines",
        shared::ResourceType::Gold => "Fishing boats",
        shared::ResourceType::Knowledge => "Scholars",
    }
}

/// Why `player` can't found another city, if they are at their limit.
fn city_limit_reached(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
) -> Option<String> {
    let runtime = session.runtime.as_ref()?;
    let limit = sim::Modifiers::from_techs(&player.researched_techs, runtime.tech_tree())
        .city_limit() as usize;
    let towns = snapshot
        .entities
        .iter()
        .filter(|e| {
            e.owner == Some(player.id)
                && e.entity_type == EntityType::Building(BuildingType::TownCenter)
        })
        .count();
    (towns >= limit).then(|| {
        format!("At the city limit ({towns} of {limit}). Civic research at a library raises it")
    })
}

/// "Research: 40 seconds"
fn seconds_label(ticks: u32, tick_rate: u32) -> String {
    let seconds = ticks as f32 / tick_rate.max(1) as f32;
    format!("{seconds:.0} seconds")
}

fn resource_word(resource: shared::ResourceType) -> &'static str {
    resource.word()
}

fn build_tile(
    def: &BuildingDef,
    player: &PlayerSnapshot,
    placement: &BuildingPlacementState,
) -> Tile {
    let blocker = missing(&def.cost, &player.resources);
    Tile {
        title: def.name.clone(),
        subtitle: cost_label(&def.cost),
        tooltip: def.description.clone(),
        enabled: blocker.is_none(),
        selected: placement.placing == Some(def.building_type),
        blocker,
        ..Default::default()
    }
}

/// What `building_type` offers: at a library the next age first, then the
/// next level of each line and any other technology not yet researched, at
/// the player's discounted price. Levels that need an age or an earlier
/// level show, disabled, with what they need.
fn research_tiles(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
    building_type: BuildingType,
) -> Vec<(String, Tile)> {
    let Some(runtime) = session.runtime.as_ref() else {
        return Vec::new();
    };
    let tree = runtime.tech_tree();
    let tick_rate = runtime.tick_rate();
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
    let discount = tree.research_discount(&player.researched_techs);
    let current = tree.get_age(&player.current_age.0);
    let current_order = current.map_or(0, |a| a.order);

    let mut tiles = Vec::new();
    let mut offer = |id: &str, title: &str, about: String, blocker: Option<String>| {
        let Some((cost, ticks)) = tree.research_price(id, discount) else {
            return;
        };
        let waiting = queued.iter().any(|q| q == id);
        let blocker = blocker.or_else(|| missing(&cost, &player.resources));
        let mut tooltip = format!(
            "{title}\n{} · {}",
            cost_label(&cost),
            seconds_label(ticks, tick_rate)
        );
        if discount > 0 {
            tooltip.push_str(&format!(" ({discount}% off from Science)"));
        }
        tooltip.push('\n');
        tooltip.push_str(&about);
        tiles.push((
            id.to_owned(),
            Tile {
                title: title.to_owned(),
                subtitle: if waiting {
                    "In progress".to_owned()
                } else {
                    cost_label(&cost)
                },
                tooltip,
                enabled: !waiting && blocker.is_none(),
                selected: waiting,
                blocker: if waiting { None } else { blocker },
                ..Default::default()
            },
        ));
    };

    let next_age = tree
        .ages
        .iter()
        .find(|a| a.order == current_order + 1 && a.researched_at == building_type);
    if let Some(age) = next_age {
        let raise = age
            .population_cap
            .saturating_sub(current.map_or(0, |a| a.population_cap));
        offer(
            &age.id,
            &age.name,
            format!(
                "Advance to the {}. Unlocks the next level of research, and raises the population cap by {raise}",
                age.name
            ),
            None,
        );
    }
    for tech in tree.offered_at(building_type, &player.researched_techs) {
        let locked = tree.locked_because(&tech.id, &player.current_age.0, &player.researched_techs);
        offer(&tech.id, &tech.name, tech.description.clone(), locked);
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
    match tile_grid_clicks(ui, tiles) {
        Some(TileClick::Primary(index)) => Some(index),
        _ => None,
    }
}

/// Tiles in rows of [`COLUMNS`], reporting left and right clicks.
fn tile_grid_clicks<'a>(
    ui: &mut egui::Ui,
    tiles: impl Iterator<Item = &'a Tile>,
) -> Option<TileClick> {
    let mut clicked = None;
    let tiles: Vec<&Tile> = tiles.collect();
    let size = vec2(TILE.x, tile_height(ui, tiles.len()));
    for (row, chunk) in tiles.chunks(COLUMNS).enumerate() {
        if row > 0 {
            ui.add_space(GAP);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (col, tile) in chunk.iter().enumerate() {
                let response = paint_tile(ui, tile, size);
                let index = row * COLUMNS + col;
                if response.clicked() && tile.enabled {
                    clicked = Some(TileClick::Primary(index));
                } else if response.secondary_clicked() {
                    clicked = Some(TileClick::Secondary(index));
                }
            }
        });
    }
    clicked
}

/// Largest and smallest side of a build menu icon, in points.
const ICON_MAX: f32 = 72.0;
const ICON_MIN: f32 = 40.0;

/// The side of square icons that fits `count` of them, edge to edge, in
/// `width` and the height left in the well.
fn icon_side(ui: &egui::Ui, count: usize, width: f32) -> f32 {
    let room = ui.clip_rect().bottom() - (WELL_MARGIN.y - 1.0) - ui.cursor().top();
    let mut side = ICON_MAX;
    while side > ICON_MIN {
        let columns = ((width / side).floor() as usize).max(1);
        let rows = count.div_ceil(columns) as f32;
        if rows * side <= room {
            break;
        }
        side -= 2.0;
    }
    side
}

/// Square art tiles in a grid with no gaps. Hovering one shows its name,
/// description and cost. Returns the index of the one clicked.
fn icon_grid<'a>(
    ui: &mut egui::Ui,
    tiles: impl Iterator<Item = &'a Tile>,
    width: f32,
) -> Option<usize> {
    let tiles: Vec<&Tile> = tiles.collect();
    let side = icon_side(ui, tiles.len(), width);
    let columns = ((width / side).floor() as usize).max(1);
    let origin = ui.cursor().min;
    let rows = tiles.len().div_ceil(columns);
    ui.allocate_exact_size(
        vec2(columns.min(tiles.len()) as f32 * side, rows as f32 * side),
        egui::Sense::hover(),
    );
    let mut clicked = None;
    for (index, tile) in tiles.iter().enumerate() {
        let (row, col) = (index / columns, index % columns);
        let rect = egui::Rect::from_min_size(
            origin + vec2(col as f32 * side, row as f32 * side),
            vec2(side, side),
        );
        let response = ui.interact(
            rect,
            ui.id().with(("build_icon", index)),
            egui::Sense::click(),
        );
        paint_icon(ui, rect, tile, response.hovered());
        if response.clicked() && tile.enabled {
            clicked = Some(index);
        }
        response.on_hover_ui(|ui| icon_tooltip(ui, tile));
    }
    clicked
}

fn paint_icon(ui: &egui::Ui, rect: egui::Rect, tile: &Tile, hovered: bool) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, palette::BUTTON);
    let tint = match (tile.enabled, hovered) {
        (false, _) => Color32::from_gray(95),
        (true, true) => Color32::WHITE,
        (true, false) => Color32::from_gray(215),
    };
    match tile.icon {
        Some(portrait) => portrait.paint(painter, rect.shrink(1.0), tint),
        // No art (it failed to load): the name will do.
        None => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                &tile.title,
                FontId::proportional(10.0),
                palette::PARCHMENT,
            );
        }
    }
    if !tile.enabled {
        // A thin red bar along the bottom: can't afford it yet.
        let bar = egui::Rect::from_min_max(
            rect.left_bottom() + vec2(1.0, -3.0),
            rect.right_bottom() - vec2(1.0, 1.0),
        );
        painter.rect_filled(bar, 0.0, palette::DANGER.gamma_multiply(0.85));
    }
    let (stroke, width) = if tile.selected {
        (palette::GOLD_BRIGHT, 2.0)
    } else if hovered {
        (palette::GOLD, 1.0)
    } else {
        (palette::GOLD_DIM.gamma_multiply(0.8), 1.0)
    };
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(width, stroke),
        egui::StrokeKind::Inside,
    );
}

fn icon_tooltip(ui: &mut egui::Ui, tile: &Tile) {
    ui.set_max_width(240.0);
    ui.label(
        egui::RichText::new(&tile.title)
            .color(palette::GOLD_BRIGHT)
            .strong(),
    );
    ui.label(
        egui::RichText::new(&tile.tooltip)
            .color(palette::PARCHMENT)
            .size(12.0),
    );
    ui.label(
        egui::RichText::new(format!("Cost: {}", tile.subtitle))
            .color(palette::PARCHMENT)
            .size(12.0),
    );
    if let Some(blocker) = &tile.blocker {
        ui.label(
            egui::RichText::new(blocker)
                .color(palette::DANGER)
                .size(12.0),
        );
    }
}

/// Full-height tiles, or shorter ones when that many rows would run past
/// the bottom of the well.
fn tile_height(ui: &egui::Ui, count: usize) -> f32 {
    let rows = count.div_ceil(COLUMNS).max(1) as f32;
    let room = ui.clip_rect().bottom() - (WELL_MARGIN.y - 1.0) - ui.cursor().top();
    ((room - GAP * (rows - 1.0)) / rows).clamp(MIN_TILE_HEIGHT, TILE.y)
}

/// A two-line tile: name in the display font, cost underneath. Disabled
/// tiles (can't afford) are dimmed.
fn paint_tile(ui: &mut egui::Ui, tile: &Tile, size: egui::Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    // Shorter tiles pull the two lines in from the edges.
    let pad = ((size.y - 30.0) / 2.0).clamp(3.0, 7.0);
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
        rect.center_top() + vec2(-galley.size().x.min(size.x - 8.0) / 2.0, pad),
        galley,
        title_color,
    );
    // The subtitle (a price) shrinks to fit: three resources don't fit a
    // tile at the usual size.
    let subtitle_color = if tile.enabled {
        palette::PARCHMENT_DIM
    } else {
        palette::DANGER.gamma_multiply(0.8)
    };
    let room = size.x - 8.0;
    let mut subtitle_size = 10.0;
    let wide = painter
        .layout_no_wrap(
            tile.subtitle.clone(),
            FontId::proportional(subtitle_size),
            subtitle_color,
        )
        .size()
        .x;
    if wide > room {
        subtitle_size = (subtitle_size * room / wide).max(7.5);
    }
    painter.text(
        rect.center_bottom() - vec2(0.0, pad),
        Align2::CENTER_BOTTOM,
        &tile.subtitle,
        FontId::proportional(subtitle_size),
        subtitle_color,
    );

    if let Some(count) = tile.badge.filter(|&n| n > 0) {
        let center = rect.right_top() + vec2(-11.0, 11.0);
        painter.circle(
            center,
            8.5,
            palette::GOLD_DIM,
            Stroke::new(1.0, palette::GOLD),
        );
        painter.text(
            center,
            Align2::CENTER_CENTER,
            count.to_string(),
            FontId::proportional(10.5),
            palette::INK_DEEP,
        );
    }
    if let Some(key) = tile.hotkey {
        painter.text(
            rect.left_top() + vec2(6.0, 4.0),
            Align2::LEFT_TOP,
            key,
            FontId::monospace(9.5),
            palette::PARCHMENT_DIM,
        );
    }

    let response = response.on_hover_text(&tile.tooltip);
    if tile.enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// For a building that claims nodes (a lumber camp): how many it would
/// claim under the cursor and what that's worth, e.g. "4 trees (max 6) ·
/// 4 woodcutters · 96 wood/min".
fn claims_line(placement: &BuildingPlacementState, session: &SimSession) -> Option<String> {
    let def = session.runtime.as_ref()?.building_def(placement.placing?)?;
    let work = def.work.filter(|work| work.per_node)?;
    let trees = placement.claims.len() as u32;
    let (node, worker) = match work.resource {
        shared::ResourceType::Wood => ("tree", "woodcutter"),
        shared::ResourceType::Stone => ("peak", "quarryman"),
        shared::ResourceType::Food => ("field", "farmer"),
        shared::ResourceType::Gold | shared::ResourceType::Knowledge => ("site", "worker"),
    };
    let plural = |n: u32, word: &str| match (n, word) {
        (1, _) => format!("{n} {word}"),
        (_, "quarryman") => format!("{n} quarrymen"),
        _ => format!("{n} {word}s"),
    };
    let resource = format!("{:?}", work.resource).to_lowercase();
    Some(format!(
        "{} (max {}) · {} · {} {resource}/min",
        plural(trees, node),
        work.slots,
        plural(trees, worker),
        trees * work.per_minute
    ))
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
                    if let Some(line) = claims_line(placement, session) {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line)
                                    .size(12.5)
                                    .color(palette::PARCHMENT),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    }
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

    #[test]
    fn train_buttons_say_why_they_are_disabled() {
        let cost = ResourceBundle::new(50, 0, 0);
        let rich = ResourceBundle::new(500, 500, 500);
        assert_eq!(train_blocker(0, true, &cost, &rich), None);
        assert_eq!(
            train_blocker(
                0,
                true,
                &ResourceBundle::new(60, 20, 0),
                &ResourceBundle::new(10, 5, 0)
            )
            .as_deref(),
            Some("Need 50 food · 15 wood")
        );
        assert_eq!(
            train_blocker(0, false, &cost, &rich).as_deref(),
            Some("Population cap reached")
        );
        assert_eq!(
            train_blocker(QUEUE_SIZE, true, &cost, &rich).as_deref(),
            Some("Queue full")
        );
    }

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
