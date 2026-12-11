//! The command card: the command bar's left section, which changes with the
//! selection, plus the "placing" prompt.
//!
//! - Citizens selected: the build menu, in two steps: a building type
//!   (civilian, military, wonders), then a building of that type.
//! - A town center or barracks: units to train.
//! - A library: a table of research, a row per line (and the ages) and a
//!   column per level, everything shown whether it can be researched yet
//!   or not.
//! - A granary, lumber mill or smelter: its upgrades, the same way.
//! - Scouts: the Explore order.
//!
//! Everything on the card is one grid of touching cells: art for buildings
//! and units, names for research. Hover a cell for what it is and costs.
//! - A building under construction or a workplace: what's going on there.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{vec2, Align2, Color32, FontId, Stroke};
use shared::{
    BuildingCategory, BuildingDef, BuildingType, EntityId, EntitySnapshot, EntityType, GameCommand,
    GateUpgrade, PlayerId, PlayerSnapshot, QueueKind, ResourceBundle, ResourceType, Stance, TechId,
    UnitType, WorldSnapshot,
};

use super::cost;
use super::theme::{self, palette};
use crate::input::{Armed, BuildingPlacementState, SelectionState};
use crate::render::ArtAssets;
use crate::session::SimSession;

use shared::PRODUCTION_QUEUE_SIZE as QUEUE_SIZE;

/// Population of every unit queued in `player`'s buildings: the sim counts
/// it against the cap when queueing.
fn queued_population(snapshot: &WorldSnapshot, session: &SimSession, player: PlayerId) -> u32 {
    let Some(info) = session.info.as_ref() else {
        return 0;
    };
    snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player))
        .filter_map(|e| e.production_queue.as_ref())
        .flat_map(|queue| &queue.items)
        .filter_map(|item| match item.kind {
            QueueKind::Unit(unit) => info.unit_def(unit).map(|def| def.population),
            QueueKind::Research(_) => None,
        })
        .sum()
}

/// The build menu, in the order it is shown: each building type's page
/// shows its own, in this order (see [`BuildingCategory`]).
const BUILD_MENU: [BuildingType; 36] = [
    BuildingType::Farm,
    BuildingType::LumberCamp,
    BuildingType::Mine,
    BuildingType::OilWell,
    BuildingType::Granary,
    BuildingType::LumberMill,
    BuildingType::Smelter,
    BuildingType::Refinery,
    BuildingType::Market,
    BuildingType::Temple,
    BuildingType::Library,
    BuildingType::University,
    BuildingType::TownCenter,
    BuildingType::Barracks,
    BuildingType::Stable,
    BuildingType::SiegeFactory,
    BuildingType::Dockyard,
    BuildingType::Castle,
    BuildingType::Wall,
    BuildingType::HangingGardens,
    BuildingType::GreatLibrary,
    BuildingType::Colossus,
    BuildingType::GreatPyramid,
    BuildingType::TerracottaArmy,
    BuildingType::GreatWall,
    BuildingType::HagiaSophia,
    BuildingType::TajMahal,
    BuildingType::GrandBazaar,
    BuildingType::RoyalObservatory,
    BuildingType::Versailles,
    BuildingType::EiffelTower,
    BuildingType::StatueOfLiberty,
    BuildingType::HooverDam,
    BuildingType::Kremlin,
    BuildingType::HadronCollider,
    BuildingType::Cosmodrome,
];

/// The building whose art stands for a building type in the menu.
fn category_art(category: BuildingCategory) -> BuildingType {
    match category {
        BuildingCategory::Civilian => BuildingType::TownCenter,
        BuildingCategory::Military => BuildingType::Barracks,
        BuildingCategory::Wonder => BuildingType::GreatPyramid,
    }
}

/// What a building type's page holds, for its tile's tooltip.
fn category_about(category: BuildingCategory) -> &'static str {
    match category {
        BuildingCategory::Civilian => {
            "Town centers, workplaces, storehouses and places of learning."
        }
        BuildingCategory::Military => {
            "Where soldiers, siege engines and ships are made, and castles."
        }
        BuildingCategory::Wonder => {
            "Huge, costly and slow to raise, each with a bonus of its own. There is only one \
             of each in the world: the first empire to finish one keeps it, and everyone \
             else's foundation of it is lost."
        }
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
        /// Its units' upgrades are researched here (a barracks): shown under
        /// the tiles, as a research table.
        upgrades: Option<BuildingType>,
        /// Resources are bought and sold here (a market): shown beside the
        /// tiles, as a table of prices.
        exchange: bool,
    },
    Research {
        building: EntityId,
        building_type: BuildingType,
        /// What the building does now, under the tiles.
        notes: Vec<String>,
    },
    /// Orders for soldiers and galleys (attack-move, patrol, stop) and
    /// their stance.
    Army {
        units: Vec<EntityId>,
        /// The order that is armed, waiting for a click on the map.
        armed: Option<Armed>,
        /// The stance all of them have, if they have the same one.
        stance: Option<Stance>,
    },
    /// A building that holds a garrison (a castle): who is inside, a tile
    /// to let them out, and what it does.
    Garrison {
        building: EntityId,
        inside: u32,
        capacity: u32,
        notes: Vec<String>,
    },
    /// A gate: the special fittings it can still be given, a tile for
    /// each, and what it does.
    Gate {
        building: EntityId,
        notes: Vec<String>,
    },
    /// Transports: who is aboard, a tile to put them ashore where the
    /// ships lie, and how to load and send them.
    Transport {
        /// Each selected transport with anyone aboard, and where it is:
        /// those the Unload tile orders (an empty one has nobody to put
        /// ashore, and stays where it is).
        loaded: Vec<(EntityId, [f32; 2])>,
        aboard: u32,
        capacity: u32,
    },
    /// Orders for units with one of their own: scouts, which explore.
    Orders {
        scouts: Vec<EntityId>,
        /// Whether all of them are exploring already.
        exploring: bool,
    },
    Note {
        title: String,
        lines: Vec<String>,
    },
}

/// Keyboard shortcuts for the army's orders. `input.rs` handles the keys;
/// the card shows them.
const ATTACK_MOVE_KEY: &str = "A";
const PATROL_KEY: &str = "P";
const STOP_KEY: &str = "S";

/// The army card's two rows of tiles (orders, stances): the room their
/// names take before them, a tile's height, and the gap between the rows.
const ARMY_LABEL: f32 = 66.0;
const ARMY_TILE_HEIGHT: f32 = 56.0;
const ARMY_ROW_GAP: f32 = 4.0;

/// The army card's orders, in the order of their tiles: the two that wait
/// for a click on the map, then stop.
fn order_tiles(armed: Option<Armed>) -> [Tile; 3] {
    let waiting = |order: Armed, otherwise: &str| {
        if armed == Some(order) {
            "Click the map"
        } else {
            otherwise
        }
        .to_owned()
    };
    [
        Tile {
            title: "Attack-move".to_owned(),
            subtitle: waiting(Armed::AttackMove, "Fight on the way"),
            tooltip: "Then click the map: they go there, fighting whatever \
                      they meet on the way."
                .to_owned(),
            enabled: true,
            selected: armed == Some(Armed::AttackMove),
            hotkey: Some(ATTACK_MOVE_KEY),
            ..Default::default()
        },
        Tile {
            title: "Patrol".to_owned(),
            subtitle: waiting(Armed::Patrol, "Back and forth"),
            tooltip: "Then click the map: they walk back and forth between where \
                      they stand and there, fighting what they meet as their \
                      stance allows, until they are given another order."
                .to_owned(),
            enabled: true,
            selected: armed == Some(Armed::Patrol),
            hotkey: Some(PATROL_KEY),
            ..Default::default()
        },
        Tile {
            title: "Stop".to_owned(),
            subtitle: "Stand still".to_owned(),
            tooltip: "Stop where they are. They still fight what comes near, as \
                      their stance allows."
                .to_owned(),
            enabled: true,
            hotkey: Some(STOP_KEY),
            ..Default::default()
        },
    ]
}

/// A stance's tile, lit while it is the one the selected soldiers have.
fn stance_tile(stance: Stance, chosen: bool) -> Tile {
    let (subtitle, tooltip) = match stance {
        Stance::Aggressive => (
            "Chase far",
            "They go after any enemy they see, as far as it takes, and stay \
             where the fight ends."
                .to_owned(),
        ),
        Stance::Defensive => (
            "Chase, return",
            format!(
                "They go after an enemy they see, up to {} tiles from where \
                 they stood, then walk back. What every soldier does until \
                 told otherwise.",
                sim::systems::LEASH
            ),
        ),
        Stance::HoldGround => (
            "Stay put",
            "They don't leave their place: they strike only what comes within \
             their reach."
                .to_owned(),
        ),
    };
    Tile {
        title: stance.label().to_owned(),
        subtitle: subtitle.to_owned(),
        tooltip: format!(
            "{tooltip} It is for enemies they take on by themselves: an order \
             to attack something is always carried out."
        ),
        enabled: true,
        selected: chosen,
        ..Default::default()
    }
}

/// The stance every one of `units` has, if they all have the same.
fn shared_stance(snapshot: &WorldSnapshot, units: &[EntityId]) -> Option<Stance> {
    let mut stances = units.iter().map(|id| {
        snapshot
            .entities
            .binary_search_by_key(id, |entity| entity.id)
            .ok()
            .and_then(|at| snapshot.entities[at].standing)
            .map(|standing| standing.stance)
    });
    let first = stances.next()??;
    stances.all(|stance| stance == Some(first)).then_some(first)
}

/// Those of `ships` with anyone aboard.
fn loaded_ships(
    snapshot: &WorldSnapshot,
    ships: &[(EntityId, [f32; 2])],
) -> Vec<(EntityId, [f32; 2])> {
    ships
        .iter()
        .copied()
        .filter(|(ship, _)| snapshot.entities.iter().any(|e| e.inside == Some(*ship)))
        .collect()
}

/// Keyboard shortcut for the Explore order.
const EXPLORE_KEY: (KeyCode, &str) = (KeyCode::KeyE, "E");

/// What the Explore button does for `scouts`: sends them off to explore,
/// or, if they all are already, stops them.
fn explore_toggle(scouts: &[EntityId], exploring: bool) -> GameCommand {
    if exploring {
        GameCommand::Stop {
            entities: scouts.to_vec(),
        }
    } else {
        GameCommand::Explore {
            scouts: scouts.to_vec(),
        }
    }
}

/// A clickable cell on the card.
#[derive(Clone, Default)]
struct Tile {
    title: String,
    /// A short line under the title, for text cells with room for it.
    subtitle: String,
    tooltip: String,
    /// The price, drawn as glyphs under the title (when there is no
    /// subtitle) and in the tooltip.
    price: Option<ResourceBundle>,
    /// How long it takes, for the tooltip after the price.
    time: String,
    /// What each one more ordered adds to the price, for the tooltip.
    price_step: Option<ResourceBundle>,
    /// How much of each resource the player is short of to pay the price.
    short: ResourceBundle,
    enabled: bool,
    selected: bool,
    /// Already researched: shown, marked done, and not clickable.
    done: bool,
    /// Research or training under way here: how far, 0..1.
    progress: Option<f32>,
    /// How many are queued, drawn as a count in the corner.
    badge: Option<usize>,
    /// Keyboard shortcut, drawn in the other corner.
    hotkey: Option<&'static str>,
    /// Art for icon tiles (the build menu).
    icon: Option<theme::Portrait>,
    /// Why it can't be used now besides the price, for the tooltip.
    blocker: Option<String>,
    /// A name written across the bottom of an icon tile (a building type).
    caption: Option<String>,
    /// A picture at the top of the tooltip: a unit upgrade's new unit.
    picture: Option<theme::Portrait>,
    /// The tile the tutorial's step needs: outlined in a pulsing gold.
    glow: bool,
    /// What the player must have first (a wonder's requirements), each
    /// with whether they have it, for the tooltip.
    checklist: Vec<crate::session::Checked>,
    /// A building whose requirements can be pinned to the tracker (it
    /// still lacks some): whether they are.
    pin: Option<bool>,
    /// Multi-line display title and wrapped subtitle (gate fitting cells).
    wrap: bool,
}

impl Tile {
    /// Short of something to pay for it.
    fn unaffordable(&self) -> bool {
        self.short != ResourceBundle::ZERO
    }
}

/// The red a tile the player can't pay for is washed with.
const SHORT_RED: Color32 = Color32::from_rgba_premultiplied(92, 17, 13, 120);

/// A click on a tile: left to use it, right to undo one (cancel training).
enum TileClick {
    Primary(usize),
    Secondary(usize),
}

/// Whether `unit` trades (a caravan).
fn trades(session: &SimSession, unit: UnitType) -> bool {
    session
        .info
        .as_ref()
        .and_then(|info| info.unit_def(unit))
        .is_some_and(|def| def.trades)
}

/// Keyboard shortcut for training a unit.
fn train_hotkey(unit: UnitType) -> Option<(KeyCode, &'static str)> {
    match unit {
        UnitType::Citizen => Some((KeyCode::KeyC, "C")),
        UnitType::FishingBoat => Some((KeyCode::KeyF, "F")),
        UnitType::Scholar => Some((KeyCode::KeyR, "R")),
        UnitType::Infantry => Some((KeyCode::KeyI, "I")),
        UnitType::Archer => Some((KeyCode::KeyH, "H")),
        UnitType::Cavalry => Some((KeyCode::KeyV, "V")),
        UnitType::MountedArcher => Some((KeyCode::KeyM, "M")),
        UnitType::Caravan => Some((KeyCode::KeyT, "T")),
        UnitType::Merchant => Some((KeyCode::KeyN, "N")),
        UnitType::Warship
        | UnitType::Scout
        | UnitType::Catapult
        | UnitType::Trebuchet
        | UnitType::Transport => None,
    }
}

/// Why a unit can't be trained right now, if it can't. `places` is for a
/// unit that works inside the building: (places taken, counting those in
/// training; places in all).
fn train_blocker(queued: usize, places: Option<(u32, u32)>, room: bool) -> Option<String> {
    if queued >= QUEUE_SIZE {
        return Some("Queue full".to_owned());
    }
    if let Some((taken, slots)) = places.filter(|(taken, slots)| taken >= slots) {
        return Some(format!("No room inside ({taken} of {slots} places taken)"));
    }
    (!room).then(|| "Population cap reached".to_owned())
}

pub fn ui_command_card(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    state: Res<State<crate::game_state::GameState>>,
    mut placement: ResMut<BuildingPlacementState>,
    selection: Res<SelectionState>,
    mut session: NonSendMut<SimSession>,
    art: Option<Res<ArtAssets>>,
    settings: Res<crate::settings::Settings>,
    cultures: Res<crate::game_state::PlayerCultures>,
    mut input: ResMut<crate::input::InputState>,
    art_loading: Res<crate::render::MatchArtLoading>,
    roster: Res<crate::session::MatchRoster>,
    build_icons: Res<super::BuildIcons>,
    unit_pictures: Res<super::UnitIcons>,
    (tips, tutorial): (Res<super::Tips>, Res<super::tutorial::Tutorial>),
    mut pins: ResMut<super::Pins>,
) {
    // A replay takes no orders: its bar is where the card would be.
    if session.watching() {
        return;
    }
    // The building the tutorial's step wants laid, and its page.
    let focus = tutorial.focus();
    let wanted = focus.and_then(|focus| focus.building());
    let wanted_category =
        wanted.and_then(|building| Some(session.info.as_ref()?.building_def(building)?.category));
    // Every unit tier's painted icon, the same for everyone: on the
    // training tiles and the upgrades' tooltips.
    let tier_pictures: HashMap<(UnitType, u8), theme::Portrait> = unit_pictures
        .0
        .iter()
        .map(|(&key, image)| {
            let base = contexts.add_image(EguiTextureHandle::Strong(image.clone()));
            (key, theme::Portrait { base, team: None })
        })
        .collect();
    // Units to train: each one's icon for the player's tier of it, or else
    // its portrait in the player's own look (and their tier's) and colour.
    let me = Some(selection.active_player);
    let unit_icons: HashMap<UnitType, theme::Portrait> = UnitType::ALL
        .iter()
        .filter_map(|&unit| {
            let painted = session
                .info
                .as_ref()
                .and_then(|info| tier_pictures.get(&(unit, info.tier_of(me, unit))));
            if let Some(&picture) = painted {
                return Some((unit, picture));
            }
            let tier = session
                .info
                .as_ref()
                .map_or(1, |info| info.look_era(me, unit));
            let layers = art
                .as_ref()?
                .portrait(EntityType::Unit(unit), cultures.of(me), tier)?;
            Some((
                unit,
                theme::Portrait::register(&mut contexts, &layers, Some(selection.active_player)),
            ))
        })
        .collect();
    // Build menu art: each building's painted icon, the same for everyone,
    // or else its (European) portrait in the player's colour. Registered
    // before borrowing the egui context.
    let icons: HashMap<BuildingType, theme::Portrait> = BUILD_MENU
        .iter()
        .filter_map(|&building| {
            if let Some(image) = build_icons.0.get(&building) {
                let base = contexts.add_image(EguiTextureHandle::Strong(image.clone()));
                return Some((building, theme::Portrait { base, team: None }));
            }
            let era = session.info.as_ref().map_or(1, |info| info.era_of(me));
            let layers = art.as_ref()?.portrait(
                EntityType::Building(building),
                shared::Culture::European,
                era,
            )?;
            Some((
                building,
                theme::Portrait::register(&mut contexts, &layers, Some(selection.active_player)),
            ))
        })
        .collect();
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let well = super::bar_layout(ctx.screen_rect(), &settings).commands;
    let Some(snapshot) = session.current.clone() else {
        return;
    };
    let me = selection.active_player;
    let Some(player) = snapshot.players.iter().find(|p| p.id == me).cloned() else {
        return;
    };
    let card = choose_card(&snapshot, &selection, &session, input.armed);
    // Leaving the citizens' build menu cancels placement and starts the
    // menu over.
    if !matches!(card, Card::Build) && (placement.placing.is_some() || placement.category.is_some())
    {
        placement.placing = None;
        placement.category = None;
    }

    let mut order: Option<GameCommand> = None;
    // More than one order from one click (every selected transport's).
    let mut more: Vec<GameCommand> = Vec::new();
    super::hud_bar::show_panel(ctx, "command_card", well, |ui, width| {
        match &card {
            Card::Build => match placement.category {
                // First the building type.
                None => {
                    heading(ui, "Build", width);
                    let tiles: Vec<(BuildingCategory, Tile)> = BuildingCategory::ALL
                        .iter()
                        .map(|&category| {
                            let tile = Tile {
                                title: category.name().to_owned(),
                                tooltip: category_about(category).to_owned(),
                                enabled: true,
                                icon: icons.get(&category_art(category)).copied(),
                                caption: Some(category.name().to_owned()),
                                glow: wanted_category == Some(category),
                                ..Default::default()
                            };
                            (category, tile)
                        })
                        .collect();
                    if let Some(index) = icon_grid(ui, tiles.iter().map(|(_, t)| t), width) {
                        placement.category = Some(tiles[index].0);
                        placement.page = 0;
                    }
                }
                // Then a building of that type, or back.
                Some(category) => {
                    heading(ui, category.name(), width);
                    // What the player holds, for what the buildings here
                    // require of them.
                    let holdings = session
                        .info
                        .as_ref()
                        .map(|info| info.holdings(player.id, &snapshot));
                    let mut tiles: Vec<(BuildingType, Tile)> = BUILD_MENU
                        .iter()
                        .filter_map(|&building| {
                            let info = session.info.as_ref()?;
                            let def = info.building_def(building)?;
                            if def.category != category {
                                return None;
                            }
                            let mut tile = build_tile(def, &player, &placement);
                            tile.icon = icons.get(&building).copied();
                            tile.glow = wanted == Some(building);
                            let blocker = info
                                .locked_because(building, &player.researched_techs)
                                .or_else(|| {
                                    (building == BuildingType::TownCenter)
                                        .then(|| city_limit_reached(&session, &snapshot, &player))
                                        .flatten()
                                })
                                .or_else(|| build_blocker(def, &player, &snapshot, info, &roster));
                            if def.is_wonder() {
                                tile.time = crew_time(def, session.tick_rate);
                            }
                            if let Some(blocker) = blocker {
                                tile.enabled = false;
                                tile.blocker = Some(blocker);
                                // The blocker says why; a red "Need 600
                                // stone" under "Built by the Romans" only
                                // misleads.
                                tile.short = ResourceBundle::ZERO;
                            }
                            // What it requires, ticked off, unless it is no
                            // longer theirs to build at all.
                            if wonder_taken(def, &player, &snapshot, &roster).is_none() {
                                tile.checklist = holdings
                                    .as_ref()
                                    .map(|holdings| info.checklist(building, holdings))
                                    .unwrap_or_default();
                                if tile.checklist.iter().any(|line| !line.met) {
                                    tile.enabled = false;
                                    tile.pin =
                                        Some(pins.is_pinned(&super::Pin::Building(building)));
                                }
                            }
                            Some((building, tile))
                        })
                        .collect();
                    // More than fit at a size that can be told apart are
                    // shown a page at a time.
                    let page = page_of(tiles.len(), tiles_that_fit(ui, width), placement.page);
                    placement.page = page.index;
                    // The building wanted is on another page, or another
                    // menu: the way there glows instead.
                    let elsewhere = wanted.is_some()
                        && !tiles[page.shown.clone()]
                            .iter()
                            .any(|(building, _)| Some(*building) == wanted);
                    let on_this_menu = wanted_category == Some(category);
                    let mut tiles: Vec<(MenuTile, Tile)> = tiles
                        .drain(page.shown.clone())
                        .map(|(building, tile)| (MenuTile::Building(building), tile))
                        .collect();
                    if page.count > 1 {
                        tiles.push((
                            MenuTile::More,
                            Tile {
                                title: "More".to_owned(),
                                subtitle: format!("{} of {}", page.index + 1, page.count),
                                tooltip: format!(
                                    "The next page of {} (page {} of {})",
                                    category.name().to_lowercase(),
                                    page.index + 1,
                                    page.count
                                ),
                                enabled: true,
                                glow: elsewhere && on_this_menu,
                                ..Default::default()
                            },
                        ));
                    }
                    tiles.push((
                        MenuTile::Back,
                        Tile {
                            title: "Back".to_owned(),
                            subtitle: "Esc".to_owned(),
                            tooltip: "Back to the building types".to_owned(),
                            enabled: true,
                            glow: elsewhere && !on_this_menu,
                            ..Default::default()
                        },
                    ));
                    let click = icon_grid_clicks(ui, tiles.iter().map(|(_, t)| t), width);
                    // A right click pins (or unpins) what a building
                    // requires.
                    if let Some(TileClick::Secondary(index)) = click {
                        if let (MenuTile::Building(building), Some(_)) =
                            (&tiles[index].0, tiles[index].1.pin)
                        {
                            pins.toggle(super::Pin::Building(*building));
                        }
                    }
                    let picked = match click {
                        Some(TileClick::Primary(index)) => Some(index),
                        _ => None,
                    };
                    if let Some(index) = picked {
                        match tiles[index].0 {
                            MenuTile::Building(building) => {
                                placement.placing = if placement.placing == Some(building) {
                                    None
                                } else {
                                    Some(building)
                                };
                            }
                            MenuTile::More => placement.page = page.index + 1,
                            MenuTile::Back => {
                                placement.category = None;
                                placement.placing = None;
                                placement.page = 0;
                            }
                        }
                    }
                }
            },
            Card::Train {
                building,
                units,
                note,
                upgrades,
                exchange,
            } => {
                // With upgrades or an exchange, the units on the left and
                // the table on the right: stacked, it falls off the bottom.
                let (train_width, upgrades_width) = match upgrades.is_some() || *exchange {
                    true => {
                        // Room for a line of note under a market's one unit.
                        let least = if *exchange {
                            width * EXCHANGE_NOTE_SHARE
                        } else {
                            0.0
                        };
                        let left = (units.len() as f32 * ICON_MAX)
                            .max(least)
                            .min(width * TRAIN_SHARE);
                        (left, width - left - SIDE_GAP)
                    }
                    false => (width, 0.0),
                };
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(train_width);
                        heading(ui, "Train", train_width);
                        let trainer = snapshot.entities.iter().find(|e| e.id == *building);
                        let queue = trainer
                            .and_then(|e| e.production_queue.clone())
                            .unwrap_or_default();
                        // For the units that work inside it (a university's
                        // scholars): who they are, how many are inside, and how many
                        // places there are.
                        let inside = trainer.and_then(|e| {
                            let EntityType::Building(kind) = e.entity_type else {
                                return None;
                            };
                            let work = session.info.as_ref()?.building_def(kind)?.work?;
                            let place = e.workplace.as_ref()?;
                            Some((work.workers, place.workers, place.slots))
                        });
                        let queued_population = queued_population(&snapshot, &session, me);
                        let tiles: Vec<(UnitType, Tile)> = units
                            .iter()
                            .filter_map(|&unit| {
                                // At the tier the player has it: its name and price.
                                let def = session.info.as_ref()?.unit_def_of(Some(me), unit)?;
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
                                // Places inside taken, counting those in training.
                                let places = inside
                                    .filter(|(workers, ..)| *workers == unit)
                                    .map(|(_, now, slots)| (now + here as u32, slots));
                                let blocker = train_blocker(queue.items.len(), places, room);
                                let short = cost::shortfall(&cost, &player.resources);
                                let mut tooltip = format!("Train a {}", def.name);
                                let step: ResourceBundle = def.cost_step.clone().into();
                                if here > 0 {
                                    tooltip.push_str("\nRight click to cancel one (refunded)");
                                }
                                // The one being trained now.
                                let progress = queue
                                    .items
                                    .first()
                                    .filter(|item| item.kind == QueueKind::Unit(unit))
                                    .map(|item| {
                                        1.0 - item.ticks_remaining as f32
                                            / item.total_ticks.max(1) as f32
                                    });
                                Some((
                                    unit,
                                    Tile {
                                        title: def.name.clone(),
                                        subtitle: blocker.clone().unwrap_or_default(),
                                        tooltip,
                                        price: Some(cost),
                                        price_step: (step != ResourceBundle::ZERO).then_some(step),
                                        short,
                                        enabled: blocker.is_none() && short == ResourceBundle::ZERO,
                                        blocker,
                                        progress,
                                        badge: Some(here),
                                        hotkey: train_hotkey(unit).map(|(_, label)| label),
                                        icon: unit_icons.get(&unit).copied(),
                                        glow: focus.is_some_and(|focus| focus.trains(unit)),
                                        ..Default::default()
                                    },
                                ))
                            })
                            .collect();
                        // Those who work inside may be let out: they come out
                        // as citizens, and may be called back in.
                        let inside = inside.filter(|(workers, ..)| *workers != UnitType::Citizen);
                        let let_out =
                            inside.map(|(workers, now, _)| let_out_tile(&session, workers, now));
                        // Those out, nearest first, and the places free for
                        // them: not those someone is being trained for.
                        let out: Vec<EntityId> = match (inside, trainer) {
                            (Some((workers, ..)), Some(trainer)) => {
                                let_out_of(&snapshot, me, workers, trainer.position)
                            }
                            _ => Vec::new(),
                        };
                        let call_back = inside.map(|(workers, now, slots)| {
                            let coming = queue
                                .items
                                .iter()
                                .filter(|item| item.kind == QueueKind::Unit(workers))
                                .count() as u32;
                            let free = slots.saturating_sub(now + coming) as usize;
                            let who = worker_word(&session, workers);
                            (call_back_tile(&who, out.len(), free), free)
                        });
                        let shown = tiles
                            .iter()
                            .map(|(_, t)| t)
                            .chain(let_out.iter())
                            .chain(call_back.iter().map(|(tile, _)| tile));
                        match icon_grid_clicks(ui, shown, train_width) {
                            Some(TileClick::Primary(index)) if index == tiles.len() => {
                                if let_out.as_ref().is_some_and(|tile| tile.enabled) {
                                    order = Some(GameCommand::Ungarrison {
                                        building: *building,
                                    });
                                }
                            }
                            Some(TileClick::Primary(index)) if index == tiles.len() + 1 => {
                                if let Some((_, free)) =
                                    call_back.as_ref().filter(|(tile, _)| tile.enabled)
                                {
                                    order = Some(GameCommand::Garrison {
                                        entities: out.iter().copied().take(*free).collect(),
                                        building: *building,
                                    });
                                }
                            }
                            Some(TileClick::Primary(index)) => {
                                order = Some(GameCommand::QueueUnit {
                                    building: *building,
                                    unit_type: tiles[index].0,
                                });
                            }
                            Some(TileClick::Secondary(index)) if index < tiles.len() => {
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
                            _ => {}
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
                    });
                    if let Some(here) = upgrades {
                        ui.add_space(SIDE_GAP);
                        ui.vertical(|ui| {
                            ui.set_width(upgrades_width);
                            heading(ui, "Upgrades", upgrades_width);
                            let queue_full = research_full(&snapshot, me, *here);
                            let rows = research_rows(
                                &session,
                                &snapshot,
                                &player,
                                *here,
                                queue_full,
                                &tier_pictures,
                            );
                            if let Some(id) = research_grid(ui, &rows, upgrades_width) {
                                order = Some(GameCommand::ResearchTech {
                                    building: *building,
                                    tech_id: TechId::new(id),
                                });
                            }
                        });
                    }
                    if *exchange {
                        ui.add_space(SIDE_GAP);
                        ui.vertical(|ui| {
                            ui.set_width(upgrades_width);
                            heading(
                                ui,
                                &format!("Exchange · gold per {}", shared::LOT),
                                upgrades_width,
                            );
                            let rows = exchange_rows(&session, &snapshot.market, &player);
                            if let Some(id) = research_grid(ui, &rows, upgrades_width) {
                                order = exchange_order(*building, &id);
                            }
                        });
                    }
                });
            }
            Card::Research {
                building,
                building_type,
                notes,
            } => {
                let title = if matches!(building_type, BuildingType::Library | BuildingType::Temple)
                {
                    "Research"
                } else {
                    "Upgrades"
                };
                heading(ui, title, width);
                let queue_full = research_full(&snapshot, me, *building_type);
                let rows = research_rows(
                    &session,
                    &snapshot,
                    &player,
                    *building_type,
                    queue_full,
                    &tier_pictures,
                );
                if let Some(id) = research_grid(ui, &rows, width) {
                    order = Some(GameCommand::ResearchTech {
                        building: *building,
                        tech_id: TechId::new(id),
                    });
                }
                for line in notes {
                    ui.add_space(4.0);
                    note_line(ui, line);
                }
            }
            Card::Orders { scouts, exploring } => {
                heading(ui, "Orders", width);
                let tile = Tile {
                    title: "Explore".to_owned(),
                    subtitle: if *exploring {
                        "Exploring"
                    } else {
                        "Reveal the map"
                    }
                    .to_owned(),
                    tooltip: if *exploring {
                        "Exploring: it keeps heading for whatever you have not seen, \
                         until there is nothing left to find.\nClick to stop it."
                    } else {
                        "Send it off to explore by itself. It keeps heading for whatever \
                         you have not seen, until it gets another order or there is \
                         nothing left to find."
                    }
                    .to_owned(),
                    enabled: true,
                    selected: *exploring,
                    hotkey: Some(EXPLORE_KEY.1),
                    ..Default::default()
                };
                let clicked = icon_grid(ui, std::iter::once(&tile), width).is_some();
                // Unless a text field has the keyboard.
                let pressed = !ctx.wants_keyboard_input() && keyboard.just_pressed(EXPLORE_KEY.0);
                if clicked || pressed {
                    order = Some(explore_toggle(scouts, *exploring));
                }
                ui.add_space(6.0);
                note_line(
                    ui,
                    "Right click to move. Scouts take no attrition inside other borders.",
                );
            }
            Card::Transport {
                loaded,
                aboard,
                capacity,
            } => {
                heading(ui, "Transport", width);
                let tile = Tile {
                    title: "Unload".to_owned(),
                    subtitle: format!("{aboard} of {capacity} aboard"),
                    tooltip: if *aboard > 0 {
                        "Put everyone aboard ashore on the nearest land.".to_owned()
                    } else {
                        "Nobody is aboard. Select soldiers and right click the ship to send \
                         them aboard."
                            .to_owned()
                    },
                    enabled: *aboard > 0,
                    ..Default::default()
                };
                let notes = [
                    "Select land units and right click the ship to send them aboard; it comes \
                     in to the shore for them.",
                    "Right click land to sail there and put them ashore. Soldiers cross water \
                     only this way.",
                    "Those aboard go down with the ship.",
                ];
                ui.horizontal_top(|ui| {
                    if icon_grid(ui, std::iter::once(&tile), ICON_MAX).is_some() && *aboard > 0 {
                        more.extend(loaded.iter().map(|(ship, at)| GameCommand::Unload {
                            ship: *ship,
                            target_x: at[0],
                            target_z: at[1],
                        }));
                    }
                    ui.add_space(SIDE_GAP);
                    ui.vertical(|ui| {
                        ui.set_width(width - ICON_MAX - SIDE_GAP);
                        for line in notes {
                            note_line(ui, line);
                        }
                    });
                });
            }
            Card::Garrison {
                building,
                inside,
                capacity,
                notes,
            } => {
                heading(ui, "Garrison", width);
                let tile = Tile {
                    title: "Let out".to_owned(),
                    subtitle: format!("{inside} of {capacity} inside"),
                    tooltip: if *inside > 0 {
                        "Let every soldier inside out, to stand round its walls.".to_owned()
                    } else {
                        "Nobody is inside. Select soldiers and right click it to send them in."
                            .to_owned()
                    },
                    enabled: *inside > 0,
                    ..Default::default()
                };
                // The notes beside the tile: under it, they fall off the
                // bottom.
                ui.horizontal_top(|ui| {
                    if icon_grid(ui, std::iter::once(&tile), ICON_MAX).is_some() && *inside > 0 {
                        order = Some(GameCommand::Ungarrison {
                            building: *building,
                        });
                    }
                    ui.add_space(SIDE_GAP);
                    ui.vertical(|ui| {
                        ui.set_width(width - ICON_MAX - SIDE_GAP);
                        for line in notes {
                            note_line(ui, line);
                        }
                    });
                });
            }
            Card::Gate { building, notes } => {
                heading(ui, "Gate", width);
                // A tile for each fitting the gate's definition offers,
                // from the gate's own snapshot entry: fitted ones shown
                // done, the rest at their price.
                let gate = snapshot.entities.iter().find(|e| e.id == *building);
                let def = gate.and_then(|e| match e.entity_type {
                    EntityType::Building(kind) => session.info.as_ref()?.building_def(kind),
                    _ => None,
                });
                let mut tiles: Vec<Tile> = Vec::new();
                let mut kinds: Vec<GateUpgrade> = Vec::new();
                if let (Some(def), Some(gate), Some(info)) = (def, gate, session.info.as_ref()) {
                    for fitting in &def.gate_upgrades {
                        kinds.push(fitting.kind);
                        let fitted = gate.gate_upgrades.contains(&fitting.kind);
                        let what = gate_shooting(fitting, session.tick_rate);
                        let lock = (!fitted)
                            .then(|| {
                                gate_upgrade_blocker(fitting, &gate.gate_upgrades, &player, info)
                            })
                            .flatten();
                        let short = if fitted {
                            ResourceBundle::ZERO
                        } else {
                            cost::shortfall(&fitting.cost, &player.resources)
                        };
                        tiles.push(Tile {
                            title: fitting.kind.label().to_owned(),
                            subtitle: if fitted {
                                "Fitted".to_owned()
                            } else {
                                lock.clone().unwrap_or_default()
                            },
                            tooltip: if fitted {
                                format!("Already fitted with {}: {what}.", fitting.kind.label())
                            } else if let Some(why) = &lock {
                                format!("{why}. {what}.")
                            } else {
                                format!("Fit {}: {what}.", fitting.kind.label())
                            },
                            price: (!fitted).then_some(fitting.cost.clone()),
                            short,
                            enabled: !fitted && lock.is_none() && short == ResourceBundle::ZERO,
                            done: fitted,
                            wrap: true,
                            ..Default::default()
                        });
                    }
                }
                ui.vertical(|ui| {
                    ui.set_width(width);
                    if let Some(index) = gate_upgrade_grid(ui, tiles.iter(), width) {
                        if tiles[index].enabled {
                            order = Some(GameCommand::UpgradeGate {
                                gate: *building,
                                upgrade: kinds[index],
                            });
                        }
                    }
                    for line in gate_panel_under_tiles(notes) {
                        note_line(ui, line);
                    }
                });
            }
            Card::Army {
                units,
                armed,
                stance,
            } => {
                // Two rows of wide tiles, each with its name before it:
                // what to do, and how far to chase.
                let size = vec2(
                    ((width - ARMY_LABEL) / 3.0).floor(),
                    ARMY_TILE_HEIGHT.min(ICON_MAX),
                );
                let orders = order_tiles(*armed);
                let stances = Stance::ALL.map(|each| stance_tile(each, *stance == Some(each)));
                let mut picked = (None, None);
                picked.0 = labelled_row(ui, "Orders", &orders, size);
                ui.add_space(ARMY_ROW_GAP);
                picked.1 = labelled_row(ui, "Stance", &stances, size);
                let toggled =
                    |order: Armed, armed: Option<Armed>| (armed != Some(order)).then_some(order);
                match picked.0 {
                    Some(0) => input.armed = toggled(Armed::AttackMove, *armed),
                    Some(1) => input.armed = toggled(Armed::Patrol, *armed),
                    Some(_) => {
                        input.armed = None;
                        order = Some(GameCommand::Stop {
                            entities: units.clone(),
                        });
                    }
                    None => {}
                }
                if let Some(index) = picked.1 {
                    order = Some(GameCommand::SetStance {
                        entities: units.clone(),
                        stance: Stance::ALL[index],
                    });
                }
                ui.add_space(6.0);
                note_line(
                    ui,
                    "Right click a rival's unit or building to attack it. \
                     A plain move walks past enemies.",
                );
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
    // would all look affordable and pile up for when the game resumes. The
    // same while a local match waits for its art or its tips.
    let waiting = (art_loading.0 || tips.holds()) && !session.remote;
    let running = *state.get() == crate::game_state::GameState::InGame && !waiting;
    if let (Some(order), true) = (order, running) {
        session.enqueue(order);
    }
    if running {
        for order in more {
            session.enqueue(order);
        }
    }

    placement_prompt(ctx, &placement, &session);
}

fn choose_card(
    snapshot: &WorldSnapshot,
    selection: &SelectionState,
    session: &SimSession,
    armed: Option<Armed>,
) -> Card {
    let mine: Vec<&EntitySnapshot> = selection
        .selected
        .iter()
        .filter_map(|id| snapshot.entities.iter().find(|e| e.id == *id))
        .filter(|e| e.owner == Some(selection.active_player))
        .collect();
    if mine.is_empty() && !selection.is_empty() {
        // A rival's finished wonder: what it does, and that it can't be
        // attacked.
        let wonder = match selection.selected[..] {
            [id] => snapshot
                .entities
                .iter()
                .find(|e| e.id == id && e.construction.is_none())
                .and_then(|e| match e.entity_type {
                    EntityType::Building(kind) => session.info.as_ref()?.building_def(kind),
                    _ => None,
                })
                .filter(|def| def.is_wonder()),
            _ => None,
        };
        if let Some(def) = wonder {
            return Card::Note {
                title: def.name.clone(),
                lines: vec![def.description.clone(), WONDER_UNTOUCHABLE.to_owned()],
            };
        }
        return Card::Note {
            title: "A Rival's".to_owned(),
            lines: vec![
                "It takes no orders from you.".to_owned(),
                "Select your soldiers and right click it to attack.".to_owned(),
            ],
        };
    }
    if mine
        .iter()
        .any(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
    {
        return Card::Build;
    }
    // Units that can explore by themselves have an order of their own.
    let scouts: Vec<&EntitySnapshot> = mine
        .iter()
        .copied()
        .filter(|e| match e.entity_type {
            EntityType::Unit(unit) => session
                .info
                .as_ref()
                .and_then(|info| info.unit_def(unit))
                .is_some_and(|def| def.explores),
            _ => false,
        })
        .collect();
    if !scouts.is_empty() {
        return Card::Orders {
            exploring: scouts.iter().all(|scout| scout.exploring),
            scouts: scouts.iter().map(|scout| scout.id).collect(),
        };
    }
    // Transports (and only transports).
    let carries = |e: &EntitySnapshot| match e.entity_type {
        EntityType::Unit(unit) => session
            .info
            .as_ref()
            .and_then(|info| info.unit_def(unit))
            .map_or(0, |def| def.carries),
        _ => 0,
    };
    if !mine.is_empty() && mine.iter().all(|e| carries(e) > 0) {
        let ships: Vec<(EntityId, [f32; 2])> = mine
            .iter()
            .map(|e| (e.id, [e.position[0], e.position[2]]))
            .collect();
        let aboard = snapshot
            .entities
            .iter()
            .filter(|e| {
                e.inside
                    .is_some_and(|ship| ships.iter().any(|(id, _)| *id == ship))
            })
            .map(|e| match e.entity_type {
                EntityType::Unit(unit) => session
                    .info
                    .as_ref()
                    .and_then(|info| info.unit_def(unit))
                    .map_or(1, |def| def.population),
                _ => 0,
            })
            .sum();
        return Card::Transport {
            loaded: loaded_ships(snapshot, &ships),
            aboard,
            capacity: mine.iter().map(|e| carries(e)).sum(),
        };
    }
    let fighters = crate::input::fighters_selected(session, selection);
    if !fighters.is_empty() {
        return Card::Army {
            stance: shared_stance(snapshot, &fighters),
            units: fighters,
            armed,
        };
    }
    // Caravans (and only caravans: `all` of nothing would be true).
    let caravans = !mine.is_empty()
        && mine.iter().all(|e| match e.entity_type {
            EntityType::Unit(unit) => trades(session, unit),
            _ => false,
        });
    if caravans {
        return Card::Note {
            title: "Trade".to_owned(),
            lines: vec![
                "Right click your market or town center in another city to trade with it."
                    .to_owned(),
                "Each trip pays gold, more the farther apart the cities are.".to_owned(),
                "Any other order ends their trading.".to_owned(),
            ],
        };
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
            _ => vec!["Right click to move.".to_owned()],
        };
        return Card::Note {
            title: "Commands".to_owned(),
            lines,
        };
    };
    let def: Option<&BuildingDef> = session
        .info
        .as_ref()
        .and_then(|info| info.building_def(building));
    let Some(def) = def else {
        return Card::Note {
            title: String::new(),
            lines: Vec::new(),
        };
    };
    if let Some(left) = one.assimilating {
        return Card::Note {
            title: "Assimilating".to_owned(),
            lines: vec![
                format!(
                    "Newly taken: it can train and be repaired in {} s.",
                    left.div_ceil(session.tick_rate.max(1))
                ),
                "Its old owner can still take it back.".to_owned(),
            ],
        };
    }
    if let Some(progress) = one.construction {
        let help = match def.max_builders {
            Some(most) => format!(
                "Right click it with citizens to help build. Only {most} builders at a time \
                 speed it up."
            ),
            None => "Right click it with citizens to help build.".to_owned(),
        };
        return Card::Note {
            title: "Under Construction".to_owned(),
            lines: vec![format!("{:.0}% built.", progress * 100.0), help],
        };
    }
    if let Some(garrison) = &def.garrison {
        return garrison_card(snapshot, one, def, garrison, session.tick_rate);
    }
    if building == BuildingType::Gate && !def.gate_upgrades.is_empty() {
        return gate_card(one, def, session.tick_rate);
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
                "Transports carry soldiers across water. Right click the water to set a rally \
                 point."
                    .to_owned()
            }
            _ if def.exchange => "Every player trades at the same prices.".to_owned(),
            _ if def.trains.iter().any(|&unit| trades(session, unit)) => {
                "A caravan sets out at once for your farthest city. Select caravans and right \
                 click your market or town center in another city to trade with it: they are \
                 paid gold at each end, more the farther apart the cities are."
                    .to_owned()
            }
            _ => "Right click the map or a farm, camp or mine to set a rally point.".to_owned(),
        };
        return Card::Train {
            building: one.id,
            units: def.trains.clone(),
            note,
            // A building that trains and researches (a barracks) researches
            // its units' upgrades.
            upgrades: def.researches.then_some(building),
            exchange: def.exchange,
        };
    }
    if def.researches {
        let researched = one
            .owner
            .and_then(|owner| snapshot.players.iter().find(|p| p.id == owner))
            .map(|p| p.researched_techs.as_slice())
            .unwrap_or_default();
        let notes = match (def.boost, session.info.as_ref()) {
            // A temple: the town center it arms.
            (None, Some(info)) if def.arms_city.is_some() => {
                let range = def.arms_city.map_or(0.0, |attack| attack.range)
                    + one
                        .owner
                        .and_then(|o| snapshot.players.iter().find(|p| p.id == o))
                        .map_or(0, |owner| info.modifiers(owner, snapshot).city_range_bonus)
                        as f32;
                vec![format!(
                    "While it stands, this city's town center shoots at enemies within {range:.0} tiles of its walls. Religion reaches further; taxation pays gold for your land."
                )]
            }
            (Some(boost), Some(info)) => {
                let mods = match one
                    .owner
                    .and_then(|o| snapshot.players.iter().find(|p| p.id == o))
                {
                    Some(owner) => info.modifiers(owner, snapshot),
                    None => sim::Modifiers::from_techs(researched, info.tech_tree()),
                };
                let area = if boost.lands {
                    "anywhere on this city's lands"
                } else {
                    "in this city"
                };
                vec![format!(
                    "{} {area} produce {}% more. Upgrades researched here count for every {} you have.",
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
    let mut lines = vec![def.description.clone()];
    if def.is_wonder() {
        lines.push(WONDER_UNTOUCHABLE.to_owned());
    }
    Card::Note {
        title: def.name.clone(),
        lines,
    }
}

/// The tile that lets the units working inside a building out (a
/// university's scholars), `now` of them, as citizens.
fn let_out_tile(session: &SimSession, workers: UnitType, now: u32) -> Tile {
    let who = worker_word(session, workers);
    Tile {
        title: "Let out".to_owned(),
        subtitle: format!("{now} inside"),
        tooltip: if now > 0 {
            format!(
                "Let every {who} out. They come out as citizens, who build, gather and fight \
                 back like any other, and bring in no more knowledge until they are called back."
            )
        } else {
            format!("No {who}s are inside.")
        },
        enabled: now > 0,
        ..Default::default()
    }
}

/// The citizens of `me` who were let out of a building `workers` work
/// inside (a university's scholars), those nearest `at` first.
fn let_out_of(
    snapshot: &WorldSnapshot,
    me: PlayerId,
    workers: UnitType,
    at: [f32; 3],
) -> Vec<EntityId> {
    let mut out: Vec<(f32, EntityId)> = snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(me) && e.vocation == Some(workers) && e.inside.is_none())
        .map(|e| {
            let (dx, dz) = (e.position[0] - at[0], e.position[2] - at[2]);
            (dx * dx + dz * dz, e.id)
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    out.into_iter().map(|(_, id)| id).collect()
}

/// What the units that work inside a building are called in a sentence
/// ("scholar").
fn worker_word(session: &SimSession, workers: UnitType) -> String {
    session
        .info
        .as_ref()
        .and_then(|info| info.unit_def(workers))
        .map_or_else(|| "worker".to_owned(), |def| def.name.to_lowercase())
}

/// The tile that calls the units let out of a building back into it (a
/// university's scholars, `who`): `out` of them are outside, and it has
/// `free` places.
fn call_back_tile(who: &str, out: usize, free: usize) -> Tile {
    let coming = out.min(free);
    Tile {
        title: "Call back".to_owned(),
        subtitle: format!("{out} out"),
        tooltip: match (out, free) {
            (0, _) => format!("No {who} you let out is outside."),
            (_, 0) => "No place inside is free.".to_owned(),
            _ if coming < out => format!(
                "Call {coming} of the {out} {who}s you let out back in, the nearest first: \
                 there is no room for more. Or select some and right click this building."
            ),
            (1, _) => format!(
                "Call the {who} you let out back in. Or select it and right click this building."
            ),
            _ => format!(
                "Call the {out} {who}s you let out back in. Or select some and right click \
                 this building."
            ),
        },
        enabled: coming > 0,
        ..Default::default()
    }
}

/// A castle's card: how many soldiers are inside, its arrows, its border.
fn garrison_card(
    snapshot: &WorldSnapshot,
    one: &EntitySnapshot,
    def: &BuildingDef,
    garrison: &shared::GarrisonDef,
    tick_rate: u32,
) -> Card {
    let inside = snapshot
        .entities
        .iter()
        .filter(|e| e.inside == Some(one.id))
        .count() as u32;
    let mut notes = vec![format!(
        "{inside} of {} soldiers inside. Select soldiers and right click it to garrison them.",
        garrison.capacity
    )];
    if let Some(attack) = def.attack {
        let seconds = attack.cooldown_ticks as f32 / tick_rate.max(1) as f32;
        notes.push(format!(
            "Shoots {} arrows every {seconds:.0} s at enemies within {:.0} tiles of its walls, \
             one more for each soldier inside (up to {}).",
            attack.volley(inside),
            attack.range,
            attack.max_arrows
        ));
    }
    if def.border_push > 0 {
        notes.push(format!(
            "Pushes this city's border {} tiles further out.",
            def.border_push
        ));
    }
    Card::Garrison {
        building: one.id,
        inside,
        capacity: garrison.capacity,
        notes,
    }
}

const GATE_PANEL_INTRO: &str =
    "Your units pass through; fit stronger weapons here as your empire advances.";

/// Lines under the gate tiles: the fitted note, or a short line when none.
fn gate_panel_under_tiles(notes: &[String]) -> Vec<&str> {
    if notes.is_empty() {
        vec![GATE_PANEL_INTRO]
    } else {
        notes.iter().map(String::as_str).collect()
    }
}

/// A range in tiles from the data: "6", "6.5".
pub(crate) fn format_range_tiles(range: f32) -> String {
    let rounded = (range * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

/// What a fitted gate does, as the tile's tooltip and the card's notes
/// both say it (lower case; it follows a colon): "fires 1 arrow every
/// 2.5 seconds within 6 tiles of its walls".
fn gate_shooting(fitting: &shared::GateUpgradeDef, tick_rate: u32) -> String {
    let attack = fitting.attack;
    let volley = fitting.kind.volley_phrase(attack.arrows);
    format!(
        "fires {volley} every {} within {} tiles of its walls",
        seconds_label(attack.cooldown_ticks, tick_rate),
        format_range_tiles(attack.range)
    )
}

/// Why `player` can't fit `fitting` to `gate` yet, besides its price.
fn gate_upgrade_blocker(
    fitting: &shared::GateUpgradeDef,
    fitted: &[GateUpgrade],
    player: &PlayerSnapshot,
    info: &crate::session::MatchInfo,
) -> Option<String> {
    if let Some(req) = fitting.requires {
        if !fitted.contains(&req) {
            return Some(format!("Needs {}", req.label()));
        }
    }
    if let Some(age) = &fitting.required_age {
        let tree = info.tech_tree();
        if !tree.age_reached(&player.current_age.0, age) {
            let name = tree
                .get_age(age)
                .map_or(age.as_str(), |age| age.name.as_str());
            return Some(format!("Needs the {name}"));
        }
    }
    None
}

/// A gate's card: what it does, and what each fitting it has does.
fn gate_card(one: &EntitySnapshot, def: &BuildingDef, tick_rate: u32) -> Card {
    let notes = def
        .gate_upgrades
        .iter()
        .filter(|fitting| one.gate_upgrades.contains(&fitting.kind))
        .max_by_key(|fitting| fitting.kind.tier())
        .map(|fitting| {
            format!(
                "Fitted with {}: {}.",
                fitting.kind.label(),
                gate_shooting(fitting, tick_rate)
            )
        })
        .into_iter()
        .collect();
    Card::Gate {
        building: one.id,
        notes,
    }
}

/// What a finished wonder's card says about attacking it.
const WONDER_UNTOUCHABLE: &str =
    "A wonder can't be attacked: it changes hands only with the city it stands in.";

/// "Farms", "Lumber camps", "Mines": the workplaces a resource's city
/// building boosts.
fn workplaces_word(resource: shared::ResourceType) -> &'static str {
    match resource {
        shared::ResourceType::Food => "Farms",
        shared::ResourceType::Wood => "Lumber camps",
        shared::ResourceType::Stone => "Mines",
        shared::ResourceType::Gold => "Fishing boats",
        shared::ResourceType::Knowledge => "Scholars",
        shared::ResourceType::Oil => "Oil wells",
    }
}

/// Why `player` can't found another city, if they are at their limit.
fn city_limit_reached(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
) -> Option<String> {
    let (towns, limit) = super::limits::cities(session, snapshot, player)?;
    (towns >= limit).then(|| {
        format!("At the city limit ({towns} of {limit}). Civic research at a library raises it")
    })
}

/// A technology's description, and the buildings it unlocks if any: "…
/// Unlocks the granary, lumber mill and smelter".
fn with_unlocks(description: &str, unlocks: &[&BuildingDef]) -> String {
    let names: Vec<String> = unlocks.iter().map(|def| def.name.to_lowercase()).collect();
    match names.as_slice() {
        [] => description.to_owned(),
        [one] => format!("{description}\nUnlocks the {one}"),
        [rest @ .., last] => format!("{description}\nUnlocks the {} and {last}", rest.join(", ")),
    }
}

/// "Research: 40 seconds"; a half second is shown ("2.5 seconds"), and
/// whole seconds stay whole.
fn seconds_label(ticks: u32, tick_rate: u32) -> String {
    let rate = tick_rate.max(1);
    let tenths = (ticks * 10 + rate / 2) / rate;
    if tenths.is_multiple_of(10) {
        format!("{} seconds", tenths / 10)
    } else {
        format!("{}.{} seconds", tenths / 10, tenths % 10)
    }
}

fn resource_word(resource: shared::ResourceType) -> &'static str {
    resource.word()
}

/// Why `player` can't lay `def` anywhere now, besides its price: an age
/// they haven't reached, a wonder someone has finished or that they are
/// building already, or a price bigger than they can store.
fn build_blocker(
    def: &BuildingDef,
    player: &PlayerSnapshot,
    snapshot: &WorldSnapshot,
    info: &crate::session::MatchInfo,
    roster: &crate::session::MatchRoster,
) -> Option<String> {
    if let Some(taken) = wonder_taken(def, player, snapshot, roster) {
        return Some(taken);
    }
    if let Some(age) = &def.required_age {
        let tree = info.tech_tree();
        if !tree.age_reached(&player.current_age.0, age) {
            let name = tree
                .get_age(age)
                .map_or(age.as_str(), |age| age.name.as_str());
            return Some(format!("Needs the {name}"));
        }
    }
    storage_blocker(&def.cost, &player.storage, &player.resources)
}

/// Why a wonder is no longer the player's to lay, whatever else they do:
/// someone has finished it, or they are building it already.
fn wonder_taken(
    def: &BuildingDef,
    player: &PlayerSnapshot,
    snapshot: &WorldSnapshot,
    roster: &crate::session::MatchRoster,
) -> Option<String> {
    if !def.is_wonder() {
        return None;
    }
    let finished = snapshot.entities.iter().find(|e| {
        e.entity_type == EntityType::Building(def.building_type) && e.construction.is_none()
    });
    if let Some(wonder) = finished {
        return Some(match wonder.owner {
            Some(owner) if owner == player.id => "You have built it".to_owned(),
            Some(owner) => format!("Built by {}", roster.empire_name(owner)),
            None => "Already built".to_owned(),
        });
    }
    let building = snapshot.entities.iter().any(|e| {
        e.entity_type == EntityType::Building(def.building_type) && e.owner == Some(player.id)
    });
    building.then(|| shared::SiteProblem::AlreadyBuilding.describe())
}

/// Why a price can't be paid however long one saves: more of a resource
/// than `storage` holds, and where to keep more. Not when the player already
/// `held` that much, as a refund (paid in full, past storage) can leave them.
fn storage_blocker(
    price: &ResourceBundle,
    storage: &ResourceBundle,
    held: &ResourceBundle,
) -> Option<String> {
    let resource = ResourceType::ALL.into_iter().find(|&resource| {
        price.get(resource) > storage.get(resource) && price.get(resource) > held.get(resource)
    })?;
    let storehouse = match resource {
        ResourceType::Food => BuildingType::Granary,
        ResourceType::Wood => BuildingType::LumberMill,
        ResourceType::Stone => BuildingType::Smelter,
        ResourceType::Gold => BuildingType::Dockyard,
        ResourceType::Knowledge => BuildingType::University,
        ResourceType::Oil => BuildingType::OilWell,
    };
    Some(format!(
        "You can store only {} {}: build a {} or research Commerce",
        storage.get(resource),
        resource.word(),
        storehouse.noun(),
    ))
}

/// "4 minutes with 10 builders": how long a wonder takes with a full crew.
fn crew_time(def: &BuildingDef, tick_rate: u32) -> String {
    let crew = def.max_builders.unwrap_or(1).max(1);
    let seconds = def.build_ticks / crew / tick_rate.max(1);
    let time = if seconds >= 120 && seconds.is_multiple_of(60) {
        format!("{} minutes", seconds / 60)
    } else if seconds >= 90 {
        format!("{:.1} minutes", seconds as f32 / 60.0)
    } else {
        format!("{seconds} seconds")
    };
    format!("{time} with {crew} builders")
}

fn build_tile(
    def: &BuildingDef,
    player: &PlayerSnapshot,
    placement: &BuildingPlacementState,
) -> Tile {
    let short = cost::shortfall(&def.cost, &player.resources);
    Tile {
        title: def.name.clone(),
        tooltip: def.description.clone(),
        price: Some(def.cost),
        short,
        enabled: short == ResourceBundle::ZERO,
        selected: placement.placing == Some(def.building_type),
        ..Default::default()
    }
}

/// A row of the research table: a line (or the ages, or the techs outside
/// any line) and its levels in order.
struct ResearchRow {
    label: String,
    /// (age or tech id, cell)
    cells: Vec<(String, Tile)>,
    /// For a ladder (the ages, a line): the level of its first cell, so a
    /// table too wide for names can number its cells instead.
    first_level: Option<usize>,
}

/// The market's table: a row for each resource the player may trade, with
/// what a lot costs to buy and pays when sold, at the prices everyone shares,
/// in the cells' titles (a short cell has room for nothing else).
/// A cell's id is the deal and the resource ([`exchange_order`]).
fn exchange_rows(
    session: &SimSession,
    market: &shared::MarketPrices,
    player: &PlayerSnapshot,
) -> Vec<ResearchRow> {
    let Some(info) = session.info.as_ref() else {
        return Vec::new();
    };
    let lot = shared::LOT;
    let gold = shared::ResourceType::Gold;
    shared::TRADED
        .into_iter()
        .filter(|&resource| info.market_trades(&player.current_age, resource))
        .filter_map(|resource| {
            let word = resource_word(resource);
            let buy = market.gold_for(resource, shared::Deal::Buy)?;
            let sell = market.gold_for(resource, shared::Deal::Sell)?;
            let have = player.resources.get(resource);
            let room = player.storage.get(resource).saturating_sub(have);
            let gold_room = player
                .storage
                .get(gold)
                .saturating_sub(player.resources.get(gold));
            let mut cost = ResourceBundle::ZERO;
            cost.set(gold, buy);
            let short = cost::shortfall(&cost, &player.resources);
            let buy_blocker = if room < lot {
                Some(format!("No room for {lot} more {word}"))
            } else if short != ResourceBundle::ZERO {
                Some(format!("Needs {} more gold", short.gold))
            } else {
                None
            };
            let sell_blocker = if have < lot {
                Some(format!("Needs {lot} {word}"))
            } else if gold_room < sell {
                Some("No room for the gold".to_owned())
            } else {
                None
            };
            let buy_tile = Tile {
                title: format!("Buy {buy}"),
                tooltip: format!(
                    "Buy {lot} {word} for {buy} gold. Each lot anyone buys makes {word} dearer."
                ),
                enabled: buy_blocker.is_none(),
                subtitle: buy_blocker.clone().unwrap_or_default(),
                blocker: buy_blocker,
                ..Default::default()
            };
            let sell_tile = Tile {
                title: format!("Sell {sell}"),
                subtitle: sell_blocker.clone().unwrap_or_default(),
                tooltip: format!(
                    "Sell {lot} {word} for {sell} gold. Each lot anyone sells makes {word} \
                     cheaper."
                ),
                enabled: sell_blocker.is_none(),
                blocker: sell_blocker,
                ..Default::default()
            };
            let trend = match market.change_percent(resource).unwrap_or(0) {
                0 => String::new(),
                up if up > 0 => format!(" +{up}%"),
                down => format!(" {down}%"),
            };
            Some(ResearchRow {
                label: format!("{}{trend}", capitalised(word)),
                cells: vec![
                    (format!("buy:{word}"), buy_tile),
                    (format!("sell:{word}"), sell_tile),
                ],
                first_level: None,
            })
        })
        .collect()
}

/// The trade a cell of [`exchange_rows`] stands for.
fn exchange_order(market: EntityId, id: &str) -> Option<GameCommand> {
    let (deal, word) = id.split_once(':')?;
    let deal = match deal {
        "buy" => shared::Deal::Buy,
        "sell" => shared::Deal::Sell,
        _ => return None,
    };
    let resource = shared::TRADED
        .into_iter()
        .find(|&resource| resource_word(resource) == word)?;
    Some(GameCommand::Exchange {
        market,
        resource,
        deal,
    })
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The heading for a research line.
fn line_label(line: &str) -> String {
    match line {
        "granary" => "Farming".to_owned(),
        "lumber_mill" => "Woodcutting".to_owned(),
        "smelter" => "Quarrying".to_owned(),
        _ => {
            let mut chars = line.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        }
    }
}

/// What advancing into `age` does, for its tooltip: a new era if it starts
/// one, the population cap and storage it raises, and what it opens
/// (buildings, wonders, unit upgrades, the next Library level).
fn age_about(info: &crate::session::MatchInfo, age: &sim::AgeDef, raise: u32) -> String {
    let tree = info.tech_tree();
    let mut lines = vec![format!("Advance to the {}.", age.name)];
    let new_era = tree
        .age_before(age)
        .is_some_and(|before| before.era != age.era);
    if let Some(era) = tree.era(age.era).filter(|_| new_era) {
        lines.push(format!("A new era: the {}.", era.name));
    }
    let storage: u32 = age
        .effects
        .iter()
        .map(|effect| match effect {
            shared::Effect::StorageBonus { amount } => *amount,
            _ => 0,
        })
        .sum();
    let mut raises = vec![format!("population cap +{raise}")];
    if storage > 0 {
        raises.push(format!("storage +{storage} of each resource"));
    }
    lines.push(format!("Raises the {}.", raises.join(", and the ")));
    let defs: Vec<&shared::BuildingDef> = BuildingType::ALL
        .into_iter()
        .filter_map(|b| info.building_def(b))
        .filter(|def| def.required_age.as_deref() == Some(age.id.as_str()))
        .collect();
    let named = |wonder: bool| -> Vec<String> {
        defs.iter()
            .filter(|def| def.is_wonder() == wonder)
            .map(|def| def.name.clone())
            .collect()
    };
    let (buildings, wonders) = (named(false), named(true));
    if !buildings.is_empty() {
        lines.push(format!("Opens: {}.", buildings.join(", ")));
    }
    if !wonders.is_empty() {
        lines.push(format!("Wonders: {}.", wonders.join(", ")));
    }
    let upgrades: Vec<String> = tree
        .techs
        .iter()
        .filter(|tech| tech.researched_at != BuildingType::Library)
        .filter(|tech| tree.age_of_tech(tech).id == age.id)
        .filter(|tech| {
            tech.effects
                .iter()
                .any(|effect| matches!(effect, shared::Effect::UnitUpgrade { .. }))
        })
        .map(|tech| tech.name.clone())
        .collect();
    if !upgrades.is_empty() {
        lines.push(format!("Upgrades: {}.", upgrades.join(", ")));
    }
    lines.push(format!(
        "And level {} of the Library's research.",
        roman(age.order as usize)
    ));
    lines.join("\n")
}

/// `n` in Roman numerals (to 39).
fn roman(n: usize) -> String {
    let mut out = "X".repeat(n / 10);
    out.push_str(["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX"][n % 10]);
    out
}

/// Everything researched at `building_type`, as a table: the ages (at a
/// library), then each line, then any techs outside a line. Every level is
/// there: done, under way, queued behind something else, ready, short of
/// resources, or locked (with what it needs), at the player's discounted
/// price. Nothing more can be ordered while every queue it could go to is
/// full (`queue_full`).
fn research_rows(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
    building_type: BuildingType,
    queue_full: bool,
    tier_pictures: &HashMap<(UnitType, u8), theme::Portrait>,
) -> Vec<ResearchRow> {
    let Some(info) = session.info.as_ref() else {
        return Vec::new();
    };
    let tree = info.tech_tree();
    let tick_rate = session.tick_rate;
    // Research queued anywhere, and how far along it is if it is under way:
    // first in its building's queue. The rest waits its turn.
    let mut queued: HashMap<String, Option<f32>> = HashMap::new();
    for queue in snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player.id))
        .filter_map(|e| e.production_queue.as_ref())
    {
        for (i, item) in queue.items.iter().enumerate() {
            if let QueueKind::Research(id) = &item.kind {
                let done = (i == 0)
                    .then(|| 1.0 - item.ticks_remaining as f32 / item.total_ticks.max(1) as f32);
                queued.insert(id.clone(), done);
            }
        }
    }
    let discount = info.modifiers(player, snapshot).research_discount();
    let current = tree.get_age(&player.current_age.0).map_or(0, |a| a.order);

    let cell = |id: &str, title: &str, about: &str, done: bool, locked: Option<String>| {
        let price = tree.research_price(id, discount);
        let time = price.as_ref().map_or(String::new(), |(_, ticks)| {
            let mut text = seconds_label(*ticks, tick_rate);
            if discount > 0 {
                text.push_str(&format!(" ({discount}% off)"));
            }
            text
        });
        let cost = price.as_ref().map(|(cost, _)| *cost);
        let tile = if done {
            Tile {
                title: title.to_owned(),
                subtitle: "Researched".to_owned(),
                tooltip: about.to_owned(),
                done: true,
                ..Default::default()
            }
        } else if let Some(&progress) = queued.get(id) {
            let (subtitle, tooltip) = match progress {
                Some(_) => ("In progress", about.to_owned()),
                None => (
                    "Queued",
                    format!("{about}\nQueued: it starts when what is ahead of it is done."),
                ),
            };
            Tile {
                title: title.to_owned(),
                subtitle: subtitle.to_owned(),
                tooltip,
                price: cost,
                time,
                selected: true,
                progress,
                ..Default::default()
            }
        } else {
            let blocker = locked.or_else(|| queue_full.then(|| "Queue full".to_owned()));
            let short = cost.map_or(ResourceBundle::ZERO, |cost| {
                cost::shortfall(&cost, &player.resources)
            });
            Tile {
                title: title.to_owned(),
                tooltip: about.to_owned(),
                price: cost,
                time,
                short,
                enabled: blocker.is_none() && short == ResourceBundle::ZERO,
                blocker,
                ..Default::default()
            }
        };
        (id.to_owned(), tile)
    };

    let mut rows = Vec::new();
    let mut ages: Vec<_> = tree
        .ages
        .iter()
        .filter(|a| a.researched_at == building_type && a.order > 1)
        .collect();
    ages.sort_by_key(|a| a.order);
    if !ages.is_empty() {
        let cells = ages
            .iter()
            .map(|age| {
                let before = tree.ages.iter().find(|a| a.order + 1 == age.order);
                let raise = age
                    .population_cap
                    .saturating_sub(before.map_or(0, |a| a.population_cap));
                let about = age_about(info, age, raise);
                // The age before first; then, for the next one, this age's
                // Library research.
                let locked = if age.order > current + 1 {
                    before.map(|a| format!("Needs the {}", a.name))
                } else if age.order == current + 1 {
                    tree.advance_needs(&player.current_age.0, age, &player.researched_techs)
                } else {
                    None
                };
                cell(&age.id, &age.name, &about, age.order <= current, locked)
            })
            .collect();
        rows.push(ResearchRow {
            label: "Ages".to_owned(),
            cells,
            // The first age everyone starts in has no cell.
            first_level: Some(2),
        });
    }
    let here: Vec<_> = tree
        .techs
        .iter()
        .filter(|t| t.researched_at == building_type)
        .collect();
    let mut lines: Vec<&str> = Vec::new();
    for tech in &here {
        if let Some(line) = tech.line.as_deref() {
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    let tech_cell = |tech: &sim::TechDef| {
        let done = player.researched_techs.contains(&tech.id);
        let locked = tree.locked_because(&tech.id, &player.current_age.0, &player.researched_techs);
        let about = with_unlocks(&tech.description, &info.unlocked_by(&tech.id));
        let (id, mut tile) = cell(&tech.id, &tech.name, &about, done, locked);
        // An upgrade shows the unit it makes.
        tile.picture = tech.effects.iter().find_map(|effect| match effect {
            shared::Effect::UnitUpgrade { unit, tier } => {
                tier_pictures.get(&(*unit, *tier)).copied()
            }
            _ => None,
        });
        (id, tile)
    };
    for line in lines {
        // A unit line goes by its first tier's name ("Hoplite").
        let unit_line = here
            .iter()
            .filter(|t| t.line.as_deref() == Some(line))
            .flat_map(|t| &t.effects)
            .find_map(|effect| match effect {
                shared::Effect::UnitUpgrade { unit, .. } => info.unit_def(*unit),
                _ => None,
            });
        rows.push(ResearchRow {
            label: unit_line.map_or_else(|| line_label(line), |def| def.name.clone()),
            cells: here
                .iter()
                .filter(|t| t.line.as_deref() == Some(line))
                .map(|t| tech_cell(t))
                .collect(),
            // A unit's first upgrade is its second tier.
            first_level: Some(if unit_line.is_some() { 2 } else { 1 }),
        });
    }
    let others: Vec<_> = here
        .iter()
        .filter(|t| t.line.is_none())
        .map(|t| tech_cell(t))
        .collect();
    if !others.is_empty() {
        rows.push(ResearchRow {
            label: "Other".to_owned(),
            cells: others,
            first_level: None,
        });
    }
    rows
}

/// The side of the picture at the top of an upgrade's tooltip.
const TOOLTIP_PICTURE: f32 = 96.0;

/// The most columns a research table shows names in; a wider one numbers
/// its ladders' cells.
const COLUMNS_WITH_NAMES: usize = 4;

/// The least share of the card a market's training column takes, so its
/// note reads beside the exchange.
const EXCHANGE_NOTE_SHARE: f32 = 0.3;

/// The most of the card a trainer's units take beside their upgrades.
const TRAIN_SHARE: f32 = 0.5;
/// Between the units and their upgrades.
const SIDE_GAP: f32 = 8.0;

/// Whether `player` has no room for more research at their buildings of
/// this kind: research goes to whichever of them, finished and settled,
/// has the shortest queue (the sim's `research`), so only when every one
/// is full.
fn research_full(snapshot: &WorldSnapshot, player: PlayerId, kind: BuildingType) -> bool {
    !snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player) && e.entity_type == EntityType::Building(kind))
        .filter(|e| e.construction.is_none() && e.assimilating.is_none())
        .filter_map(|e| e.production_queue.as_ref())
        .any(|queue| queue.items.len() < QUEUE_SIZE)
}

/// Width of the research table's row labels.
const ROW_LABEL_WIDTH: f32 = 92.0;
/// The narrowest cell a name goes in; narrower ones show numerals.
const NAMED_CELL: f32 = 40.0;
/// Height bounds of a research row.
const ROW_MAX: f32 = 44.0;
const ROW_MIN: f32 = 20.0;

/// The research table: a label cell, then a cell per level, rows touching.
/// Rows share the height left in the well. Returns the id clicked.
fn research_grid(ui: &mut egui::Ui, rows: &[ResearchRow], width: f32) -> Option<String> {
    let columns = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0).max(1);
    let room = ui.clip_rect().bottom() - (super::hud_bar::WELL_MARGIN.y - 1.0) - ui.cursor().top();
    let height = (room / rows.len().max(1) as f32).clamp(ROW_MIN, ROW_MAX);
    // Past four columns names don't fit: ladders show their levels in
    // numerals (the tooltip names them), and cells may be narrower.
    let numbered =
        columns > COLUMNS_WITH_NAMES || (width - ROW_LABEL_WIDTH) / (columns as f32) < NAMED_CELL;
    let least = if numbered { 26.0 } else { NAMED_CELL };
    let cell_width = ((width - ROW_LABEL_WIDTH) / columns as f32).max(least);
    let origin = ui.cursor().min;
    ui.allocate_exact_size(
        vec2(
            ROW_LABEL_WIDTH + cell_width * columns as f32,
            height * rows.len() as f32,
        ),
        egui::Sense::hover(),
    );
    let mut clicked = None;
    for (r, row) in rows.iter().enumerate() {
        let top = origin.y + r as f32 * height;
        let label =
            egui::Rect::from_min_size(egui::pos2(origin.x, top), vec2(ROW_LABEL_WIDTH, height));
        paint_row_label(ui, label, &row.label);
        for col in 0..columns {
            let rect = egui::Rect::from_min_size(
                egui::pos2(origin.x + ROW_LABEL_WIDTH + col as f32 * cell_width, top),
                vec2(cell_width, height),
            );
            let Some((id, tile)) = row.cells.get(col) else {
                paint_empty_cell(ui, rect);
                continue;
            };
            let response = ui.interact(rect, ui.id().with(("research", id)), egui::Sense::click());
            match row.first_level.filter(|_| numbered) {
                Some(first) => {
                    let short = Tile {
                        title: roman(first + col),
                        subtitle: String::new(),
                        price: None,
                        ..tile.clone()
                    };
                    paint_cell(ui, rect, &short, response.hovered());
                }
                None => paint_cell(ui, rect, tile, response.hovered()),
            }
            if response.clicked() && tile.enabled {
                clicked = Some(id.clone());
            }
            let response = response.on_hover_ui(|ui| icon_tooltip(ui, tile));
            if tile.enabled {
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        }
    }
    clicked
}

/// A row heading cell.
fn paint_row_label(ui: &egui::Ui, rect: egui::Rect, text: &str) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, palette::INK_DEEP);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, palette::GOLD_DIM.gamma_multiply(0.8)),
        egui::StrokeKind::Inside,
    );
    // Smaller until it fits ("Woodcutting" is long for the column).
    let room = rect.width() - 12.0;
    let mut size = 11.5;
    let mut galley = theme::display_galley(ui, text, size, 1.0, palette::GOLD);
    while galley.size().x > room && size > 8.0 {
        size -= 0.5;
        galley = theme::display_galley(ui, text, size, 0.6, palette::GOLD);
    }
    painter.with_clip_rect(rect.shrink(1.0)).galley(
        rect.left_center() + vec2(6.0, -galley.size().y / 2.0),
        galley,
        palette::GOLD,
    );
}

/// A cell with nothing in it (a line with fewer levels than the others).
fn paint_empty_cell(ui: &egui::Ui, rect: egui::Rect) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, palette::INK_DEEP.gamma_multiply(0.6));
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, palette::GOLD_DIM.gamma_multiply(0.35)),
        egui::StrokeKind::Inside,
    );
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
/// Largest and smallest side of an art cell, in points.
const ICON_MAX: f32 = 72.0;
const ICON_MIN: f32 = 40.0;

/// The smallest side a build menu tile is drawn at before its page is
/// split ([`page_of`]): smaller, its picture can't be made out.
const PAGE_ICON_MIN: f32 = 52.0;

/// The height left in the well below the cursor.
fn well_room(ui: &egui::Ui) -> f32 {
    ui.clip_rect().bottom() - (super::hud_bar::WELL_MARGIN.y - 1.0) - ui.cursor().top()
}

/// How many cells of [`PAGE_ICON_MIN`] fit in `width` and the height left.
fn tiles_that_fit(ui: &egui::Ui, width: f32) -> usize {
    let columns = (width / PAGE_ICON_MIN).floor().max(1.0) as usize;
    let rows = (well_room(ui) / PAGE_ICON_MIN).floor().max(1.0) as usize;
    columns * rows
}

/// A tile of a building type's page: a building, the next page, or back.
#[derive(Clone, Copy)]
enum MenuTile {
    Building(BuildingType),
    More,
    Back,
}

/// Which of a page's buildings are shown.
#[derive(Debug, PartialEq)]
struct Page {
    /// The buildings shown, by their place in the page's list.
    shown: std::ops::Range<usize>,
    /// This page, from 0, and how many there are.
    index: usize,
    count: usize,
}

/// The page `wanted` (wrapping round) of `buildings` buildings, when `fits`
/// tiles fit: all of them and Back if they fit, or else as many as fit
/// beside a More tile and Back, page by page (at least one each).
fn page_of(buildings: usize, fits: usize, wanted: usize) -> Page {
    if buildings < fits {
        return Page {
            shown: 0..buildings,
            index: 0,
            count: 1,
        };
    }
    let per = fits.saturating_sub(2).max(1);
    let count = buildings.div_ceil(per).max(1);
    let index = wanted % count;
    Page {
        shown: index * per..((index + 1) * per).min(buildings),
        index,
        count,
    }
}

/// The side of square cells that fits `count` of them, edge to edge, in
/// `width` and the height left in the well.
fn icon_side(ui: &egui::Ui, count: usize, width: f32) -> f32 {
    let room = well_room(ui);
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

/// Four gate fittings in one row: wide cells so names and lock reasons fit.
fn gate_upgrade_grid<'a>(
    ui: &mut egui::Ui,
    tiles: impl Iterator<Item = &'a Tile>,
    width: f32,
) -> Option<usize> {
    let tiles: Vec<&Tile> = tiles.collect();
    if tiles.is_empty() {
        return None;
    }
    let columns = tiles.len();
    let cell_w = (width / columns as f32).floor();
    let cell_h = 64.0_f32;
    match cells(ui, &tiles, vec2(cell_w, cell_h), columns) {
        Some(TileClick::Primary(index)) => Some(index),
        _ => None,
    }
}

/// Square art cells in a grid with no gaps (the build menu, units to
/// train). Hovering one shows its name, description and cost. Returns the
/// index of the one clicked.
fn icon_grid<'a>(
    ui: &mut egui::Ui,
    tiles: impl Iterator<Item = &'a Tile>,
    width: f32,
) -> Option<usize> {
    match icon_grid_clicks(ui, tiles, width) {
        Some(TileClick::Primary(index)) => Some(index),
        _ => None,
    }
}

/// [`icon_grid`], reporting left and right clicks.
fn icon_grid_clicks<'a>(
    ui: &mut egui::Ui,
    tiles: impl Iterator<Item = &'a Tile>,
    width: f32,
) -> Option<TileClick> {
    let tiles: Vec<&Tile> = tiles.collect();
    let side = icon_side(ui, tiles.len(), width);
    let columns = ((width / side).floor() as usize).max(1);
    cells(ui, &tiles, vec2(side, side), columns)
}

/// One row of text cells of `size`, with `label` before it, in the middle
/// of the row's height. Returns the index of the cell clicked. Each row has
/// its own ids, by its label: two rows' cells would otherwise share them,
/// and a pointer on one row would count for the other.
fn labelled_row(ui: &mut egui::Ui, label: &str, tiles: &[Tile], size: egui::Vec2) -> Option<usize> {
    let mut picked = None;
    ui.push_id(label, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let galley = theme::display_galley(ui, label, 13.0, 1.2, palette::GOLD);
            let (rect, _) = ui.allocate_exact_size(vec2(ARMY_LABEL, size.y), egui::Sense::hover());
            ui.painter().galley(
                rect.left_center() - vec2(0.0, galley.size().y / 2.0),
                galley,
                palette::GOLD,
            );
            let tiles: Vec<&Tile> = tiles.iter().collect();
            if let Some(TileClick::Primary(index)) = cells(ui, &tiles, size, tiles.len().max(1)) {
                picked = Some(index);
            }
        });
    });
    picked
}

/// Cells of `size`, `columns` to a row, with no gaps. Reports a click on
/// one.
fn cells(
    ui: &mut egui::Ui,
    tiles: &[&Tile],
    size: egui::Vec2,
    columns: usize,
) -> Option<TileClick> {
    let origin = ui.cursor().min;
    let rows = tiles.len().div_ceil(columns);
    ui.allocate_exact_size(
        vec2(
            columns.min(tiles.len()) as f32 * size.x,
            rows as f32 * size.y,
        ),
        egui::Sense::hover(),
    );
    let mut clicked = None;
    for (index, tile) in tiles.iter().enumerate() {
        let (row, col) = (index / columns, index % columns);
        let rect = egui::Rect::from_min_size(
            origin + vec2(col as f32 * size.x, row as f32 * size.y),
            size,
        );
        let response = ui.interact(rect, ui.id().with(("cell", index)), egui::Sense::click());
        paint_cell(ui, rect, tile, response.hovered());
        if response.clicked() && tile.enabled {
            clicked = Some(TileClick::Primary(index));
        } else if response.secondary_clicked() {
            clicked = Some(TileClick::Secondary(index));
        }
        let response = response.on_hover_ui(|ui| icon_tooltip(ui, tile));
        if tile.enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    clicked
}

/// Horizontal paint position for a centre-aligned wrapped galley: layout is
/// anchored at x = 0, so paint at the cell's centre x.
fn centered_wrap_galley_x(cell_center_x: f32) -> f32 {
    cell_center_x
}

fn wrapped_subtitle_galley(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    color: Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: FontId::proportional(size),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = max_width;
    job.halign = egui::Align::Center;
    painter.layout_job(job)
}

struct WrappedGalleyAt {
    y: f32,
    galley: Arc<egui::Galley>,
}

struct WrappedTextCellPlan {
    center_x: f32,
    title: WrappedGalleyAt,
    subtitle: Option<WrappedGalleyAt>,
    sub_color: Color32,
    price: Option<cost::Fitted>,
    price_y: Option<f32>,
}

#[cfg(test)]
impl WrappedTextCellPlan {
    fn painted_horizontal_bounds(&self, at: &WrappedGalleyAt) -> (f32, f32) {
        let x = centered_wrap_galley_x(self.center_x);
        (x + at.galley.rect.left(), x + at.galley.rect.right())
    }
}

fn plan_wrapped_text_cell(
    ui: &egui::Ui,
    painter: &egui::Painter,
    rect: egui::Rect,
    tile: &Tile,
    usable: bool,
    color: Color32,
) -> WrappedTextCellPlan {
    let room = rect.width() - 8.0;
    let price = tile
        .price
        .filter(|_| tile.subtitle.is_empty() && !tile.done)
        .map(|price| {
            let colour = if usable {
                palette::PARCHMENT_DIM
            } else {
                palette::PARCHMENT_DIM.gamma_multiply(0.75)
            };
            cost::fit(painter, &price, colour, &tile.short, room, 10.5, 7.5)
        });
    let two_lines = rect.height() >= 36.0 && (!tile.subtitle.is_empty() || price.is_some());
    let sub_color = if usable || tile.done {
        palette::PARCHMENT_DIM
    } else {
        palette::DANGER.gamma_multiply(0.8)
    };
    let sub_galley = if let (true, Some(_price)) = (two_lines, &price) {
        None
    } else if two_lines {
        let mut sub_size = 9.0;
        let mut sub_galley =
            wrapped_subtitle_galley(painter, &tile.subtitle, sub_size, sub_color, room);
        let max_sub_h = (rect.height() * 0.45).max(14.0);
        while sub_galley.size().y > max_sub_h && sub_size > 7.0 {
            sub_size -= 0.5;
            sub_galley =
                wrapped_subtitle_galley(painter, &tile.subtitle, sub_size, sub_color, room);
        }
        Some(sub_galley)
    } else {
        None
    };
    let sub_h = sub_galley
        .as_ref()
        .map(|g| g.size().y)
        .unwrap_or_else(|| price.as_ref().map(|p| p.height()).unwrap_or(0.0));
    let below = price
        .as_ref()
        .filter(|_| two_lines)
        .map_or(0.0, |price| (price.height() - 12.0).max(0.0));
    let gap = if two_lines { 3.0 } else { 0.0 };
    let title_max_h = (rect.height() - sub_h - gap - 4.0 - below).max(12.0);
    let mut size = (rect.height() * 0.46).clamp(8.0, 12.5);
    let mut title = theme::display_galley_wrap(ui, &tile.title, size, 0.4, color, room);
    while (title.size().y > title_max_h || title.size().x > room + 0.5) && size > 7.5 {
        size -= 0.5;
        title = theme::display_galley_wrap(ui, &tile.title, size, 0.4, color, room);
    }
    let title_h = title.size().y;
    let block_h = title_h + if two_lines { gap + sub_h } else { 0.0 };
    let block_top = rect.center().y - block_h / 2.0 - below / 2.0;
    let subtitle = sub_galley.map(|galley| WrappedGalleyAt {
        y: block_top + title_h + gap,
        galley,
    });
    let price_y = price
        .as_ref()
        .filter(|_| two_lines)
        .map(|_| block_top + title_h + gap + 2.0 - below / 2.0);
    WrappedTextCellPlan {
        center_x: rect.center().x,
        title: WrappedGalleyAt {
            y: block_top,
            galley: title,
        },
        subtitle,
        sub_color,
        price,
        price_y,
    }
}

/// Text cells with [`Tile::wrap`]: display-font title and subtitle, each
/// wrapped and centred, sized to stay inside `rect`.
fn paint_wrapped_text_cell(
    ui: &egui::Ui,
    painter: &egui::Painter,
    rect: egui::Rect,
    tile: &Tile,
    usable: bool,
    color: Color32,
) {
    let plan = plan_wrapped_text_cell(ui, painter, rect, tile, usable, color);
    let clip = painter.with_clip_rect(rect.shrink(2.0));
    let x = centered_wrap_galley_x(plan.center_x);
    clip.galley(egui::pos2(x, plan.title.y), plan.title.galley, color);
    if let (Some(price), Some(y)) = (&plan.price, plan.price_y) {
        price.paint(&clip, egui::pos2(plan.center_x, y));
    } else if let Some(sub) = plan.subtitle {
        clip.galley(egui::pos2(x, sub.y), sub.galley, plan.sub_color);
    }
}

/// One cell of the card: its art, or its name (with a line under it when
/// the cell is tall enough). Done cells are marked with a tick, cells under
/// way fill a strip along the bottom, and cells that can't be used get a
/// red strip (short of resources) or a dimmed face (locked).
fn paint_cell(ui: &egui::Ui, rect: egui::Rect, tile: &Tile, hovered: bool) {
    let painter = ui.painter();
    let hovered = hovered && tile.enabled;
    let fill = if tile.done {
        palette::CARD_SELECTED.gamma_multiply(0.7)
    } else if tile.selected {
        palette::CARD_SELECTED
    } else if hovered {
        palette::BUTTON_HOVER
    } else {
        palette::BUTTON
    };
    painter.rect_filled(rect, 0.0, fill);
    let usable = tile.enabled || tile.selected;
    match tile.icon {
        Some(portrait) => {
            let tint = match (usable || tile.done, hovered) {
                (false, _) => Color32::from_gray(95),
                (true, true) => Color32::WHITE,
                (true, false) => Color32::from_gray(215),
            };
            portrait.paint(painter, rect.shrink(1.0), tint);
            // A name across the bottom, on a dark strip.
            if let Some(caption) = &tile.caption {
                let color = if hovered {
                    palette::GOLD_BRIGHT
                } else {
                    palette::PARCHMENT
                };
                let galley = theme::display_galley(ui, caption, 11.0, 0.4, color);
                let strip = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 1.0, rect.bottom() - galley.size().y - 4.0),
                    rect.right_bottom() - vec2(1.0, 1.0),
                );
                painter.rect_filled(strip, 0.0, Color32::from_black_alpha(150));
                painter.galley(
                    egui::pos2(
                        strip.center().x - galley.size().x / 2.0,
                        strip.center().y - galley.size().y / 2.0,
                    ),
                    galley,
                    color,
                );
            }
        }
        None => {
            let color = if tile.done {
                palette::GOLD
            } else if hovered || tile.selected {
                palette::GOLD_BRIGHT
            } else if usable {
                palette::PARCHMENT
            } else {
                palette::PARCHMENT_DIM.gamma_multiply(0.75)
            };
            let room = rect.width() - 8.0;
            // Under the title: its subtitle, or else its price.
            let price = tile
                .price
                .filter(|_| tile.subtitle.is_empty() && !tile.done)
                .map(|price| {
                    let colour = if usable {
                        palette::PARCHMENT_DIM
                    } else {
                        palette::PARCHMENT_DIM.gamma_multiply(0.75)
                    };
                    cost::fit(painter, &price, colour, &tile.short, room, 10.5, 7.5)
                });
            if tile.wrap {
                paint_wrapped_text_cell(ui, painter, rect, tile, usable, color);
            } else {
                let two_lines =
                    rect.height() >= 36.0 && (!tile.subtitle.is_empty() || price.is_some());
                // As large as the cell's height allows, then smaller until the
                // name fits its width; past the smallest readable size, cut
                // short (the tooltip has it in full).
                let mut size = (rect.height() * 0.46).clamp(10.0, 12.5);
                let mut galley = theme::display_galley(ui, &tile.title, size, 0.4, color);
                while galley.size().x > room && size > 8.0 {
                    size -= 0.5;
                    galley = theme::display_galley(ui, &tile.title, size, 0.4, color);
                }
                if galley.size().x > room {
                    galley = theme::display_galley_within(ui, &tile.title, size, 0.4, color, room);
                }
                // A price on two lines pushes the title up to make room.
                let below = price
                    .as_ref()
                    .filter(|_| two_lines)
                    .map_or(0.0, |price| (price.height() - 12.0).max(0.0));
                let title_y = if two_lines {
                    rect.center().y - galley.size().y + 1.0 - below / 2.0
                } else {
                    rect.center().y - galley.size().y / 2.0
                };
                let x = rect.center().x - galley.size().x.min(rect.width() - 6.0) / 2.0;
                painter.with_clip_rect(rect.shrink(2.0)).galley(
                    egui::pos2(x, title_y),
                    galley,
                    color,
                );
                if let (true, Some(price)) = (two_lines, &price) {
                    let top = egui::pos2(rect.center().x, rect.center().y + 2.0 - below / 2.0);
                    price.paint(&painter.with_clip_rect(rect.shrink(2.0)), top);
                } else if two_lines {
                    let sub_color = if usable || tile.done {
                        palette::PARCHMENT_DIM
                    } else {
                        palette::DANGER.gamma_multiply(0.8)
                    };
                    // Shrinks to fit: three resources don't fit at the usual size.
                    let room = rect.width() - 8.0;
                    let mut sub_size = 10.0;
                    let wide = painter
                        .layout_no_wrap(
                            tile.subtitle.clone(),
                            FontId::proportional(sub_size),
                            sub_color,
                        )
                        .size()
                        .x;
                    if wide > room {
                        sub_size = (sub_size * room / wide).max(7.0);
                    }
                    painter.with_clip_rect(rect.shrink(2.0)).text(
                        egui::pos2(rect.center().x, rect.center().y + 2.0),
                        Align2::CENTER_TOP,
                        &tile.subtitle,
                        FontId::proportional(sub_size),
                        sub_color,
                    );
                }
            }
        }
    }
    if tile.done {
        // A tick in the corner.
        let c = rect.right_top() + vec2(-8.0, 8.0);
        let tick = Stroke::new(1.8_f32, palette::GOLD_BRIGHT);
        painter.line_segment([c + vec2(-4.0, 0.0), c + vec2(-1.2, 3.0)], tick);
        painter.line_segment([c + vec2(-1.2, 3.0), c + vec2(4.0, -3.5)], tick);
    } else if let Some(progress) = tile.progress {
        let strip = egui::Rect::from_min_max(
            rect.left_bottom() + vec2(1.0, -4.0),
            rect.right_bottom() - vec2(1.0, 1.0),
        );
        painter.rect_filled(strip, 0.0, palette::INK_DEEP);
        let filled = egui::Rect::from_min_max(
            strip.min,
            egui::pos2(
                strip.min.x + strip.width() * progress.clamp(0.0, 1.0),
                strip.max.y,
            ),
        );
        painter.rect_filled(filled, 0.0, palette::GOLD_BRIGHT);
    } else if !tile.enabled && tile.unaffordable() && tile.blocker.is_none() {
        // Short of resources, and nothing else in the way: red rising from
        // the bottom, as high as the share of the price missing (never
        // under `SHORT_COVER_LEAST`). A tile locked for another reason (a
        // later level, a later age) is only greyed: its price isn't why.
        let inner = rect.shrink(1.0);
        let cover = cost::short_cover(&tile.price.unwrap_or_default(), &tile.short);
        let red = egui::Rect::from_min_max(
            egui::pos2(inner.left(), inner.bottom() - inner.height() * cover),
            inner.right_bottom(),
        );
        painter.rect_filled(red, 0.0, SHORT_RED);
    }
    if let Some(count) = tile.badge.filter(|&n| n > 0) {
        let center = rect.right_top() + vec2(-10.0, 10.0);
        painter.circle(
            center,
            8.0,
            palette::GOLD_DIM,
            Stroke::new(1.0_f32, palette::GOLD),
        );
        painter.text(
            center,
            Align2::CENTER_CENTER,
            count.to_string(),
            FontId::proportional(10.0),
            palette::INK_DEEP,
        );
    }
    // Pinned to the tracker: a small pennant in the top right corner.
    if tile.pin == Some(true) {
        let at = rect.right_top() + vec2(-11.0, 6.0);
        let stroke = Stroke::new(1.5_f32, palette::GOLD_BRIGHT);
        painter.line_segment([at, at + vec2(0.0, 12.0)], stroke);
        painter.add(egui::Shape::convex_polygon(
            vec![at, at + vec2(7.0, 2.5), at + vec2(0.0, 5.0)],
            palette::GOLD_BRIGHT,
            stroke,
        ));
    }
    if let Some(key) = tile.hotkey {
        painter.text(
            rect.left_top() + vec2(5.0, 3.0),
            Align2::LEFT_TOP,
            key,
            FontId::monospace(9.5),
            palette::PARCHMENT,
        );
    }
    let (stroke, width) = if tile.selected {
        (palette::GOLD_BRIGHT, 2.0)
    } else if hovered {
        (palette::GOLD, 1.0)
    } else {
        (palette::GOLD_DIM.gamma_multiply(0.8), 1.0_f32)
    };
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(width, stroke),
        egui::StrokeKind::Inside,
    );
    if tile.glow {
        // The tutorial's tile: a bright edge breathing in and out.
        let time = ui.ctx().input(|input| input.time) as f32;
        let pulse = 0.5 + 0.5 * (time * 4.0).sin();
        let colour = theme::with_alpha(palette::GOLD_BRIGHT, (140.0 + 115.0 * pulse) as u8);
        painter.rect_stroke(
            rect.shrink(1.0),
            0.0,
            Stroke::new(2.0 + 1.5 * pulse, colour),
            egui::StrokeKind::Inside,
        );
        ui.ctx().request_repaint();
    }
}

fn icon_tooltip(ui: &mut egui::Ui, tile: &Tile) {
    ui.set_max_width(260.0);
    if let Some(picture) = tile.picture {
        let (rect, _) =
            ui.allocate_exact_size(vec2(TOOLTIP_PICTURE, TOOLTIP_PICTURE), egui::Sense::hover());
        picture.paint(ui.painter(), rect, Color32::WHITE);
    }
    ui.label(
        egui::RichText::new(&tile.title)
            .color(palette::GOLD_BRIGHT)
            .strong(),
    );
    if !tile.tooltip.is_empty() {
        ui.label(
            egui::RichText::new(&tile.tooltip)
                .color(palette::PARCHMENT)
                .size(12.0),
        );
    }
    if let Some(price) = tile.price.filter(|_| !tile.done) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            tooltip_note(ui, "Cost", palette::PARCHMENT);
            cost::line(ui, &price, 12.0, palette::PARCHMENT, &tile.short);
            if !tile.time.is_empty() {
                tooltip_note(ui, &format!("· {}", tile.time), palette::PARCHMENT);
            }
        });
    }
    if let Some(step) = tile.price_step {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            tooltip_note(ui, "Each one ordered adds", palette::PARCHMENT_DIM);
            cost::line(
                ui,
                &step,
                11.5,
                palette::PARCHMENT_DIM,
                &ResourceBundle::ZERO,
            );
        });
    }
    if tile.done {
        ui.label(
            egui::RichText::new("Researched")
                .color(palette::GOLD)
                .size(12.0),
        );
        return;
    }
    if tile.progress.is_some() {
        ui.label(
            egui::RichText::new("In progress")
                .color(palette::GOLD)
                .size(12.0),
        );
    }
    if !tile.checklist.is_empty() {
        tooltip_note(ui, "Requires", palette::PARCHMENT);
        for line in &tile.checklist {
            checklist_line(ui, line);
        }
    }
    match tile.pin {
        Some(true) => tooltip_note(ui, "Pinned. Right-click to unpin it", palette::GOLD),
        Some(false) => tooltip_note(
            ui,
            "Right-click to pin what it requires on screen",
            palette::PARCHMENT_DIM,
        ),
        None => {}
    }
    // Training one now doesn't stop it saying why another can't be.
    if let Some(blocker) = &tile.blocker {
        ui.label(
            egui::RichText::new(blocker)
                .color(palette::DANGER)
                .size(12.0),
        );
    }
    if tile.unaffordable() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            tooltip_note(ui, "Need", palette::DANGER);
            cost::line(
                ui,
                &tile.short,
                12.0,
                palette::DANGER,
                &ResourceBundle::ZERO,
            );
        });
    }
}

/// One line of what a building requires: a tick and the line in green
/// once the player has it, an empty box and the line in red until then.
fn checklist_line(ui: &mut egui::Ui, line: &crate::session::Checked) {
    let colour = if line.met {
        palette::BONUS
    } else {
        palette::DANGER
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(11.0, 13.0), egui::Sense::hover());
        let mark = egui::Rect::from_center_size(rect.center(), egui::vec2(9.0, 9.0));
        let stroke = egui::Stroke::new(1.5_f32, colour);
        if line.met {
            let (left, low, right) = (
                egui::pos2(mark.left(), mark.center().y),
                egui::pos2(mark.left() + 3.0, mark.bottom()),
                mark.right_top(),
            );
            ui.painter().line_segment([left, low], stroke);
            ui.painter().line_segment([low, right], stroke);
        } else {
            ui.painter().rect_stroke(
                mark,
                1.0_f32,
                egui::Stroke::new(1.0_f32, colour),
                egui::StrokeKind::Inside,
            );
        }
        tooltip_note(ui, &line.text, colour);
    });
}

fn tooltip_note(ui: &mut egui::Ui, text: &str, colour: Color32) {
    ui.label(egui::RichText::new(text).color(colour).size(12.0));
}

/// For a building that claims nodes (a lumber camp): how many it would
/// claim under the cursor and what that's worth, e.g. "4 trees (max 6) ·
/// 4 woodcutters · 96 wood/min".
fn claims_line(placement: &BuildingPlacementState, session: &SimSession) -> Option<String> {
    let def = session.info.as_ref()?.building_def(placement.placing?)?;
    let work = def.work.filter(|work| work.per_node)?;
    let trees = placement.claims.len() as u32;
    // Two to a node where there is room for both (nearly always).
    let workers = trees * work.workers_per_node;
    let (node, worker) = match work.resource {
        shared::ResourceType::Wood => ("tree", "woodcutter"),
        shared::ResourceType::Stone => ("peak", "quarryman"),
        shared::ResourceType::Food => ("field", "farmer"),
        shared::ResourceType::Gold
        | shared::ResourceType::Knowledge
        | shared::ResourceType::Oil => ("site", "worker"),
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
        plural(workers, worker),
        workers * work.per_minute
    ))
}

/// How far below the top of the screen the placement prompt sits: just
/// under the leader's medallion and plaque.
const PROMPT_TOP: f32 = 132.0;

/// "Placing Farm", with why the spot under the cursor is refused, if it is,
/// at the top centre of the screen under the leader's plaque.
fn placement_prompt(ctx: &egui::Context, placement: &BuildingPlacementState, session: &SimSession) {
    let Some(building) = placement.placing else {
        return;
    };
    let name = session
        .info
        .as_ref()
        .and_then(|info| info.building_def(building))
        .map_or("building".to_owned(), |def| def.name.clone());
    // A building may go under it: clicks go through to the map.
    theme::map_label("placement_indicator")
        .anchor(Align2::CENTER_TOP, [0.0, PROMPT_TOP])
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
                    let walling = building == BuildingType::Wall;
                    let line = if walling {
                        placement.wall_note.clone()
                    } else {
                        claims_line(placement, session)
                    };
                    if let Some(line) = line {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line)
                                    .size(12.5)
                                    .color(palette::PARCHMENT),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    }
                    let ready = if !walling {
                        "Click to place · the selected citizens build it · Esc to cancel"
                    } else if placement.wall_from.is_none() {
                        "Click your border where the wall starts · Esc to cancel"
                    } else {
                        "Click where it ends · the selected citizens build it · Esc to cancel"
                    };
                    let (hint, color) = match placement.blocked.as_deref() {
                        Some(reason) => (reason, palette::DANGER),
                        None => (ready, palette::PARCHMENT_DIM),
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
    fn a_page_too_full_to_tell_apart_is_split_with_a_more_tile() {
        use super::{page_of, Page};
        // All fit, with Back: one page.
        assert_eq!(
            page_of(7, 12, 0),
            Page {
                shown: 0..7,
                index: 0,
                count: 1
            }
        );
        assert_eq!(page_of(11, 12, 3).count, 1);
        // Seventeen wonders where twelve tiles fit: ten a page, beside More
        // and Back, and every one on some page.
        let first = page_of(17, 12, 0);
        let second = page_of(17, 12, 1);
        assert_eq!((first.shown.clone(), first.count), (0..10, 2));
        assert_eq!(second.shown, 10..17);
        // Past the last page it wraps round to the first.
        assert_eq!(page_of(17, 12, 2), first);
        // However little room there is, a page shows a building.
        assert_eq!(page_of(17, 1, 0).shown, 0..1);
        assert_eq!(page_of(17, 1, 16).shown, 16..17);
    }

    #[test]
    fn the_build_menu_has_every_building_once_and_every_type_some() {
        // A gate is laid with its wall, never by itself.
        for building in BuildingType::ALL {
            let wanted = usize::from(building != BuildingType::Gate);
            assert_eq!(
                BUILD_MENU.iter().filter(|&&b| b == building).count(),
                wanted,
                "{building:?}"
            );
        }
        let data = sim::GameData::embedded();
        for category in BuildingCategory::ALL {
            assert!(
                BUILD_MENU.iter().any(|&b| data
                    .building_defs
                    .for_type(b)
                    .is_some_and(|def| def.category == category)),
                "{category:?} is empty"
            );
            let art = data.building_defs.for_type(category_art(category)).unwrap();
            assert_eq!(
                art.category, category,
                "{category:?}'s tile shows another type"
            );
        }
    }

    #[test]
    fn a_price_bigger_than_storage_says_where_to_keep_more() {
        let storage = ResourceBundle::new(1000, 1000, 800)
            .with_gold(200)
            .with_knowledge(500);
        let none = ResourceBundle::ZERO;
        assert_eq!(
            storage_blocker(&ResourceBundle::new(500, 600, 400), &storage, &none),
            None
        );
        let price = ResourceBundle::new(0, 600, 1000).with_gold(150);
        assert_eq!(
            storage_blocker(&price, &storage, &none).as_deref(),
            Some("You can store only 800 stone: build a smelter or research Commerce")
        );
        // Already holding it, past storage: nothing to wait for.
        let held = ResourceBundle::new(0, 0, 1200);
        assert_eq!(storage_blocker(&price, &storage, &held), None);
    }

    #[test]
    fn a_wonders_time_is_given_with_a_full_crew() {
        let data = sim::GameData::embedded();
        let gardens = data
            .building_defs
            .for_type(BuildingType::HangingGardens)
            .unwrap();
        assert_eq!(crew_time(gardens, 20), "2.5 minutes with 10 builders");
        let pyramid = data
            .building_defs
            .for_type(BuildingType::GreatPyramid)
            .unwrap();
        assert_eq!(crew_time(pyramid, 20), "4 minutes with 10 builders");
    }

    #[test]
    fn research_has_room_while_any_of_the_players_buildings_of_the_kind_does() {
        use super::{research_full, QUEUE_SIZE};
        use shared::{
            EntityId, EntitySnapshot, EntityType, PlayerId, ProductionQueueState, QueueItem,
            QueueKind, WorldSnapshot,
        };
        const ME: PlayerId = PlayerId::PLAYER_1;
        // A finished library of player 1's with so much queued.
        let library = |id: u64, queued: usize| -> EntitySnapshot {
            let mut entity = shared::MapNode {
                id: EntityId(id),
                resource: shared::ResourceType::Wood,
                position: [0.0; 3],
            }
            .entity();
            entity.entity_type = EntityType::Building(BuildingType::Library);
            entity.owner = Some(ME);
            entity.production_queue = Some(ProductionQueueState {
                rally: None,
                items: (0..queued)
                    .map(|i| QueueItem {
                        kind: QueueKind::Research(format!("tech_{id}_{i}")),
                        ticks_remaining: 100,
                        total_ticks: 100,
                    })
                    .collect(),
            });
            entity
        };
        let full = |entities: Vec<EntitySnapshot>| {
            let mut snapshot = WorldSnapshot::new(1);
            snapshot.entities = entities;
            research_full(&snapshot, ME, BuildingType::Library)
        };
        assert!(full(vec![library(1, QUEUE_SIZE)]));
        assert!(!full(vec![library(1, QUEUE_SIZE - 1)]));
        // A second library with room takes what the first can't.
        assert!(!full(vec![library(1, QUEUE_SIZE), library(2, 0)]));
        assert!(full(vec![library(1, QUEUE_SIZE), library(2, QUEUE_SIZE)]));

        // Not one still going up, one just captured, a rival's, or a
        // building of another kind.
        let mut foundation = library(2, 0);
        foundation.construction = Some(0.5);
        assert!(full(vec![library(1, QUEUE_SIZE), foundation]));
        let mut captured = library(2, 0);
        captured.assimilating = Some(100);
        assert!(full(vec![library(1, QUEUE_SIZE), captured]));
        let mut rivals = library(2, 0);
        rivals.owner = Some(PlayerId(2));
        assert!(full(vec![library(1, QUEUE_SIZE), rivals]));
        let mut temple = library(2, 0);
        temple.entity_type = EntityType::Building(BuildingType::Temple);
        assert!(full(vec![library(1, QUEUE_SIZE), temple]));
    }

    #[test]
    fn a_research_says_what_it_unlocks() {
        let info = crate::session::MatchInfo::new(
            1,
            &shared::SkirmishSetup::default(),
            Default::default(),
        );
        let tip = |tech: &str| with_unlocks("About", &info.unlocked_by(tech));
        assert_eq!(tip("science_2"), "About");
        assert_eq!(tip("science_1"), "About\nUnlocks the university");
        assert_eq!(
            tip("commerce_1"),
            "About\nUnlocks the granary, lumber mill and smelter"
        );
    }

    #[test]
    fn train_buttons_say_why_they_are_disabled() {
        assert_eq!(train_blocker(0, None, true), None);
        assert_eq!(
            train_blocker(0, None, false).as_deref(),
            Some("Population cap reached")
        );
        assert_eq!(
            train_blocker(QUEUE_SIZE, None, true).as_deref(),
            Some("Queue full")
        );
        // A university with five scholars inside and one in training.
        assert_eq!(train_blocker(1, Some((5, 6)), true), None);
        assert_eq!(
            train_blocker(1, Some((6, 6)), true).as_deref(),
            Some("No room inside (6 of 6 places taken)")
        );
    }

    use super::*;

    #[test]
    fn scholars_let_out_are_called_back_nearest_first_while_there_is_room() {
        let me = PlayerId::PLAYER_1;
        let let_out = |id: u64, x: f32, owner: PlayerId| EntitySnapshot {
            id: EntityId::new(id),
            entity_type: EntityType::Unit(UnitType::Citizen),
            position: [x, 0.0, 0.0],
            owner: Some(owner),
            vocation: Some(UnitType::Scholar),
            ..shared::MapNode {
                id: EntityId::new(id),
                resource: ResourceType::Wood,
                position: [0.0; 3],
            }
            .entity()
        };
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            let_out(1, 9.0, me),
            let_out(2, -3.0, me),
            // As far as the one before: the lower id first.
            let_out(3, 3.0, me),
            // A rival's, and a citizen who never was a scholar.
            let_out(4, 1.0, PlayerId::PLAYER_2),
            EntitySnapshot {
                vocation: None,
                standing: None,
                merchant: None,
                ..let_out(5, 1.0, me)
            },
        ];
        let ids = |list: &[u64]| list.iter().map(|id| EntityId::new(*id)).collect::<Vec<_>>();
        assert_eq!(
            let_out_of(&snapshot, me, UnitType::Scholar, [0.0; 3]),
            ids(&[2, 3, 1])
        );
        assert_eq!(
            let_out_of(&snapshot, me, UnitType::Scholar, [8.0, 0.0, 0.0]),
            ids(&[1, 3, 2])
        );

        // The tile: nobody out, no room, room for some, room for all.
        let tile = |out, free| call_back_tile("scholar", out, free);
        assert!(!tile(0, 6).enabled);
        assert_eq!(tile(0, 6).tooltip, "No scholar you let out is outside.");
        assert!(!tile(2, 0).enabled);
        assert_eq!(tile(2, 0).tooltip, "No place inside is free.");
        assert!(tile(3, 2).enabled);
        assert!(tile(3, 2).tooltip.starts_with("Call 2 of the 3 scholars"));
        assert!(tile(1, 4)
            .tooltip
            .starts_with("Call the scholar you let out"));
        assert!(tile(2, 4)
            .tooltip
            .starts_with("Call the 2 scholars you let out"));
        assert_eq!(tile(2, 4).subtitle, "2 out");
    }

    #[test]
    fn the_unload_tile_orders_only_the_transports_with_someone_aboard() {
        let unit = |id: u64, unit: UnitType, inside: Option<u64>| EntitySnapshot {
            entity_type: EntityType::Unit(unit),
            owner: Some(PlayerId::PLAYER_1),
            inside: inside.map(EntityId::new),
            ..shared::MapNode {
                id: EntityId::new(id),
                resource: ResourceType::Wood,
                position: [0.0; 3],
            }
            .entity()
        };
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            unit(1, UnitType::Transport, None),
            unit(2, UnitType::Transport, None),
            unit(3, UnitType::Infantry, Some(2)),
        ];
        let ships = [
            (EntityId::new(1), [4.0, 5.0]),
            (EntityId::new(2), [8.0, 9.0]),
        ];
        // The empty one is left out: unloading it would sail it off to the
        // nearest shore with nobody to land.
        assert_eq!(loaded_ships(&snapshot, &ships), vec![ships[1]]);
        snapshot.entities.pop();
        assert_eq!(loaded_ships(&snapshot, &ships), vec![]);
    }

    #[test]
    fn seconds_label_shows_a_half_second_and_whole_seconds_whole() {
        assert_eq!(seconds_label(40, 20), "2 seconds");
        assert_eq!(seconds_label(50, 20), "2.5 seconds");
        assert_eq!(seconds_label(800, 20), "40 seconds");
        assert_eq!(seconds_label(350, 20), "17.5 seconds");
    }

    #[test]
    fn gate_card_fitted_note_is_shown_under_the_tiles() {
        let data = sim::GameData::embedded();
        let def = data
            .building_defs
            .for_type(BuildingType::Gate)
            .expect("gate");
        let mut gate = shared::MapNode {
            id: EntityId::new(7),
            resource: ResourceType::Wood,
            position: [0.0; 3],
        }
        .entity();
        gate.entity_type = EntityType::Building(BuildingType::Gate);
        gate.gate_upgrades = vec![GateUpgrade::Arrows];
        let Card::Gate { notes, .. } = gate_card(&gate, def, 20) else {
            panic!("gate card");
        };
        let under = gate_panel_under_tiles(&notes);
        assert_eq!(under.len(), 1, "{notes:?}");
        assert!(under[0].contains("fires 1 arrow"), "{}", under[0]);
        assert!(
            !under[0].contains("Shoots"),
            "old 'shoots' filter would hide this note"
        );
    }

    #[test]
    fn format_range_tiles_shows_halves_and_whole_numbers() {
        assert_eq!(format_range_tiles(6.0), "6");
        assert_eq!(format_range_tiles(6.5), "6.5");
        assert_eq!(format_range_tiles(7.5), "7.5");
    }

    #[test]
    fn gate_shooting_uses_a_singular_volley_word_for_one() {
        let data = sim::GameData::embedded();
        let arrows = data
            .building_defs
            .for_type(BuildingType::Gate)
            .unwrap()
            .gate_upgrade(GateUpgrade::Arrows)
            .unwrap();
        let text = gate_shooting(arrows, 20);
        assert!(text.contains("fires 1 arrow"), "{text}");
        assert!(!text.contains("1 arrows"), "{text}");
        let crossbows = data
            .building_defs
            .for_type(BuildingType::Gate)
            .unwrap()
            .gate_upgrade(GateUpgrade::Crossbows)
            .unwrap();
        let bolts = gate_shooting(crossbows, 20);
        assert!(bolts.contains("1 bolt"), "{bolts}");
    }

    #[test]
    fn a_gates_card_names_the_fittings_it_has() {
        let data = sim::GameData::embedded();
        let def = data
            .building_defs
            .for_type(BuildingType::Gate)
            .expect("the gate's definition");
        let mut gate = shared::MapNode {
            id: EntityId::new(7),
            resource: ResourceType::Wood,
            position: [0.0; 3],
        }
        .entity();
        gate.entity_type = EntityType::Building(BuildingType::Gate);
        match gate_card(&gate, def, 20) {
            Card::Gate { building, notes } => {
                assert_eq!(building, EntityId::new(7));
                assert!(
                    !notes.iter().any(|note| note.contains("Fitted with")),
                    "{notes:?}"
                );
            }
            _ => panic!("a gate's card"),
        }
        gate.gate_upgrades = vec![GateUpgrade::Arrows];
        match gate_card(&gate, def, 20) {
            Card::Gate { notes, .. } => {
                assert!(
                    notes
                        .iter()
                        .any(|note| note.contains("Fitted with Arrow slits")),
                    "{notes:?}"
                );
                assert!(
                    notes.iter().any(|note| note.contains("within 6 tiles")),
                    "{notes:?}"
                );
                // The half second is shown, not rounded away.
                assert!(
                    notes.iter().any(|note| note.contains("every 2.5 seconds")),
                    "{notes:?}"
                );
            }
            _ => panic!("a gate's card"),
        }
    }

    #[test]
    fn the_army_card_lights_the_armed_order_and_the_stance_they_share() {
        // Nothing armed: no order tile is lit, and each says what it does.
        let idle = order_tiles(None);
        assert!(idle.iter().all(|tile| tile.enabled && !tile.selected));
        assert_eq!(
            idle.each_ref().map(|tile| tile.hotkey),
            [Some("A"), Some("P"), Some("S")]
        );
        // Armed, a tile is lit and asks for the click.
        let patrol = order_tiles(Some(Armed::Patrol));
        assert_eq!(
            patrol.each_ref().map(|tile| tile.selected),
            [false, true, false]
        );
        assert_eq!(patrol[1].subtitle, "Click the map");
        assert_ne!(patrol[0].subtitle, "Click the map");
        assert!(order_tiles(Some(Armed::AttackMove))[0].selected);

        // The stance all the selected soldiers have, or none if they differ.
        let soldier = |id: u64, stance: Stance| EntitySnapshot {
            entity_type: EntityType::Unit(UnitType::Infantry),
            owner: Some(PlayerId::PLAYER_1),
            standing: Some(shared::StandingOrders {
                stance,
                patrol: None,
            }),
            ..shared::MapNode {
                id: EntityId::new(id),
                resource: ResourceType::Wood,
                position: [0.0; 3],
            }
            .entity()
        };
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            soldier(1, Stance::HoldGround),
            soldier(2, Stance::HoldGround),
            soldier(3, Stance::Aggressive),
        ];
        let ids = [1, 2, 3].map(EntityId::new);
        assert_eq!(
            shared_stance(&snapshot, &ids[..2]),
            Some(Stance::HoldGround)
        );
        assert_eq!(
            shared_stance(&snapshot, &ids[2..]),
            Some(Stance::Aggressive)
        );
        assert_eq!(shared_stance(&snapshot, &ids), None);
        assert_eq!(shared_stance(&snapshot, &[]), None);
        // One tile per stance, in order, only the shared one lit.
        let lit = Stance::ALL.map(|each| stance_tile(each, each == Stance::HoldGround).selected);
        assert_eq!(lit, [false, false, true]);
        for stance in Stance::ALL {
            let tile = stance_tile(stance, false);
            assert_eq!(tile.title, stance.label());
            assert!(tile.enabled && !tile.subtitle.is_empty() && !tile.tooltip.is_empty());
        }
    }

    #[test]
    fn a_click_on_a_stance_tile_counts_for_its_own_row_only() {
        // The army card's two rows, with the pointer pressed and let go on
        // the second row's first tile.
        let size = vec2(100.0, 56.0);
        let on_stance = egui::pos2(ARMY_LABEL + 50.0, size.y + ARMY_ROW_GAP + 28.0);
        let orders = order_tiles(None);
        let stances = Stance::ALL.map(|each| stance_tile(each, false));
        let ctx = egui::Context::default();
        let mut picked = (None, None);
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::Area::new(egui::Id::new("card"))
                    .fixed_pos(egui::pos2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if let Some(index) = labelled_row(ui, "Orders", &orders, size) {
                            picked.0 = Some(index);
                        }
                        ui.add_space(ARMY_ROW_GAP);
                        if let Some(index) = labelled_row(ui, "Stance", &stances, size) {
                            picked.1 = Some(index);
                        }
                    });
            });
        };
        let button = |pressed| egui::Event::PointerButton {
            pos: on_stance,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(on_stance)]);
        frame(vec![egui::Event::PointerMoved(on_stance)]);
        frame(vec![button(true)]);
        // The interface has the press: it doesn't fall through to the map.
        assert!(ctx.wants_pointer_input());
        frame(vec![button(false)]);
        frame(Vec::new());
        assert_eq!(picked, (None, Some(0)));
    }

    #[test]
    fn the_explore_button_starts_and_stops_exploring() {
        let scouts = [EntityId::new(4), EntityId::new(9)];
        assert!(matches!(
            explore_toggle(&scouts, false),
            GameCommand::Explore { scouts: sent } if sent == scouts
        ));
        // All exploring already: the same button calls them off.
        assert!(matches!(
            explore_toggle(&scouts, true),
            GameCommand::Stop { entities } if entities == scouts
        ));
    }

    #[test]
    fn each_exchange_cell_orders_its_trade() {
        let market = EntityId::new(7);
        for resource in shared::TRADED {
            for (deal, word) in [(shared::Deal::Buy, "buy"), (shared::Deal::Sell, "sell")] {
                let id = format!("{word}:{}", resource_word(resource));
                assert_eq!(
                    format!("{:?}", exchange_order(market, &id)),
                    format!(
                        "{:?}",
                        Some(GameCommand::Exchange {
                            market,
                            resource,
                            deal
                        })
                    )
                );
            }
        }
        assert!(exchange_order(market, "buy:gold").is_none());
        assert!(exchange_order(market, "steal:wood").is_none());
    }

    #[test]
    fn research_lines_get_readable_labels() {
        assert_eq!(line_label("military"), "Military");
        assert_eq!(line_label("granary"), "Farming");
        assert_eq!(line_label("smelter"), "Quarrying");
    }

    #[test]
    fn army_order_tiles_keep_shrink_to_fit_display_title() {
        for tile in order_tiles(None) {
            assert!(!tile.wrap, "order tile should not wrap: {}", tile.title);
        }
        for stance in Stance::ALL {
            assert!(!stance_tile(stance, false).wrap);
        }
    }

    #[test]
    fn wrapped_gate_cell_centred_text_stays_inside_the_cell() {
        use egui::{pos2, vec2, Rect};

        let sample = Tile {
            title: "Machine-gun nests".to_owned(),
            subtitle: "Needs the Medieval Age".to_owned(),
            wrap: true,
            enabled: false,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        for width in [82.0_f32, 98.0] {
            let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(width, 64.0));
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0))),
                ..Default::default()
            };
            let mut plan = None;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    plan = Some(plan_wrapped_text_cell(
                        ui,
                        ui.painter(),
                        rect,
                        &sample,
                        false,
                        palette::PARCHMENT,
                    ));
                });
            });
            let plan = plan.expect("layout");
            let check = |at: &WrappedGalleyAt| {
                let (left, right) = plan.painted_horizontal_bounds(at);
                assert!(
                    left >= rect.left() - 0.5,
                    "width {width}: left {left} before {}",
                    rect.left()
                );
                assert!(
                    right <= rect.right() + 0.5,
                    "width {width}: right {right} past {}",
                    rect.right()
                );
            };
            check(&plan.title);
            check(plan.subtitle.as_ref().expect("subtitle"));
        }
    }

    #[test]
    fn gate_upgrade_blocker_checks_prerequisites_and_ages() {
        use shared::AgeId;

        let data = sim::GameData::embedded();
        let def = data
            .building_defs
            .for_type(BuildingType::Gate)
            .expect("gate");
        let crossbows = def.gate_upgrade(GateUpgrade::Crossbows).expect("crossbows");
        let machine_guns = def
            .gate_upgrade(GateUpgrade::MachineGuns)
            .expect("machine guns");
        let info = crate::session::MatchInfo::new(
            1,
            &shared::SkirmishSetup::default(),
            Default::default(),
        );
        let player = |age: &str| PlayerSnapshot {
            id: PlayerId::PLAYER_1,
            resources: ResourceBundle::ZERO,
            population: 0,
            population_cap: 0,
            current_age: AgeId::new(age),
            researched_techs: vec![],
            storage: ResourceBundle::ZERO,
            income: ResourceBundle::ZERO,
            ordered: vec![],
            status: Default::default(),
            capital: None,
            land_share: 0,
            trade_roads: vec![],
            ruler: None,
            rares: Vec::new(),
            looted: ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        };

        assert_eq!(
            gate_upgrade_blocker(crossbows, &[], &player("classical_age"), &info).as_deref(),
            Some("Needs Arrow slits")
        );
        assert_eq!(
            gate_upgrade_blocker(
                crossbows,
                &[GateUpgrade::Arrows],
                &player("classical_age"),
                &info
            )
            .as_deref(),
            Some("Needs the Medieval Age")
        );
        assert_eq!(
            gate_upgrade_blocker(
                crossbows,
                &[GateUpgrade::Arrows],
                &player("medieval_age"),
                &info
            ),
            None
        );
        assert_eq!(
            gate_upgrade_blocker(
                machine_guns,
                &[GateUpgrade::Arrows, GateUpgrade::Crossbows],
                &player("modern_age"),
                &info
            )
            .as_deref(),
            Some("Needs Gun ports")
        );
    }
}
