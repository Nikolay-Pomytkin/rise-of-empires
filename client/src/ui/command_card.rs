//! The menu: what the selection can be told to do. In Crown it is there only
//! when there is something to press, and what else there is to say about a
//! selection goes in its box ([`aside`]).
//!
//! - Citizens selected: a tabbed building grid and an expandable catalog.
//! - A town center or barracks: units to train and improvements to research.
//! - A library: a picture for each line's next step and for the next age,
//!   and all there is to research behind a button ([`research`]).
//! - A temple, a granary, a gate and so on: their upgrades, the same way.
//! - Scouts: the Explore order.
//! - An airfield: orders for its squadrons, and the squadrons ([`airfield`]).
//!
//! - A foundation: taking it back ([`site`]).
//! - A workplace: what's going on there.

mod airfield;
mod build;
mod floating;
mod research;
mod silo;
mod site;
mod tile;

use std::collections::HashMap;

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{vec2, Color32, Stroke, UiBuilder};
use shared::{
    BuildingCategory, BuildingDef, BuildingType, EntityId, EntitySnapshot, EntityType, GameCommand,
    GateUpgrade, PlayerId, PlayerSnapshot, QueueKind, ResourceBundle, ResourceType, Stance, TechId,
    UnitType, WorldSnapshot, PRODUCTION_QUEUE_SIZE, RESEARCH_QUEUE_SIZE,
};

pub(super) use self::airfield::{doing as squadron_doing, in_a_line as squadrons_in_a_line};
use self::floating::Places;
use self::tile::Mark;
use super::cost;
use super::selection::UnitStats;
use super::theme::{self, palette};
use super::tooltip;
use crate::input::{Armed, BuildingPlacementState, SelectionState};
use crate::keys::{Action, Keys};
use crate::render::ArtAssets;
use crate::session::SimSession;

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

/// The build menu, in the order it is shown: each building tab
/// shows its own, in this order (see [`BuildingCategory`]).
const BUILD_MENU: [BuildingType; 39] = [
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
    BuildingType::Airfield,
    BuildingType::AntiAirGun,
    BuildingType::MissileSilo,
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

/// What the card shows for the current selection.
enum Card {
    Build,
    Train {
        building: EntityId,
        units: Vec<UnitType>,
        /// What the building does with them, under the tiles.
        note: String,
        /// Research alongside training, including city improvements.
        upgrades: Option<BuildingType>,
        /// Resources are bought and sold here (a market): shown beside the
        /// tiles, as a table of prices.
        exchange: bool,
    },
    Research {
        building: EntityId,
        building_type: BuildingType,
        /// How many lines there are to research here.
        lines: usize,
        /// What the building does now, beside the tiles.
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
    /// Air bases: orders for their squadrons, and the squadrons.
    Air {
        bases: Vec<EntityId>,
    },
    Silo(EntityId),
    /// A gate: a button for each empire upgrade.
    Gate {
        building: EntityId,
    },
    /// Foundations: a tile to take them back.
    Site(site::Site),
    /// Orders for units with one of their own: scouts, which explore.
    Orders {
        scouts: Vec<EntityId>,
        /// Whether all of them are exploring already.
        exploring: bool,
    },
    /// Nothing to press.
    Note {
        title: String,
        lines: Vec<String>,
        /// The same for the selection's box, which has the name and how
        /// things stand already.
        aside: Vec<String>,
    },
}

impl Card {
    /// The building whose research the card shows, if it does.
    fn researcher(&self) -> Option<EntityId> {
        match self {
            Card::Research { building, .. }
            | Card::Gate { building }
            | Card::Train {
                building,
                upgrades: Some(_),
                ..
            } => Some(*building),
            _ => None,
        }
    }

    /// The building whose tree of research stays open: only the card's own.
    /// With another building selected, or anything else, it closes.
    fn keeps_open(&self, tree: Option<EntityId>) -> Option<EntityId> {
        tree.filter(|_| tree == self.researcher())
    }
}

/// What the selection's box says besides, in Crown: whatever there is no
/// menu to say it in, as there is nothing to press, and what a castle does
/// for its city.
pub(super) fn aside(
    snapshot: &WorldSnapshot,
    selection: &SelectionState,
    session: &SimSession,
) -> Vec<String> {
    match choose_card(snapshot, selection, session, None) {
        Card::Note { aside, .. } => aside,
        Card::Garrison { notes, .. } => notes.into_iter().skip(1).collect(),
        _ => Vec::new(),
    }
}

/// The army card's orders, in the order of their tiles: the two that wait
/// for a click on the map, then stop.
fn order_tiles(armed: Option<Armed>, keys: &Keys) -> [Tile; 3] {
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
            tooltip: "Click a destination to fight enemies along the way. \
                      Right-click an enemy unit or building to attack it directly. \
                      A plain move walks past enemies."
                .to_owned(),
            enabled: true,
            selected: armed == Some(Armed::AttackMove),
            hotkey: keys.cap(Action::AttackMove),
            mark: Some(Mark::AttackMove),
            ..Default::default()
        },
        Tile {
            title: "Patrol".to_owned(),
            subtitle: waiting(Armed::Patrol, "Back and forth"),
            tooltip: "Click a destination. Your units patrol between here and there \
                      until you give another order. Their stance determines which \
                      enemies they fight."
                .to_owned(),
            enabled: true,
            selected: armed == Some(Armed::Patrol),
            hotkey: keys.cap(Action::Patrol),
            mark: Some(Mark::Patrol),
            ..Default::default()
        },
        Tile {
            title: "Stop".to_owned(),
            subtitle: "Stand still".to_owned(),
            tooltip: "Stop where they are. They still fight what comes near, as \
                      their stance allows."
                .to_owned(),
            enabled: true,
            hotkey: keys.cap(Action::Stop),
            mark: Some(Mark::Stop),
            ..Default::default()
        },
    ]
}

/// A stance's button, lit while it is the one the selected soldiers have.
fn stance_tile(stance: Stance, chosen: bool) -> Tile {
    let (about, tooltip) = match stance {
        Stance::Aggressive => (
            "Chase any enemy they see, however far.".to_owned(),
            "They go after any enemy they see, as far as it takes, and stay \
             where the fight ends."
                .to_owned(),
        ),
        Stance::Defensive => (
            format!(
                "Chase enemies up to {} tiles, then walk back.",
                sim::systems::LEASH
            ),
            format!(
                "They go after an enemy they see, up to {} tiles from where \
                 they stood, then walk back. What every soldier does until \
                 told otherwise.",
                sim::systems::LEASH
            ),
        ),
        Stance::HoldGround => (
            "Strike only what comes within reach.".to_owned(),
            "They don't leave their place: they strike only what comes within \
             their reach."
                .to_owned(),
        ),
    };
    Tile {
        title: stance.label().to_owned(),
        about,
        tooltip: format!("{tooltip} Direct attack orders override this stance."),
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
    /// A few words under the title in place of the price: what the tile
    /// waits for, or how things stand.
    subtitle: String,
    /// What it does, in few words, for a button or a tile with room to say so.
    about: String,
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
    /// The unit this building can train, at its owner's current tier.
    recruit: Option<UnitStats>,
    /// A signature unit, or the research that brings it into service.
    signature: bool,
    /// Keyboard shortcut, drawn in the other corner (`Keys::cap`).
    hotkey: Option<String>,
    /// The picture of a building or a unit.
    icon: Option<theme::Portrait>,
    /// What an order shows in place of a picture.
    mark: Option<Mark>,
    /// What it pays the player, drawn in place of a price.
    refund: Option<ResourceBundle>,
    /// The tooltip's heading, where it says more than the title.
    heading: Option<String>,
    /// Why it can't be used now besides the price, for the tooltip.
    blocker: Option<String>,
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

/// "A barracks" as what a building waits for: "Needs a barracks".
fn needs(thing: &str) -> String {
    let mut rest = thing.chars();
    let first = rest
        .next()
        .map_or_else(String::new, |c| c.to_lowercase().to_string());
    format!("Needs {first}{}", rest.as_str())
}

/// A blocker's first words, for a tile: the tooltip has the rest.
fn in_brief(blocker: &str) -> String {
    if blocker.starts_with("You can store only") {
        return "Needs more storage".to_owned();
    }
    let end = blocker.find([':', '(', '.']).unwrap_or(blocker.len());
    let start = blocker[..end].trim_end();
    start.strip_suffix(" reached").unwrap_or(start).to_owned()
}

/// Live and ordered caravans share the places provided by settled cities.
/// Trade routes alone would miss idle caravans in the first city.
fn caravan_places(snapshot: &WorldSnapshot, player: PlayerId) -> (usize, usize) {
    let (mut used, mut limit) = (0, 0);
    for entity in snapshot.entities.iter().filter(|e| e.owner == Some(player)) {
        match entity.entity_type {
            EntityType::Building(BuildingType::TownCenter)
                if entity.construction.is_none() && entity.assimilating.is_none() =>
            {
                limit += 1
            }
            EntityType::Unit(UnitType::Caravan) => used += 1,
            _ => {}
        }
        if let Some(queue) = &entity.production_queue {
            used += queue
                .items
                .iter()
                .filter(|item| item.kind == QueueKind::Unit(UnitType::Caravan))
                .count();
        }
    }
    (used, limit)
}

/// Why a unit can't be trained right now, if it can't. `places` is for a
/// unit that works inside the building: (places taken, counting those in
/// training; places in all).
fn train_blocker(queued: usize, places: Option<(u32, u32)>, room: bool) -> Option<String> {
    if queued >= PRODUCTION_QUEUE_SIZE {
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
    (unit_pictures, tech_pictures): (Res<super::UnitIcons>, Res<super::TechIcons>),
    (tips, tutorial): (Res<super::Tips>, Res<super::tutorial::Tutorial>),
    mut pins: ResMut<super::Pins>,
) {
    // A replay takes no orders: its bar is where the card would be.
    if session.watching() {
        return;
    }
    // The building the tutorial's step wants laid, and its tab.
    let focus = tutorial.focus();
    let wanted = focus.as_ref().and_then(|focus| focus.building());
    let wanted_category =
        wanted.and_then(|building| Some(session.info.as_ref()?.building_def(building)?.category));
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let me = selection.active_player;
    let Some(player) = snapshot.players.iter().find(|p| p.id == me) else {
        return;
    };
    let card = choose_card(snapshot, &selection, &session, input.armed);
    // Register only the pictures this card can show. Registering a
    // texture also starts its download in the browser.
    let (training, research) = match &card {
        Card::Train {
            units, upgrades, ..
        } => (units.as_slice(), *upgrades),
        Card::Research { building_type, .. } => (&[][..], Some(*building_type)),
        Card::Air { .. } => (&[UnitType::Squadron][..], Some(BuildingType::Airfield)),
        _ => (&[][..], None),
    };
    let mut open_tree = card.keeps_open(placement.research_tree);
    let mut tier_pictures = HashMap::new();
    // What there is to research, by its id, or a gate's fitting by its label.
    let mut research_pictures = HashMap::new();
    if let Some(info) = &session.info {
        let register = |contexts: &mut EguiContexts, image: Handle<Image>| {
            let base = contexts.add_image(EguiTextureHandle::Strong(image));
            theme::Portrait { base, team: None }
        };
        // Use the same team-tinted portrait for training and the upgrade
        // preview, including when the preview is one tier ahead of the army.
        let of_unit = |contexts: &mut EguiContexts, (unit, tier)| {
            if let Some(key) = info.signature_art(Some(me), unit, tier) {
                let layers = art.as_ref()?.signature_portrait(key)?;
                return Some(theme::Portrait::register(contexts, layers, Some(me)));
            }
            let image = unit_pictures.0.get(&(unit, tier))?;
            Some(register(contexts, Handle::clone(image)))
        };
        for &unit in training {
            let key = (unit, info.tier_of(Some(me), unit));
            if let Some(picture) = of_unit(&mut contexts, key) {
                tier_pictures.insert(key, picture);
            }
        }
        let tree = info.tech_tree();
        let here = |at: &BuildingType| research == Some(*at);
        let ages = tree.ages.iter().filter(|age| here(&age.researched_at));
        let ages = ages.map(|age| (age.id.clone(), tech_pictures.of(&age.name)));
        let techs = tree.techs.iter().filter(|tech| here(&tech.researched_at));
        // The closed tree shows just the next upgrade (or the last once
        // done). Don't fetch a future signature when its trainer first opens.
        for tech in techs {
            let picture = match research::upgraded(tech) {
                Some((unit, tier)) => {
                    let current = info.tier_of(Some(me), unit);
                    if open_tree.is_none() && tier != current && tier != current.saturating_add(1) {
                        continue;
                    }
                    of_unit(&mut contexts, (unit, tier))
                }
                None => tech_pictures
                    .of(&tech.name)
                    .map(|image| register(&mut contexts, image)),
            };
            if let Some(picture) = picture {
                research_pictures.insert(tech.id.clone(), picture);
            }
        }
        let fittings = matches!(card, Card::Gate { .. }).then_some(GateUpgrade::ALL);
        let fittings = fittings.into_iter().flatten().map(|fitting| {
            let label = fitting.label();
            (label.to_owned(), tech_pictures.of(label))
        });
        for (id, image) in ages.chain(fittings) {
            if let Some(image) = image {
                research_pictures.insert(id, register(&mut contexts, image));
            }
        }
    }
    // Units to train: each one's icon for the player's tier of it, or else
    // its portrait in the player's own look (and their tier's) and colour.
    let unit_icons: HashMap<UnitType, theme::Portrait> = training
        .iter()
        .filter_map(|&unit| {
            let painted = session
                .info
                .as_ref()
                .and_then(|info| tier_pictures.get(&(unit, info.tier_of(Some(me), unit))));
            if let Some(&picture) = painted {
                return Some((unit, picture));
            }
            let tier = session
                .info
                .as_ref()
                .map_or(1, |info| info.look_era(Some(me), unit));
            let layers =
                art.as_ref()?
                    .portrait(EntityType::Unit(unit), cultures.of(Some(me)), tier)?;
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
            if !matches!(card, Card::Build) {
                return None;
            }
            let info = session.info.as_ref()?;
            let category = info.building_def(building)?.category;
            if category != placement.category {
                return None;
            }
            if let Some(image) = build_icons.0.get(&building) {
                let base = contexts.add_image(EguiTextureHandle::Strong(Handle::clone(image)));
                return Some((building, theme::Portrait { base, team: None }));
            }
            let era = info.era_of(Some(me));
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
    let mode = settings.hud_layout;
    let hud = super::bar_layout(ctx.viewport_rect(), &settings);
    // Leaving the citizens' build menu cancels placement and starts the
    // menu over.
    if !matches!(card, Card::Build)
        && (placement.placing.is_some()
            || placement.catalog_focus.is_some()
            || placement.category != BuildingCategory::Civilian)
    {
        placement.placing = None;
        placement.category = BuildingCategory::Civilian;
        placement.catalog_focus = None;
    }
    if placement.research_tree != open_tree {
        placement.research_tree = open_tree;
    }
    // The card stays visible behind the pause menu, but takes no orders
    // there: the snapshot doesn't move while paused, so repeated presses
    // would all look affordable and pile up for when the game resumes. The
    // same while a local match waits for its art or its tips.
    let waiting = (art_loading.waiting() || tips.holds()) && !session.remote;
    let running = *state.get() == crate::game_state::GameState::InGame && !waiting;
    let mut order: Option<GameCommand> = None;
    let selected = selection.selected.first().copied();
    // Every card's tiles are as wide, in a card that fills the menu or not.
    let menu = hud.commands.width() - 2.0 * super::hud_bar::WELL_MARGIN.x;
    let Some(well) = floating::well(&hud, &card) else {
        return;
    };
    floating::show_card(ctx, well, mode, &card, selected, |ui, width| {
        // A trainer and its upgrades use the same player bonuses. Other
        // cards needn't scan the snapshot for wonders.
        let modifiers = std::cell::LazyCell::new(|| {
            session
                .info
                .as_ref()
                .map(|info| info.modifiers(player, snapshot))
                .unwrap_or_default()
        });
        // What there is to research at a building whose queue holds so much.
        let research_at = |here: BuildingType, capacity: usize| {
            let mut lines = research::lines(
                &session,
                snapshot,
                player,
                modifiers.research_discount(),
                here,
                research_full(snapshot, me, here, capacity),
                &research_pictures,
            );
            if let Some(focus) = &focus {
                for step in lines.iter_mut().flat_map(|line| &mut line.steps) {
                    step.tile.glow = focus.researches(&step.id);
                }
            }
            lines
        };
        let age = session
            .info
            .as_ref()
            .map_or(1, |info| research::age_number(info, player));
        match &card {
            Card::Build => {
                if !running {
                    ui.disable();
                }
                // What the player holds, for what the buildings here
                // require of them.
                let holdings = session
                    .info
                    .as_ref()
                    .map(|info| info.holdings(player.id, snapshot));
                let tiles: Vec<_> = BUILD_MENU
                    .iter()
                    .filter_map(|&building| {
                        let info = session.info.as_ref()?;
                        let def = info.building_def(building)?;
                        if def.category != placement.category {
                            return None;
                        }
                        let mut tile = build_tile(def, player, &placement);
                        tile.icon = icons.get(&building).copied();
                        tile.glow = wanted == Some(building);
                        let blocker = info
                            .locked_because(building, &player.researched_techs)
                            .or_else(|| {
                                (building == BuildingType::TownCenter)
                                    .then(|| city_limit_reached(&session, snapshot, player))
                                    .flatten()
                            })
                            .or_else(|| build_blocker(def, player, snapshot, info, &roster));
                        if def.is_wonder() {
                            tile.time = crew_time(def, session.tick_rate);
                        }
                        if let Some(blocker) = blocker {
                            tile.enabled = false;
                            tile.subtitle = in_brief(&blocker);
                            tile.blocker = Some(blocker);
                            // The blocker says why; a red "Need 600
                            // stone" under "Built by the Romans" only
                            // misleads.
                            tile.short = ResourceBundle::ZERO;
                        }
                        // What it requires, ticked off, unless it is no
                        // longer theirs to build at all.
                        if wonder_taken(def, player, snapshot, &roster).is_none() {
                            tile.checklist = holdings
                                .as_ref()
                                .map(|holdings| info.checklist(building, holdings))
                                .unwrap_or_default();
                            if let Some(lacking) = tile.checklist.iter().find(|line| !line.met) {
                                tile.enabled = false;
                                if tile.subtitle.is_empty() {
                                    tile.subtitle = needs(&in_brief(&lacking.text));
                                }
                                tile.pin = Some(pins.is_pinned(&super::Pin::Building(building)));
                            }
                        }
                        Some(build::Entry {
                            kind: building,
                            footprint: def.footprint,
                            tile,
                        })
                    })
                    .collect();
                if let Some(action) = build::show(ui, &hud, &placement, &tiles, wanted_category) {
                    if running {
                        action.apply(&mut placement, &mut pins, &mut input);
                    }
                }
            }
            Card::Train {
                building,
                units,
                note,
                upgrades,
                exchange,
            } => {
                let places = Places::of(ui.available_rect_before_wrap(), menu);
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
                let queued_population = queued_population(snapshot, &session, me);
                let mut caravan_note = None;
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
                        let mut blocker = train_blocker(queue.items.len(), places, room);
                        let short = cost::shortfall(&cost, &player.resources);
                        let tooltip = match (unit, &def.signature) {
                            (_, Some(signature)) => signature.detail.clone(),
                            (UnitType::Caravan, _) => {
                                let (used, limit) = caravan_places(snapshot, me);
                                caravan_note = Some(format!("Caravans {used}/{limit} · {note}"));
                                if used >= limit {
                                    blocker = Some(format!("Caravan limit reached ({used}/{limit})"));
                                }
                                let mut text = format!(
                                    "One caravan per settled city. {used} of {limit} places used, including orders."
                                );
                                if used > limit && here > 0 {
                                    text.push_str(" Extra caravans wait in the queue until a place opens.");
                                } else if limit < 2 {
                                    text.push_str(" A second city opens a trade route.");
                                }
                                text
                            }
                            (UnitType::Warship, _) => "Fast ship for fleet battles.".to_owned(),
                            (UnitType::HeavyWarship, _) => format!(
                                "Slow ship for coastal sieges.\n{}% damage to buildings · \
                                 {}% to units",
                                def.vs_buildings, def.vs_units
                            ),
                            _ => String::new(),
                        };
                        let step = def.cost_step;
                        // The one being trained now.
                        let progress = queue
                            .items
                            .first()
                            .filter(|item| item.kind == QueueKind::Unit(unit))
                            .map(|item| {
                                1.0 - item.ticks_remaining as f32 / item.total_ticks.max(1) as f32
                            });
                        Some((
                            unit,
                            Tile {
                                title: def.name.clone(),
                                subtitle: blocker.as_deref().map(in_brief).unwrap_or_default(),
                                tooltip,
                                recruit: Some(UnitStats::new(def, &modifiers)),
                                signature: def.signature.is_some(),
                                time: training_time(def, &modifiers, session.tick_rate),
                                price: Some(cost),
                                price_step: (step != ResourceBundle::ZERO).then_some(step),
                                short,
                                enabled: blocker.is_none() && short == ResourceBundle::ZERO,
                                blocker,
                                progress,
                                badge: Some(here),
                                hotkey: settings.keys.cap(Action::Train(unit)),
                                icon: unit_icons.get(&unit).copied(),
                                glow: focus.as_ref().is_some_and(|focus| focus.trains(unit)),
                                ..Default::default()
                            },
                        ))
                    })
                    .collect();
                // Those who work inside may be let out: they come out
                // as citizens, and may be called back in.
                let inside = inside.filter(|(workers, ..)| *workers != UnitType::Citizen);
                let let_out = inside.map(|(workers, now, _)| let_out_tile(&session, workers, now));
                // Those out, nearest first, and the places free for
                // them: not those someone is being trained for.
                let out: Vec<EntityId> = match (inside, trainer) {
                    (Some((workers, ..)), Some(trainer)) => {
                        let_out_of(snapshot, me, workers, trainer.position)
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
                // The two places beside Train Citizen belong to this city.
                let bell = trainer
                    .filter(|e| {
                        !tutorial.running()
                            && e.entity_type == EntityType::Building(BuildingType::TownCenter)
                            && e.construction.is_none()
                            && e.assimilating.is_none()
                    })
                    .and_then(|e| {
                        let info = session.info.as_ref()?;
                        let capacity = shared::shelter_capacity(info.city_types(e.id), |age| {
                            info.tech_tree().age_reached(&player.current_age.0, age)
                        });
                        Some(bell_tiles(snapshot, me, e.id, capacity))
                    });
                let shown: Vec<&Tile> = tiles
                    .iter()
                    .map(|(_, tile)| tile)
                    .chain(bell.iter().flat_map(|(_, tiles)| tiles))
                    .chain(let_out.iter())
                    .chain(call_back.iter().map(|(tile, _)| tile))
                    .collect();
                let heading = bell.as_ref().map_or("Train", |(title, _)| title.as_str());
                heading_at(ui, places.head, heading);
                let click = floating::tiles(ui, &places, &shown);
                match click {
                    Some(TileClick::Primary(index)) if bell.is_some() && index >= tiles.len() => {
                        order = Some(if index == tiles.len() {
                            GameCommand::TownBell { city: *building }
                        } else {
                            GameCommand::AllClear { city: *building }
                        });
                    }
                    Some(TileClick::Primary(index)) if index == tiles.len() => {
                        if let_out.as_ref().is_some_and(|tile| tile.enabled) {
                            order = Some(GameCommand::Ungarrison {
                                building: *building,
                            });
                        }
                    }
                    Some(TileClick::Primary(index)) if index == tiles.len() + 1 => {
                        if let Some((_, free)) = call_back.as_ref().filter(|(tile, _)| tile.enabled)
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
                if !crate::ui::blocks_shortcuts(ctx) {
                    for (unit, tile) in &tiles {
                        let train = Action::Train(*unit);
                        let pressed = settings.keys.just_pressed(train, &keyboard);
                        if pressed && tile.enabled && order.is_none() {
                            order = Some(GameCommand::QueueUnit {
                                building: *building,
                                unit_type: *unit,
                            });
                        }
                    }
                }
                let name = |kind: &QueueKind| queued_name(&session, me, kind);
                if let Some(queue_index) = floating::queue(ui, places.queue(), &queue.items, name) {
                    order = Some(GameCommand::CancelProduction {
                        building: *building,
                        queue_index,
                    });
                }
                let at = places.note(shown.len(), true);
                floating::words(
                    ui,
                    at,
                    caravan_note.as_deref().unwrap_or(note),
                    12.0,
                    palette::PARCHMENT_DIM,
                );
                if let Some(here) = upgrades {
                    let title = if *here == BuildingType::TownCenter {
                        "City improvements"
                    } else {
                        "Upgrades"
                    };
                    heading_at(ui, places.side_head, title);
                    let shelf = research::Shelf {
                        building: *building,
                        lines: research_at(*here, PRODUCTION_QUEUE_SIZE),
                        age,
                        notes: "",
                    };
                    let tree = research::Tree {
                        hud: &hud,
                        open: &mut open_tree,
                        live: running,
                    };
                    if let Some(id) = research::beside(ui, places.side, menu, &shelf, tree) {
                        order = Some(GameCommand::ResearchTech {
                            building: *building,
                            tech_id: TechId::new(id),
                        });
                    }
                }
                if *exchange {
                    let title = format!("Market · gold per {}", shared::LOT);
                    heading_at(ui, places.side_head, &title);
                    let mut rows = exchange_rows(&session, &snapshot.market, player);
                    if focus == Some(super::tutorial::Focus::SellWood) {
                        let wood = exchange_id("sell", ResourceType::Wood);
                        for (id, tile) in rows.iter_mut().flat_map(|row| &mut row.cells) {
                            tile.glow = *id == wood;
                        }
                    }
                    if let Some(id) = side_table(ui, places.side, &rows) {
                        order = exchange_order(*building, &id);
                    }
                }
            }
            Card::Research {
                building,
                building_type,
                notes,
                ..
            } => {
                let shelf = research::Shelf {
                    building: *building,
                    lines: research_at(*building_type, RESEARCH_QUEUE_SIZE),
                    age,
                    notes: &notes.join(" "),
                };
                let tree = research::Tree {
                    hud: &hud,
                    open: &mut open_tree,
                    live: running,
                };
                if let Some(id) = research::card(ui, menu, &shelf, tree) {
                    order = Some(GameCommand::ResearchTech {
                        building: *building,
                        tech_id: TechId::new(id),
                    });
                }
            }
            Card::Orders { scouts, exploring } => {
                let places = Places::of(ui.available_rect_before_wrap(), menu);
                heading_at(ui, places.head, "Orders");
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
                    hotkey: settings.keys.cap(Action::Explore),
                    mark: Some(Mark::Explore),
                    glow: focus == Some(super::tutorial::Focus::Explore),
                    ..Default::default()
                };
                let clicked = matches!(
                    floating::tiles(ui, &places, &[&tile]),
                    Some(TileClick::Primary(_))
                );
                // Unless a text field has the keyboard.
                let pressed = !crate::ui::blocks_shortcuts(ctx)
                    && settings.keys.just_pressed(Action::Explore, &keyboard);
                if clicked || pressed {
                    order = Some(explore_toggle(scouts, *exploring));
                }
                let note = "Right-click to move. Scouts take no attrition inside other borders.";
                let at = places.note(1, false);
                floating::words(ui, at, note, 12.5, palette::PARCHMENT_DIM);
            }
            Card::Garrison {
                building,
                inside,
                capacity,
                notes,
            } => {
                let places = Places::of(ui.available_rect_before_wrap(), menu);
                heading_at(ui, places.head, "Garrison");
                let tile = Tile {
                    title: "Let out".to_owned(),
                    subtitle: format!("{inside} of {capacity} inside"),
                    tooltip: if *inside > 0 {
                        "Let every soldier inside out, to stand round its walls.".to_owned()
                    } else {
                        "Nobody is inside. Select soldiers and right-click it to send them in."
                            .to_owned()
                    },
                    enabled: *inside > 0,
                    mark: Some(Mark::LetOut),
                    ..Default::default()
                };
                let click = floating::tiles(ui, &places, &[&tile]);
                if matches!(click, Some(TileClick::Primary(_))) {
                    order = Some(GameCommand::Ungarrison {
                        building: *building,
                    });
                }
                // How to fill it beside the tile; what it does for the city
                // is beside that, or in the selection's box (`aside`).
                let (how, rest) = notes
                    .split_first()
                    .map_or(("", &[][..]), |(how, rest)| (how.as_str(), rest));
                floating::words(ui, places.note(1, false), how, 12.5, palette::PARCHMENT_DIM);
                let mut side = places.side;
                for line in rest {
                    let height = floating::words(ui, side, line, 12.5, palette::PARCHMENT_DIM);
                    side.min.y += height + 6.0;
                }
            }
            Card::Silo(id) => {
                order = silo::show(ui, menu, *id, &session, player, &mut input, running);
            }
            Card::Air { bases } => {
                let look = airfield::Look {
                    session: &session,
                    snapshot,
                    player,
                    modifiers: &modifiers,
                    pictures: &tier_pictures,
                    research: &research_pictures,
                    keys: &settings.keys,
                };
                let squadron = Action::Train(UnitType::Squadron);
                let train = !crate::ui::blocks_shortcuts(ctx)
                    && settings.keys.just_pressed(squadron, &keyboard);
                let board = look.board(bases, input.armed);
                match board.and_then(|board| airfield::show(ui, menu, &board, train)) {
                    Some(airfield::Press::Arm(armed)) => {
                        input.armed = (input.armed != Some(armed)).then_some(armed);
                    }
                    Some(airfield::Press::Order(command)) => {
                        input.armed = None;
                        order = Some(command);
                    }
                    None => {}
                }
            }
            Card::Gate { building } => {
                // A tile for each fitting the gate's definition offers,
                // from the gate's own snapshot entry: fitted ones shown
                // done, the rest at their price.
                let gate = snapshot.entities.iter().find(|e| e.id == *building);
                let def = gate.and_then(|e| match e.entity_type {
                    EntityType::Building(kind) => session.info.as_ref()?.building_def(kind),
                    _ => None,
                });
                let mut tiles: Vec<Tile> = Vec::new();
                if let (Some(def), Some(gate), Some(info)) = (def, gate, session.info.as_ref()) {
                    for fitting in &def.gate_upgrades {
                        let fitted = gate.gate_upgrades.contains(&fitting.kind);
                        let shoots = gate_shooting(fitting, session.tick_rate);
                        let lock = (!fitted)
                            .then(|| {
                                gate_upgrade_blocker(fitting, &gate.gate_upgrades, player, info)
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
                                "Unlocked".to_owned()
                            } else {
                                lock.clone().unwrap_or_default()
                            },
                            tooltip: if fitted {
                                "Available on all your gates.".to_owned()
                            } else {
                                format!(
                                    "Buy once for all current and future gates. Each gate fires \
                                     {shoots} of its walls."
                                )
                            },
                            price: (!fitted).then_some(fitting.cost.clone()),
                            short,
                            enabled: !fitted && lock.is_none() && short == ResourceBundle::ZERO,
                            blocker: lock,
                            done: fitted,
                            ..Default::default()
                        });
                    }
                }
                let (Some(def), Some(info)) = (def, session.info.as_ref()) else {
                    return;
                };
                let line =
                    research::gate_line(tiles, def, info, session.tick_rate, &research_pictures);
                let shelf = research::Shelf {
                    building: *building,
                    lines: vec![line],
                    age,
                    notes: gate_note(gate.is_some_and(|gate| !gate.gate_upgrades.is_empty())),
                };
                let tree = research::Tree {
                    hud: &hud,
                    open: &mut open_tree,
                    live: running,
                };
                if let Some(label) = research::card(ui, menu, &shelf, tree) {
                    let kind = GateUpgrade::ALL.into_iter().find(|k| k.label() == label);
                    order = kind.map(|upgrade| GameCommand::UpgradeGate {
                        gate: *building,
                        upgrade,
                    });
                }
            }
            Card::Site(site) => {
                let places = Places::of(ui.available_rect_before_wrap(), menu);
                heading_at(ui, places.head, "Foundation");
                let tiles = site.tiles(&settings.keys);
                let shown: Vec<&Tile> = tiles.iter().collect();
                if let Some(TileClick::Primary(index)) = floating::tiles(ui, &places, &shown) {
                    order = site.order(index);
                }
                let at = places.note(shown.len(), false);
                floating::words(ui, at, &site.note, 12.5, palette::PARCHMENT_DIM);
            }
            Card::Army {
                units,
                armed,
                stance,
            } => {
                let mut orders = order_tiles(*armed, &settings.keys);
                orders[0].glow = focus == Some(super::tutorial::Focus::AttackMove);
                let stances = Stance::ALL.map(|each| stance_tile(each, *stance == Some(each)));
                // Keyboard orders already go through handle_pointer. Mirror the
                // bound key for paint only, including a repeat of an armed order.
                let keyed = if running && !super::blocks_shortcuts(ctx) {
                    let tapped = |action| settings.keys.just_pressed(action, &keyboard);
                    match armed {
                        _ if tapped(Action::Stop) => Some(2),
                        Some(Armed::AttackMove) if tapped(Action::AttackMove) => Some(0),
                        Some(Armed::Patrol) if tapped(Action::Patrol) => Some(1),
                        _ => None,
                    }
                } else {
                    None
                };
                let picked = floating::army(ui, menu, &orders, &stances, keyed);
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
            }
            Card::Note { title, lines, .. } => {
                heading(ui, title, width);
                for line in lines {
                    note_line(ui, line);
                }
            }
        }
    });
    if placement.research_tree != open_tree {
        placement.research_tree = open_tree;
    }
    if let (Some(order), true) = (order, running) {
        // With Shift a scout explores once it is done with the rest.
        let last = keyboard.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        crate::input::give(&mut session, order, last);
    }
    if refused(ctx) {
        session.feedback.refuse();
    }
}

/// The key a click on a button that can't be used is kept under until the
/// card is drawn, which passes it on to be heard.
const REFUSED: &str = "command_card_refused";

/// Note a click on a button that can't be used now. What it waits for is on
/// the button and in its tooltip.
fn refuse(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(REFUSED), true));
}

/// Whether there has been one since this was last asked.
fn refused(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.remove_temp(egui::Id::new(REFUSED)))
        .unwrap_or(false)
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
                aside: vec![def.description.clone()],
            };
        }
        return Card::Note {
            title: "A Rival's".to_owned(),
            lines: vec![
                "It takes no orders from you.".to_owned(),
                "Select your soldiers and right-click it to attack.".to_owned(),
            ],
            aside: vec!["Right-click it with soldiers to attack.".to_owned()],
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
    let fighters = crate::input::fighters_selected(session, selection);
    if !fighters.is_empty() {
        return Card::Army {
            stance: shared_stance(snapshot, &fighters),
            units: fighters,
            armed,
        };
    }
    // Squadrons take their orders through their base.
    let bases = crate::input::sorties::bases_selected(session, selection);
    if !bases.is_empty() {
        return Card::Air { bases };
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
                "Right-click another city or its market to trade with it.".to_owned(),
                "Red lines show active routes. Longer trips pay more gold.".to_owned(),
                "Any other order ends their trading.".to_owned(),
            ],
            aside: vec![
                "Right-click another city or its market to trade with it. The farther it is, \
                 the more each trip pays."
                    .to_owned(),
            ],
        };
    }
    if let Some(site) = session
        .info
        .as_ref()
        .and_then(|info| site::Site::of(&mine, snapshot, info, selection.active_player))
    {
        return Card::Site(site);
    }
    let [one] = mine[..] else {
        return Card::Note {
            title: "Commands".to_owned(),
            lines: vec![
                "Select citizens to build.".to_owned(),
                "Select a building to train or research.".to_owned(),
            ],
            aside: Vec::new(),
        };
    };
    let income = session
        .info
        .as_ref()
        .map_or(1, |info| info.setup().rules.income_factor());
    let output = std::cell::LazyCell::new(|| {
        let info = session.info.as_ref()?;
        let owner = snapshot.players.iter().find(|p| Some(p.id) == one.owner)?;
        Some(info.modifiers(owner, snapshot))
    });
    let ticks = u64::from(session.tick_rate.max(1)) * 60;
    let workplace = |work: shared::WorkDef, workers, boost| {
        let Some(mods) = output.as_ref() else {
            return work.per_minute * workers;
        };
        let bonus = mods
            .gather_rate_bonus
            .get(&work.resource)
            .copied()
            .unwrap_or_default();
        let rate = shared::worker_rate(work.per_minute, session.tick_rate);
        mods.worker_income(
            u64::from(income * shared::workplace_output(rate, workers, bonus, boost)),
            ticks,
        )
    };
    let EntityType::Building(building) = one.entity_type else {
        let (lines, aside) = match one.entity_type {
            EntityType::Unit(UnitType::FishingBoat) => {
                let boat = session
                    .info
                    .as_ref()
                    .and_then(|info| info.unit_def(UnitType::FishingBoat));
                let mut nets = "Right-click a fish site to cast nets there".to_owned();
                if let Some(fishing) = boat.and_then(|def| def.fishing) {
                    let catch = |resource, amount: u32| {
                        let Some(mods) = output.as_ref() else {
                            return amount;
                        };
                        let bonus = mods
                            .gather_rate_bonus
                            .get(&resource)
                            .copied()
                            .unwrap_or_default()
                            .max(-100);
                        let rate = u64::from(amount) * 1000 * (100 + bonus) as u64 / 100 / ticks;
                        mods.worker_income(rate * u64::from(income), ticks)
                    };
                    nets += &format!(
                        ": {} food and {} gold a minute",
                        catch(ResourceType::Food, fishing.food_per_minute),
                        catch(ResourceType::Gold, fishing.gold_per_minute)
                    );
                }
                nets.push('.');
                let sail = "Right-click the water to sail there.";
                (vec![nets.clone(), sail.to_owned()], vec![nets])
            }
            EntityType::Unit(UnitType::Squadron) => {
                let lost = "Its base is lost. It lands at another airfield of yours with room, \
                            or comes down.";
                (vec![lost.to_owned()], vec![lost.to_owned()])
            }
            _ => (vec!["Right-click to move.".to_owned()], Vec::new()),
        };
        return Card::Note {
            title: "Commands".to_owned(),
            lines,
            aside,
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
            aside: Vec::new(),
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
            aside: vec![
                "It can train and be repaired once it has settled in. Its old owner can still \
                 take it back."
                    .to_owned(),
            ],
        };
    }
    if building == BuildingType::MissileSilo
        && selection.selected.len() == 1
        && one.construction.is_none()
    {
        return Card::Silo(one.id);
    }
    if let Some(garrison) = &def.garrison {
        let in_city = session.info.as_ref().is_some_and(|info| {
            info.territory()
                .city_at(selection.active_player, one.position[0], one.position[2])
                .is_some()
        });
        return garrison_card(snapshot, one, def, garrison, session.tick_rate, in_city);
    }
    if building == BuildingType::Gate && !def.gate_upgrades.is_empty() {
        return Card::Gate { building: one.id };
    }
    if !def.trains.is_empty() {
        let note = match (def.work, one.workplace.as_ref()) {
            // Units that work inside (scholars at a university).
            (Some(work), Some(place)) if work.workers != UnitType::Citizen => format!(
                "{} of {} scholars inside · {} {} a minute.",
                place.workers,
                place.slots,
                workplace(work, place.workers, place.city_boost),
                resource_word(work.resource)
            ),
            _ if building == BuildingType::Dockyard => {
                "Your land units can row across water now. Right-click the water to set a \
                 rally point."
                    .to_owned()
            }
            _ if def.exchange => "Prices are shared.".to_owned(),
            _ if def.trains.iter().any(|&unit| trades(session, unit)) => {
                "A caravan sets out at once for your farthest city. Select caravans and \
                 right-click another city or its market to trade with it: they are \
                 paid gold at each end, more the farther apart the cities are."
                    .to_owned()
            }
            _ if def.trains.contains(&UnitType::Citizen) => {
                "Right-click a spot or a workplace to rally there.".to_owned()
            }
            _ => "Right-click to set a rally point.".to_owned(),
        };
        return Card::Train {
            building: one.id,
            units: def.trains.clone(),
            note,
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
                    "While it stands, this city shoots at enemies within {range:.0} tiles of its walls. Religion reaches further; taxation pays gold for your land."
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
        let lines = session
            .info
            .as_ref()
            .map_or(0, |info| research::count(info.tech_tree(), building));
        return Card::Research {
            building: one.id,
            building_type: building,
            lines,
            notes,
        };
    }
    if let (Some(work), Some(place)) = (def.work, one.workplace.as_ref()) {
        let each = workplace(work, 1, place.city_boost);
        let what = resource_word(work.resource);
        let help = "Right-click it with citizens to put them to work.";
        return Card::Note {
            title: def.name.clone(),
            lines: vec![
                format!(
                    "{} of {} workers · {each} {what} per worker each minute{}.",
                    place.workers,
                    place.slots,
                    if place.city_boost > 0 {
                        format!(" (+{}% from this city)", place.city_boost)
                    } else {
                        String::new()
                    }
                ),
                help.to_owned(),
            ],
            // With every place taken, there is nobody to send.
            aside: if place.workers < place.slots {
                vec![format!(
                    "Each worker brings in {each} {what} a minute. {help}"
                )]
            } else {
                vec![format!("Each worker brings in {each} {what} a minute.")]
            },
        };
    }
    let mut lines = vec![def.description.clone()];
    if def.is_wonder() {
        lines.push(WONDER_UNTOUCHABLE.to_owned());
    }
    Card::Note {
        title: def.name.clone(),
        lines,
        aside: vec![def.description.clone()],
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
        mark: Some(Mark::LetOut),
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
                 there is no room for more. Or select some and right-click this building."
            ),
            (1, _) => format!(
                "Call the {who} you let out back in. Or select it and right-click this building."
            ),
            _ => format!(
                "Call the {out} {who}s you let out back in. Or select some and right-click \
                 this building."
            ),
        },
        enabled: coming > 0,
        mark: Some(Mark::CallBack),
        ..Default::default()
    }
}

/// Both HUD layouts use the same three places and the same heading. Keep
/// the count there even when there is only room for the marks on the tiles.
fn bell_tiles(
    snapshot: &WorldSnapshot,
    me: PlayerId,
    city: EntityId,
    capacity: u32,
) -> (String, [Tile; 2]) {
    let (mut inside, mut coming) = (0, 0);
    for unit in snapshot.entities.iter().filter(|e| e.owner == Some(me)) {
        let Some(task) = unit.citizen.as_ref().filter(|c| c.building == Some(city)) else {
            continue;
        };
        match task.activity {
            shared::CitizenActivity::ToShelter => coming += 1,
            shared::CitizenActivity::Sheltered => inside += 1,
            _ => {}
        }
    }
    let status = format!("{inside}/{capacity} inside · {coming} coming");
    let held = inside + coming;
    let bell = Tile {
        title: "Town Bell".into(),
        subtitle: if held >= capacity { "Full".into() } else { format!("{} free", capacity - held) },
        tooltip: format!("{status}. Call the nearest citizens in this city. Builders and repair crews stay at work. Those called stop earning as they run. The city gains 1 armor while anyone is inside."),
        enabled: held < capacity,
        mark: Some(Mark::Bell),
        ..Default::default()
    };
    let clear = Tile {
        title: "All Clear".into(),
        subtitle: format!("{inside} inside"),
        tooltip: format!("{status}. Call off the runners and let everyone out. Citizens return to their former workplaces if places are free."),
        enabled: held > 0,
        mark: Some(Mark::LetOut),
        ..Default::default()
    };
    (status, [bell, clear])
}

/// A castle's card: how many soldiers are inside, its arrows, its border.
fn garrison_card(
    snapshot: &WorldSnapshot,
    one: &EntitySnapshot,
    def: &BuildingDef,
    garrison: &shared::GarrisonDef,
    tick_rate: u32,
    in_city: bool,
) -> Card {
    let inside = snapshot
        .entities
        .iter()
        .filter(|e| e.inside == Some(one.id))
        .count() as u32;
    let mut notes = vec![format!(
        "{inside} of {} soldiers inside. Select soldiers and right-click it to garrison them.",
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
        notes.push(if in_city {
            format!(
                "Extends this city's border by {} tiles. Only the largest bonus applies.",
                def.border_push
            )
        } else {
            format!(
                "Can push the nearby border up to {} tiles into neutral ground.",
                shared::FRONTIER_PUSH
            )
        });
    }
    Card::Garrison {
        building: one.id,
        inside,
        capacity: garrison.capacity,
        notes,
    }
}

/// Under the gate's upgrades: whose they are and, on a gate with none yet,
/// what the circle around it is.
fn gate_note(fitted: bool) -> &'static str {
    if fitted {
        "Upgrades apply to all your gates, now and later."
    } else {
        "The dashed circle previews arrow slits. Upgrades apply to all your gates, now and later."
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

/// What a gate with this upgrade shoots, as its button and the button's
/// tooltip both say it: "1 arrow every 2.5 seconds within 6 tiles".
fn gate_shooting(fitting: &shared::GateUpgradeDef, tick_rate: u32) -> String {
    let attack = fitting.attack;
    let volley = fitting.kind.volley_phrase(attack.arrows);
    format!(
        "{volley} every {} within {} tiles",
        seconds_label(attack.cooldown_ticks, tick_rate),
        format_range_tiles(attack.range)
    )
}

/// Why `player` can't buy this empire upgrade yet, besides its price.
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

/// ProductionItem::advance carries hundredths of a tick between updates.
/// Show the duration of a new order at the current production speed.
fn training_time(def: &sim::UnitDef, mods: &sim::Modifiers, tick_rate: u32) -> String {
    let speed = mods.training_rate();
    seconds_label((def.train_time_ticks * 100).div_ceil(speed), tick_rate)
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

/// A row of the market's table: a resource and its deals.
struct ExchangeRow {
    label: String,
    /// (id of the deal, cell)
    cells: Vec<(String, Tile)>,
}

/// The market's table: a row for each resource the player may trade, with
/// what a lot costs to buy and pays when sold, at the prices everyone shares,
/// in the cells' titles (a short cell has room for nothing else).
/// A cell's id is the deal and the resource ([`exchange_order`]).
fn exchange_rows(
    session: &SimSession,
    market: &shared::MarketPrices,
    player: &PlayerSnapshot,
) -> Vec<ExchangeRow> {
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
            Some(ExchangeRow {
                label: format!("{}{trend}", capitalised(word)),
                cells: vec![
                    (exchange_id("buy", resource), buy_tile),
                    (exchange_id("sell", resource), sell_tile),
                ],
            })
        })
        .collect()
}

/// The id of the cell that buys or sells `resource`.
fn exchange_id(deal: &str, resource: ResourceType) -> String {
    format!("{deal}:{}", resource_word(resource))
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
        _ => capitalised(line),
    }
}

/// What advancing into `age` does, for its tooltip: a new era if it starts
/// one, the population cap and storage it raises, and what it opens
/// (buildings, wonders, unit upgrades, the next Library level).
fn age_about(info: &crate::session::MatchInfo, age: &sim::AgeDef, raise: u32) -> String {
    let tree = info.tech_tree();
    if age.order == 1 {
        return format!("Every empire starts in the {}.", age.name);
    }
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
    let improvements: Vec<_> = tree
        .techs
        .iter()
        .filter(|tech| {
            tech.researched_at == BuildingType::TownCenter && tree.age_of_tech(tech).id == age.id
        })
        .map(|tech| tech.name.as_str())
        .collect();
    if !improvements.is_empty() {
        lines.push(format!(
            "Cities can research {}.",
            improvements.join(" and ")
        ));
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

/// The steps on the tiles of the local player's `here`, for a test.
#[cfg(test)]
pub(super) fn next_steps(session: &SimSession, here: BuildingType) -> Vec<String> {
    let snapshot = session.current.as_ref().expect("a match");
    let mut players = snapshot.players.iter();
    let player = players.find(|p| p.id == session.player).expect("a player");
    let none = HashMap::new();
    let lines = research::lines(session, snapshot, player, 0, here, false, &none);
    research::menu_tiles(&lines)
        .iter()
        .map(|(_, step)| step.id.clone())
        .collect()
}

/// Whether `player` has no room for more research at their buildings of
/// this kind: research goes to whichever of them, finished and settled,
/// has the shortest queue (the sim's `research`), so only when every one
/// is full.
fn research_full(
    snapshot: &WorldSnapshot,
    player: PlayerId,
    kind: BuildingType,
    capacity: usize,
) -> bool {
    !snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player) && e.entity_type == EntityType::Building(kind))
        .filter(|e| e.construction.is_none() && e.assimilating.is_none())
        .filter_map(|e| e.production_queue.as_ref())
        .any(|queue| queue.items.len() < capacity)
}

/// The width of the market's row labels, at most.
const ROW_LABEL_WIDTH: f32 = 92.0;
/// The narrowest cell a deal still fits in.
const CELL_LEAST: f32 = 26.0;
/// Height bounds of a row.
const ROW_MAX: f32 = 56.0;
const ROW_MIN: f32 = 17.0;

/// The market's table: a label cell, then a cell for each deal, rows
/// touching. Rows share the height there is. Returns the id clicked.
fn exchange_grid(ui: &mut egui::Ui, rows: &[ExchangeRow], width: f32) -> Option<String> {
    let columns = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0).max(1);
    let room = ui.available_height();
    let height = (room / rows.len().max(1) as f32).clamp(ROW_MIN, ROW_MAX);
    let labels = ROW_LABEL_WIDTH.min(width * 0.44);
    let cell_width = ((width - labels) / columns as f32).max(CELL_LEAST);
    let origin = ui.cursor().min;
    ui.allocate_exact_size(
        vec2(
            labels + cell_width * columns as f32,
            height * rows.len() as f32,
        ),
        egui::Sense::hover(),
    );
    let mut clicked = None;
    for (r, row) in rows.iter().enumerate() {
        let top = origin.y + r as f32 * height;
        let label = egui::Rect::from_min_size(egui::pos2(origin.x, top), vec2(labels, height));
        paint_row_label(ui, label, &row.label);
        for (col, (id, tile)) in row.cells.iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                egui::pos2(origin.x + labels + col as f32 * cell_width, top),
                vec2(cell_width, height),
            );
            let response = ui.interact(rect, ui.id().with(("deal", id)), egui::Sense::click());
            paint_cell(ui, rect, tile, response.hovered());
            if response.clicked() && tile.enabled {
                clicked = Some(id.clone());
            } else if response.clicked() && !tile.done {
                refuse(ui.ctx());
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
    // Smaller until it fits ("Woodcutting" is long for the column), or on
    // two lines where there is room ("Chariot Archer").
    let room = rect.width() - 12.0;
    let least = if rect.height() >= 34.0 && text.contains(' ') {
        10.5
    } else {
        8.0
    };
    let mut size = 11.5;
    let mut galley = theme::display_galley(ui, text, size, 1.0, palette::GOLD);
    while galley.size().x > room && size > least {
        size -= 0.5;
        galley = theme::display_galley(ui, text, size, 0.6, palette::GOLD);
    }
    let mut left = rect.left() + 6.0;
    if galley.size().x > room {
        galley = theme::display_galley_wrap(ui, text, size, 0.4, palette::GOLD, room);
        // Laid out around its middle.
        left -= galley.rect.left();
    }
    let at = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
    painter
        .with_clip_rect(rect.shrink(1.0))
        .galley(at, galley, palette::GOLD);
}

fn heading(ui: &mut egui::Ui, title: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), egui::Sense::hover());
    heading_at(ui, rect, title);
}

fn heading_at(ui: &egui::Ui, rect: egui::Rect, title: &str) {
    if rect.width() < 30.0 {
        return;
    }
    // Smaller where the menu is narrow, and only then cut short.
    let room = rect.width();
    let mut size = 15.0;
    let mut galley = theme::display_galley(ui, title, size, 1.5, palette::GOLD);
    while galley.size().x > room && size > 11.0 {
        size -= 0.5;
        galley = theme::display_galley(ui, title, size, size * 0.08, palette::GOLD);
    }
    if galley.size().x > room {
        galley = theme::display_galley_within(ui, title, size, 0.4, palette::GOLD, room);
    }
    ui.painter().galley(
        rect.left_center() - vec2(0.0, galley.size().y / 2.0),
        galley,
        palette::GOLD,
    );
}

/// A table beside a card's tiles. In a small window it scrolls by itself,
/// and the tiles stay where they are.
fn side_table(ui: &mut egui::Ui, side: egui::Rect, rows: &[ExchangeRow]) -> Option<String> {
    let mut child = ui.new_child(UiBuilder::new().max_rect(side));
    egui::ScrollArea::both()
        .id_salt("side_table")
        .auto_shrink(false)
        .min_scrolled_width(0.0)
        .min_scrolled_height(0.0)
        .show(&mut child, |ui| {
            let width = ui.available_width();
            exchange_grid(ui, rows, width)
        })
        .inner
}

/// What a building's queue holds, by name.
fn queued_name(session: &SimSession, owner: PlayerId, kind: &QueueKind) -> String {
    let info = session.info.as_ref();
    let name = info.and_then(|info| match kind {
        QueueKind::Unit(unit) => Some(info.unit_def_of(Some(owner), *unit)?.name.clone()),
        QueueKind::Research(id) => {
            let tree = info.tech_tree();
            let tech = tree.get_tech(id).map(|tech| tech.name.clone());
            tech.or_else(|| Some(tree.get_age(id)?.name.clone()))
        }
    });
    name.unwrap_or_default()
}

fn note_line(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(12.0)
            .color(palette::PARCHMENT_DIM),
    );
}

/// A cell's face, and the ink of what it says.
fn paint_face(ui: &egui::Ui, rect: egui::Rect, tile: &Tile, hovered: bool) -> Color32 {
    let hovered = hovered && tile.enabled;
    let (fill, ink) = if tile.selected {
        (palette::CARD_SELECTED, palette::GOLD_BRIGHT)
    } else if hovered {
        (palette::BUTTON_HOVER, palette::GOLD_BRIGHT)
    } else if tile.enabled {
        (palette::BUTTON, palette::PARCHMENT)
    } else {
        (palette::BUTTON, palette::PARCHMENT_DIM)
    };
    ui.painter().rect_filled(rect, 0.0, fill);
    ink
}

/// A cell of a table: its name, and under it, where the cell is tall enough,
/// how it stands, what it waits for or what it costs.
fn paint_cell(ui: &egui::Ui, rect: egui::Rect, tile: &Tile, hovered: bool) {
    let ink = paint_face(ui, rect, tile, hovered);
    let painter = ui.painter().with_clip_rect(rect.shrink(1.0));
    let room = rect.width() - 8.0;
    let size = (rect.height() * 0.3).clamp(10.0, 13.0);
    let name = tile::one_line(&painter, &tile.title, size, room, ink);
    let (width, height) = (name.size().x, name.size().y);
    let middle = rect.center();
    let at = |width: f32, y: f32| egui::pos2(middle.x - width / 2.0, y);
    let waits = tile.blocker.as_deref().map(in_brief);
    let words = Some(tile.subtitle.clone())
        .filter(|line| !line.is_empty())
        .or(waits);
    if rect.height() < 36.0 {
        painter.galley(at(width, middle.y - height / 2.0), name, ink);
    } else if let Some(words) = words {
        let quiet = if tile.enabled || tile.selected {
            palette::PARCHMENT_DIM
        } else {
            palette::GOLD.gamma_multiply(0.75)
        };
        let line = tile::reason(&painter, &words, 11.0, room, quiet);
        let top = middle.y - (height + line.size().y) / 2.0;
        painter.galley(at(width, top), name, ink);
        painter.galley(at(line.size().x, top + height), line, quiet);
    } else if let Some(price) = tile.price {
        let price = cost::fit(&painter, &price, ink, &tile.short, room, 11.0, 8.0);
        let top = middle.y - (height + price.height()) / 2.0;
        painter.galley(at(width, top), name, ink);
        price.paint(&painter, egui::pos2(middle.x, top + height));
    } else {
        painter.galley(at(width, middle.y - height / 2.0), name, ink);
    }
    tile::paint_state(ui, rect, rect.shrink(1.0), tile, hovered);
}

/// How far the tutorial's outline reaches out of its tile, into the gap
/// beside it, and at most into it: not as far as any of a tile's words.
const GLOW_OUT: f32 = 1.5;
const GLOW_IN: f32 = 3.5;

/// The tutorial's outline round the tile its step needs: a golden band
/// breathing in and out, wider than any other edge, with a dark line inside
/// it that sets it off from a bright picture.
fn tutorial_glow(ui: &egui::Ui, rect: egui::Rect) {
    const LINE: f32 = 1.0;
    let time = ui.ctx().input(|input| input.time) as f32;
    let pulse = 0.5 + 0.5 * (time * 4.0).sin();
    let band = GLOW_OUT + GLOW_IN - LINE - (1.0 - pulse);
    let gold = Color32::from_rgb(255, 184, 40);
    let gold = gold.lerp_to_gamma(Color32::from_rgb(255, 226, 120), pulse);
    let mut painter = ui.painter().clone();
    // The first tile starts where its card does.
    painter.set_clip_rect(painter.clip_rect().expand(GLOW_OUT));
    for (width, colour) in [(band + LINE, palette::INK_DEEP), (band, gold)] {
        let edge = Stroke::new(width, colour);
        painter.rect_stroke(rect.expand(GLOW_OUT), 0.0, edge, egui::StrokeKind::Inside);
    }
    ui.ctx().request_repaint();
}

fn icon_tooltip(ui: &mut egui::Ui, tile: &Tile) {
    let key = tile.hotkey.as_deref();
    if tile.recruit.is_some() {
        tooltip::heading(ui, &format!("Train {}", tile.title), key);
    } else {
        let title = tile.heading.as_ref().unwrap_or(&tile.title);
        tooltip::heading_with_picture(ui, title, key, tile.picture);
    }
    if let Some(price) = tile.price.filter(|_| !tile.done) {
        cost::row(ui, "Cost", &price, palette::GOLD, &tile.short);
        if let Some(step) = tile.price_step {
            cost::row(
                ui,
                "Each order adds",
                &step,
                palette::GOLD,
                &ResourceBundle::ZERO,
            );
        }
        if !tile.time.is_empty() {
            tooltip::line(ui, &format!("Time  ·  {}", tile.time), palette::PARCHMENT);
        }
    }
    if let Some(refund) = &tile.refund {
        let none = ResourceBundle::ZERO;
        cost::row(ui, "Pays back", refund, palette::BONUS, &none);
    }
    if let Some(recruit) = tile.recruit {
        recruit.show(ui, None);
    }
    if !tile.tooltip.is_empty() {
        tooltip::line(ui, &tile.tooltip, palette::PARCHMENT);
    }
    if tile.done {
        tooltip::line(ui, &tile.subtitle, palette::BONUS);
        return;
    }
    if let Some(progress) = tile.progress {
        let percent = progress.clamp(0., 1.) * 100.;
        tooltip::line(
            ui,
            &format!("In progress  ·  {percent:.0}%"),
            palette::GOLD_BRIGHT,
        );
    }
    if !tile.checklist.is_empty() {
        ui.separator();
        tooltip::line(ui, "Requires", palette::GOLD);
        for line in &tile.checklist {
            checklist_line(ui, line);
        }
    }
    // Training one now doesn't stop it saying why another can't be.
    if let Some(blocker) = &tile.blocker {
        tooltip::line(ui, blocker, palette::DANGER);
    }
    if tile.unaffordable() {
        cost::row(ui, "Short by", &tile.short, palette::DANGER, &tile.short);
    }
    if let Some(pinned) = tile.pin {
        let action = if pinned {
            "Pinned  ·  Right-click to unpin"
        } else {
            "Right-click to pin these requirements"
        };
        tooltip::line(ui, action, palette::GOLD_BRIGHT);
    }
    if tile.badge.is_some_and(|n| n > 0) {
        tooltip::line(
            ui,
            "Right-click to cancel one for a full refund.",
            palette::GOLD_BRIGHT,
        );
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
        tooltip::line(ui, &line.text, colour);
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn training_tooltip_time_tracks_the_speed_used_by_the_queue() {
        let data = sim::GameData::embedded();
        let def = data.unit_defs.for_type(UnitType::Infantry).unwrap();
        for bonus in [0, 25, 40] {
            let mods = sim::Modifiers {
                production_speed_bonus: bonus,
                ..Default::default()
            };
            let mut item = sim::ProductionItem::unit(def, def.cost);
            let mut ticks = 1;
            while !item.advance(bonus as u32) {
                ticks += 1;
            }
            assert_eq!(training_time(def, &mods, 20), seconds_label(ticks, 20));
        }
    }

    #[test]
    fn a_narrow_tooltip_wraps_the_price_and_keeps_the_pin_action() {
        let ctx = egui::Context::default();
        let tile = Tile {
            title: "Hanging Gardens".into(),
            time: "2.5 minutes with 10 builders".into(),
            price: Some(ResourceBundle::splat(1000)),
            short: ResourceBundle::splat(120),
            checklist: vec![crate::session::Checked {
                text: "6 farms (4 of 6)".into(),
                met: false,
            }],
            pin: Some(false),
            ..Default::default()
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(300., 480.));
        let frame = || {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            });
            egui::Area::new(egui::Id::new("tooltip"))
                .fixed_pos(egui::pos2(10., 10.))
                .show(&ctx, |ui| icon_tooltip(ui, &tile));
            ctx.end_pass()
        };
        frame().drop_without_applying_deltas();
        let output = frame();
        let mut lines = Vec::new();
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let bounds = t.galley.rect.translate(t.pos.to_vec2());
                assert!(
                    screen.contains_rect(bounds),
                    "{bounds:?} {:?}",
                    t.galley.text()
                );
                lines.push(t.galley.text());
            }
        }
        assert_eq!(
            lines.iter().filter(|&&s| s == "1000").count(),
            ResourceType::ALL.len()
        );
        assert!(lines.contains(&"6 farms (4 of 6)"));
        assert!(lines.contains(&"Short by"));
        assert!(lines.iter().any(|s| s.contains("Right-click to pin")));
        output.drop_without_applying_deltas();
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
    fn caravan_places_include_idle_and_queued_but_only_settled_own_cities() {
        use shared::{
            BuildingType::*, EntityType::*, PlayerId, ProductionQueueState, QueueItem, QueueKind,
            UnitType::*, WorldSnapshot,
        };
        let me = PlayerId::PLAYER_1;
        let mut snapshot = WorldSnapshot::new(1);
        for (i, kind) in [
            Building(TownCenter),
            Building(TownCenter),
            Building(TownCenter),
            Building(TownCenter),
            Unit(Caravan),
            Unit(Caravan),
            Building(Market),
            Building(Market),
        ]
        .into_iter()
        .enumerate()
        {
            let mut e = shared::MapNode {
                id: shared::EntityId(i as u64 + 1),
                resource: shared::ResourceType::Wood,
                position: [0.; 3],
            }
            .entity();
            e.owner = Some(me);
            e.entity_type = kind;
            snapshot.entities.push(e);
        }
        snapshot.entities[1].construction = Some(0.8);
        snapshot.entities[2].assimilating = Some(40);
        for index in [3, 5, 7] {
            snapshot.entities[index].owner = Some(PlayerId::PLAYER_2);
        }
        for market in &mut snapshot.entities[6..] {
            market.production_queue = Some(ProductionQueueState {
                rally: None,
                items: [Merchant, Caravan]
                    .map(|kind| QueueItem {
                        kind: QueueKind::Unit(kind),
                        ticks_remaining: 0,
                        total_ticks: 70,
                    })
                    .to_vec(),
            });
        }
        assert_eq!(super::caravan_places(&snapshot, me), (2, 1));
        snapshot.entities[2].assimilating = None;
        assert_eq!(super::caravan_places(&snapshot, me), (2, 2));
    }

    #[test]
    fn research_has_room_while_any_of_the_players_buildings_of_the_kind_does() {
        use super::research_full;
        use shared::RESEARCH_QUEUE_SIZE as QUEUE_SIZE;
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
            research_full(&snapshot, ME, BuildingType::Library, QUEUE_SIZE)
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
        assert_eq!(train_blocker(9, None, true), None);
        assert_eq!(train_blocker(10, None, true).as_deref(), Some("Queue full"));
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
    fn seconds_label_shows_a_half_second_and_whole_seconds_whole() {
        assert_eq!(seconds_label(40, 20), "2 seconds");
        assert_eq!(seconds_label(50, 20), "2.5 seconds");
        assert_eq!(seconds_label(800, 20), "40 seconds");
        assert_eq!(seconds_label(350, 20), "17.5 seconds");
    }

    #[test]
    fn format_range_tiles_shows_halves_and_whole_numbers() {
        assert_eq!(format_range_tiles(6.0), "6");
        assert_eq!(format_range_tiles(6.5), "6.5");
        assert_eq!(format_range_tiles(7.5), "7.5");
    }

    #[test]
    fn a_gates_upgrade_says_what_it_shoots() {
        let data = sim::GameData::embedded();
        let gate = data
            .building_defs
            .for_type(BuildingType::Gate)
            .expect("the gate's definition");
        let shoots = |kind| gate_shooting(gate.gate_upgrade(kind).expect("an upgrade"), 20);
        // One arrow, not "1 arrows", and the half second isn't rounded away.
        assert_eq!(
            shoots(GateUpgrade::Arrows),
            "1 arrow every 2.5 seconds within 6 tiles"
        );
        assert!(shoots(GateUpgrade::Crossbows).starts_with("1 bolt every"));
        // The circle is only a preview until the first is bought.
        assert!(gate_note(false).contains("previews") && !gate_note(true).contains("previews"));
        assert!(gate_note(true).contains("all your gates"));
    }

    #[test]
    fn the_army_card_lights_the_armed_order_and_the_stance_they_share() {
        // Nothing armed: no order tile is lit, and each says what it does.
        let mut keys = Keys::default();
        let idle = order_tiles(None, &keys);
        assert!(idle.iter().all(|tile| tile.enabled && !tile.selected));
        assert_eq!(
            idle.each_ref().map(|tile| tile.hotkey.as_deref()),
            [Some("A"), Some("P"), Some("S")]
        );
        // On the player's own keys, their own names.
        keys.choose(Action::Patrol, KeyCode::Space).unwrap();
        let own = order_tiles(None, &keys);
        assert_eq!(own[1].hotkey.as_deref(), Some("Space"));
        // Armed, a tile is lit and asks for the click.
        let patrol = order_tiles(Some(Armed::Patrol), &keys);
        assert_eq!(
            patrol.each_ref().map(|tile| tile.selected),
            [false, true, false]
        );
        assert_eq!(patrol[1].subtitle, "Click the map");
        assert_ne!(patrol[0].subtitle, "Click the map");
        assert!(order_tiles(Some(Armed::AttackMove), &keys)[0].selected);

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
            assert!(tile.enabled && !tile.about.is_empty() && !tile.tooltip.is_empty());
        }
    }

    pub(super) fn click_card(
        size: egui::Vec2,
        pos: egui::Pos2,
        button: egui::PointerButton,
        mut draw: impl FnMut(&mut egui::Ui),
    ) {
        let ctx = egui::Context::default();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            ctx.begin_pass(input);
            egui::Area::new(egui::Id::new("card"))
                .fixed_pos(egui::pos2(0.0, 0.0))
                .show(&ctx, |ui| {
                    // The panel's own ground takes the pointer too.
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::click());
                    draw(&mut ui.new_child(UiBuilder::new().max_rect(rect)));
                });
            ctx.end_pass().drop_without_applying_deltas();
        };
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![button(true)]);
        // The interface has the press: it doesn't fall through to the map.
        assert!(ctx.egui_wants_pointer_input());
        frame(vec![button(false)]);
        frame(Vec::new());
    }

    #[test]
    fn a_click_on_a_stance_or_an_order_counts_for_that_one_only() {
        let orders = order_tiles(None, &Keys::default());
        let stances = Stance::ALL.map(|each| stance_tile(each, false));
        for size in [vec2(626., 186.), vec2(336., 143.), vec2(160., 110.)] {
            let card = egui::Rect::from_min_size(egui::pos2(0., 0.), size);
            let places = Places::of(card, size.x);
            // The first stance is at the top of its column, or on its own
            // line under the orders in a narrow menu.
            let on_stance = if size.x > 200. {
                places.side.left_top() + vec2(20., 10.)
            } else {
                egui::pos2(20., size.y - 12.)
            };
            for (at, wanted) in [
                (on_stance, (None, Some(0))),
                (places.tile(2).center(), (Some(2), None)),
            ] {
                let mut picked = (None, None);
                click_card(size, at, egui::PointerButton::Primary, |ui| {
                    let clicked = floating::army(ui, size.x, &orders, &stances, None);
                    if clicked != (None, None) {
                        picked = clicked;
                    }
                });
                assert_eq!(picked, wanted, "{size:?}");
            }
        }
    }

    #[test]
    fn repeated_orders_move_only_the_glyph_and_only_the_current_stance_is_underlined() {
        for size in [vec2(626., 186.), vec2(160., 110.)] {
            let ctx = egui::Context::default();
            let id = egui::Id::new("army");
            let area = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let stop = Places::of(area, size.x).tile(2);
            let orders = order_tiles(None, &Keys::default());
            let frame = |ms: u32, key, stance| {
                ctx.begin_pass(egui::RawInput {
                    time: Some(f64::from(ms) / 1000.0),
                    ..Default::default()
                });
                let stances = Stance::ALL.map(|s| stance_tile(s, Some(s) == stance));
                let mut ui = egui::Ui::new(ctx.clone(), id, UiBuilder::new().max_rect(area));
                let picked = floating::army(&mut ui, size.x, &orders, &stances, key);
                assert_eq!(picked, (None, None)); // A key must never synthesize a click.
                assert_eq!(
                    ctx.read_response(id.with(("cell", 2_usize))).unwrap().rect,
                    stop
                );
                drop(ui);
                let output = ctx.end_pass();
                let mut glyph = None;
                let mut line = None;
                for shape in &output.shapes {
                    match &shape.shape {
                        egui::Shape::Circle(c) if stop.contains(c.center) => {
                            glyph = Some((c.center.y, c.radius))
                        }
                        egui::Shape::Rect(r) if r.rect.height() == 2. => {
                            assert!(line.replace(r.rect.width()).is_none());
                        }
                        _ => {}
                    }
                }
                output.drop_without_applying_deltas();
                (glyph.unwrap(), line)
            };
            let first = Some(Stance::Defensive);
            let next = Some(Stance::Aggressive);
            let (idle, full) = frame(0, None, first);
            let (_, start) = frame(10, Some(2), next);
            let (down, growing) = frame(52, None, next);
            assert!((down.0 - idle.0 - 2.).abs() < 0.001 && down.1 < idle.1);
            assert!(start.unwrap() < growing.unwrap() && growing.unwrap() < full.unwrap());
            frame(70, Some(2), next);
            assert_eq!(frame(112, None, next).0, down);
            assert_eq!(frame(210, None, next), (idle, full));
            assert_eq!(frame(220, Some(0), None).1, None);
            crate::ui::motion::set_reduced(&ctx, true);
            assert_eq!(frame(230, Some(2), first), (idle, full));
            assert_eq!(frame(272, None, first), (idle, full));
        }
    }

    #[test]
    fn every_building_has_a_place_for_each_of_its_tiles() {
        // A fourth tile would lie over the upgrades beside them.
        for def in &sim::GameData::embedded().building_defs.buildings {
            // Those who work inside can also be let out and called back.
            let inside = !def.trains.is_empty()
                && def
                    .work
                    .is_some_and(|work| work.workers != UnitType::Citizen);
            let bell = def.building_type == BuildingType::TownCenter;
            let tiles = def.trains.len() + if inside || bell { 2 } else { 0 };
            assert!(tiles <= floating::PLACES, "{} has {tiles}", def.name);
        }
    }

    #[test]
    fn the_first_tile_is_in_the_first_buildings_place_on_every_card() {
        let whole = egui::Rect::from_min_size(egui::pos2(300., 500.), vec2(626., 186.));
        let places = Places::of(whole, whole.width());
        // A card that fills only its left part has its tiles as large.
        let part = whole.with_max_x(places.tile(2).right());
        for index in 0..3 {
            let tile = places.tile(index);
            assert_eq!(Places::of(part, whole.width()).tile(index), tile);
            assert!(whole.contains_rect(tile) && tile.width() > 80.);
        }
        assert!(places.queue().top() > places.tile(0).bottom());
        assert!(places.side.left() > places.tile(2).right());
        assert!(whole.contains_rect(places.side) && whole.contains_rect(places.queue()));
        assert!(whole.contains_rect(places.note(3, true)));
        assert!(!places.note(1, true).intersects(places.tile(0)));
    }

    #[test]
    fn bell_tiles_fit_beside_training_and_include_reserved_places() {
        let (mut game, bases) = sim::SimRuntime::start_match(20, 17, &Default::default());
        let me = PlayerId(1);
        let city = bases[0].town_center;
        game.capture_snapshot();
        let (_, idle) = bell_tiles(game.get_snapshot().unwrap(), me, city, 4);
        assert!(idle[0].enabled && !idle[1].enabled);
        game.enqueue_for_next_tick(me, 0, vec![GameCommand::TownBell { city }]);
        game.step();
        let (title, active) = bell_tiles(game.get_snapshot().unwrap(), me, city, 4);
        assert_eq!(title, "0/4 inside · 3 coming");
        assert_eq!(active[0].subtitle, "1 free");
        let train = Tile {
            title: "Citizen".into(),
            ..Default::default()
        };
        for size in [vec2(336., 143.), vec2(560., 200.)] {
            let places = Places::of(egui::Rect::from_min_size(egui::Pos2::ZERO, size), size.x);
            for n in [1, 2] {
                let mut picked = None;
                click_card(
                    size,
                    places.tile(n).center(),
                    egui::PointerButton::Primary,
                    |ui| {
                        let places = Places::of(ui.available_rect_before_wrap(), size.x);
                        if let Some(TileClick::Primary(index)) =
                            floating::tiles(ui, &places, &[&train, &active[0], &active[1]])
                        {
                            picked = Some(index);
                        }
                    },
                );
                assert_eq!(picked, Some(n));
            }
        }
    }

    #[test]
    fn a_unit_is_queued_and_taken_back_even_when_the_queue_is_full() {
        let size = vec2(336., 143.);
        let card = egui::Rect::from_min_size(egui::pos2(0., 0.), size);
        let places = Places::of(card, size.x);
        let click = |queued: usize, button, at| {
            let tile = Tile {
                title: "Citizen".to_owned(),
                badge: Some(queued),
                enabled: queued < PRODUCTION_QUEUE_SIZE,
                ..Default::default()
            };
            let citizen = shared::QueueItem {
                kind: QueueKind::Unit(UnitType::Citizen),
                ticks_remaining: 12,
                total_ticks: 24,
            };
            let queue = vec![citizen; queued];
            let mut result = (None, None);
            click_card(size, at, button, |ui| {
                let places = Places::of(ui.available_rect_before_wrap(), size.x);
                let clicked = floating::tiles(ui, &places, &[&tile]);
                let taken = floating::queue(ui, places.queue(), &queue, |_| String::new());
                if clicked.is_some() || taken.is_some() {
                    result = (clicked, taken);
                }
            });
            result
        };
        use egui::PointerButton::{Primary, Secondary};
        let tile = places.tile(0).center();
        let full = PRODUCTION_QUEUE_SIZE;
        assert!(matches!(
            click(0, Primary, tile),
            (Some(TileClick::Primary(0)), None)
        ));
        assert!(click(full, Primary, tile).0.is_none());
        assert!(matches!(
            click(full, Secondary, tile),
            (Some(TileClick::Secondary(0)), None)
        ));
        // A slot of the queue gives back what is in it, and only that.
        let first = places.queue().left_center() + vec2(4., 0.);
        assert_eq!(click(2, Secondary, first).1, Some(0));
        assert!(click(2, Primary, first).1.is_none());
        assert!(click(0, Secondary, first).1.is_none());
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
    fn orders_have_a_mark_and_stances_say_what_they_do() {
        let orders = order_tiles(None, &Keys::default());
        assert!(orders.iter().all(|tile| tile.mark.is_some()));
        assert!(Stance::ALL
            .iter()
            .all(|&stance| stance_tile(stance, false).mark.is_none()));
    }

    #[test]
    fn a_tile_says_in_brief_what_it_waits_for() {
        for (blocker, brief) in [
            ("Needs the Medieval Age", "Needs the Medieval Age"),
            (
                "Needs Market Days (Commerce research at a library)",
                "Needs Market Days",
            ),
            (
                "At the city limit (2 of 2). Civic research at a library raises it",
                "At the city limit",
            ),
            (
                "You can store only 500 stone: build a smelter",
                "Needs more storage",
            ),
            ("Population cap reached", "Population cap"),
            ("Queue full", "Queue full"),
        ] {
            assert_eq!(in_brief(blocker), brief);
        }
        assert_eq!(needs(&in_brief("6 farms (4 of 6)")), "Needs 6 farms");
        assert_eq!(needs(&in_brief("A barracks")), "Needs a barracks");
    }

    #[test]
    fn a_buttons_words_stay_inside_it() {
        let [stance, chosen] = [false, true].map(|chosen| stance_tile(Stance::Defensive, chosen));
        for size in [
            vec2(310., 60.),
            vec2(166., 44.),
            vec2(346., 48.),
            vec2(82., 36.),
        ] {
            for tile in [&stance, &chosen] {
                let ctx = egui::Context::default();
                let area = egui::Rect::from_min_size(egui::pos2(10., 10.), size);
                let mut words = Vec::new();
                // An area is measured in its first frame and shown in its next.
                for _ in 0..2 {
                    ctx.begin_pass(egui::RawInput::default());
                    egui::Area::new(egui::Id::new("card")).show(&ctx, |ui| {
                        floating::rows(ui, area, std::slice::from_ref(tile), 1);
                    });
                    let output = ctx.end_pass();
                    words = output
                        .shapes
                        .iter()
                        .filter_map(|clipped| match &clipped.shape {
                            egui::Shape::Text(text) => Some(text.visual_bounding_rect()),
                            _ => None,
                        })
                        .collect();
                    output.drop_without_applying_deltas();
                }
                // The smallest has the name alone.
                let least = if size.x < 100. { 1 } else { 2 };
                assert!(words.len() >= least, "{size:?} has only {}", words.len());
                for at in words {
                    assert!(area.expand(1.).contains_rect(at), "{size:?} {at:?}");
                }
            }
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
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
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
