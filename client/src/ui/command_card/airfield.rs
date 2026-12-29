//! An air base's card. The orders for its squadrons have the places of an
//! army's; beside them is each squadron in its berth with what it is about,
//! the next one to train in the first empty berth, and their upgrade. With
//! several bases selected, their squadrons are counted by what they are
//! about instead.
//!
//! What it says is worked out ([`Look::board`]) apart from drawing it. An
//! air base is whatever a snapshot says is one, so a ship has this card too
//! once ships carry aircraft.

use bevy_egui::egui::{Rect, Sense};
use shared::{AirPhase, AirState, COVER_RADIUS, GUARD_RADIUS};

use super::floating::PLACES;
use super::tile::Words;
use super::*;
use crate::input::sorties::{self, Wing};

/// What a press on the card asks for.
pub(super) enum Press {
    Arm(Armed),
    Order(GameCommand),
}

/// What stands in a place beside the orders.
#[derive(Clone, Debug, PartialEq)]
enum Berth {
    /// Squadrons, by this name: to look at.
    Squadrons(String),
    /// One in training at a base, and where it is in that base's queue.
    Training(EntityId, usize),
    /// An empty berth of a base's: train one there.
    Train(EntityId),
    Empty,
    /// Research at a base, by its id.
    Upgrade(EntityId, String),
}

/// Everything the card says.
pub(super) struct Board {
    bases: Vec<EntityId>,
    orders: [Tile; PLACES],
    head: String,
    berths: Vec<(Berth, Tile)>,
    /// Under the orders, and under the berths.
    rules: String,
    fuel: String,
    /// Not enough oil for one flight.
    dry: bool,
}

/// What a squadron is about, in a word or two, and how long for.
pub(in crate::ui) fn doing(air: &AirState, tick_rate: u32) -> (&'static str, String) {
    let seconds = air.ticks_left.div_ceil(tick_rate.max(1));
    match air.phase {
        AirPhase::Ready => ("Ready", String::new()),
        AirPhase::Rearming => ("Rearming", format!("{seconds} s")),
        AirPhase::Raiding => ("On a raid", String::new()),
        // Out there it circles until its fuel is low.
        AirPhase::Covering => ("Covering", format!("{seconds} s left")),
        AirPhase::Intercepting => ("Intercepting", String::new()),
        AirPhase::Returning if air.base.is_some() => ("Flying home", String::new()),
        AirPhase::Returning => ("Nowhere to land", format!("{seconds} s left")),
    }
}

/// What the squadrons of a base are about, in a line: "2 ready · 1 away".
pub(in crate::ui) fn in_a_line(snapshot: &WorldSnapshot, base: EntityId) -> Option<String> {
    let wing = sorties::wings(snapshot, &[base]).pop()?;
    let line = counted(std::slice::from_ref(&wing))
        .into_iter()
        .filter(|(count, ..)| *count > 0)
        .map(|(count, _, what)| format!("{count} {what}"))
        .collect::<Vec<_>>();
    Some(if line.is_empty() {
        "No squadrons".to_owned()
    } else {
        line.join(" · ")
    })
}

/// How many squadrons of `wings` are ready, rearming and in the air.
fn counted(wings: &[Wing]) -> [(usize, &'static str, &'static str); 3] {
    let count = |is: fn(AirPhase) -> bool| {
        let all = wings.iter().flat_map(|wing| &wing.squadrons);
        all.filter(|(air, _)| is(air.phase)).count()
    };
    [
        (count(|p| p == AirPhase::Ready), "Ready", "ready"),
        (count(|p| p == AirPhase::Rearming), "Rearming", "rearming"),
        (count(AirPhase::airborne), "In the air", "away"),
    ]
}

/// What the card is worked out from.
pub(super) struct Look<'a> {
    pub session: &'a SimSession,
    pub snapshot: &'a WorldSnapshot,
    pub player: &'a PlayerSnapshot,
    pub modifiers: &'a sim::Modifiers,
    pub pictures: &'a HashMap<(UnitType, u8), theme::Portrait>,
    /// Of what there is to research, by its id.
    pub research: &'a HashMap<String, theme::Portrait>,
    pub keys: &'a Keys,
}

impl Look<'_> {
    /// The card for `bases`, with `armed` waiting for a click on the map.
    pub(super) fn board(&self, bases: &[EntityId], armed: Option<Armed>) -> Option<Board> {
        let info = self.session.info.as_ref()?;
        let def = info.unit_def_of(Some(self.player.id), UnitType::Squadron)?;
        let flight = def.flight?;
        let wings = sorties::wings(self.snapshot, bases);
        let housed: usize = wings.iter().map(|wing| wing.squadrons.len()).sum();
        let room: u32 = wings.iter().map(|wing| wing.room).sum();
        let flights = self.player.resources.oil / flight.oil.max(1);
        Some(Board {
            bases: bases.to_vec(),
            orders: self.orders(&wings, armed, flight),
            head: format!("Squadrons  {housed} / {room}"),
            berths: match (bases, &wings[..]) {
                ([base], [wing]) => self.berths(*base, wing, def),
                _ => self.tally(bases, &wings, def),
            },
            rules: format!(
                "Right-click an enemy to raid it. At home, squadrons go up by themselves \
                 against a raid within {GUARD_RADIUS:.0} tiles."
            ),
            fuel: match flights {
                0 => format!(
                    "A flight burns {} oil, and you have too little.",
                    flight.oil
                ),
                1 => format!("A flight burns {} oil: enough for one.", flight.oil),
                _ => format!("A flight burns {} oil: enough for {flights}.", flight.oil),
            },
            dry: flights == 0,
        })
    }

    fn orders(&self, wings: &[Wing], armed: Option<Armed>, flight: sim::FlightDef) -> [Tile; 3] {
        let [(ready, ..), _, (away, ..)] = counted(wings);
        let any = wings.iter().any(|wing| !wing.squadrons.is_empty());
        let covering = wings.iter().any(|wing| wing.cover.is_some());
        let waiting = |order: Armed, otherwise: String| {
            if armed == Some(order) {
                "Click the map".to_owned()
            } else {
                otherwise
            }
        };
        let raid = Tile {
            title: "Raid".to_owned(),
            subtitle: waiting(
                Armed::Raid,
                match (any, ready) {
                    (false, _) => "No squadrons".to_owned(),
                    (_, 0) => "None ready".to_owned(),
                    (_, n) => format!("{n} ready"),
                },
            ),
            tooltip: format!(
                "Click a place within {:.0} tiles. Every squadron that is ready bombs the \
                 building, ship or siege engine nearest to it, then comes home to rearm.\n\
                 Shift and a click sends one squadron, and you can pick another place for \
                 the next.\nBombs do little to soldiers, and never take a city.",
                flight.reach
            ),
            enabled: any,
            selected: armed == Some(Armed::Raid),
            hotkey: self.keys.cap(Action::Raid),
            mark: Some(Mark::Raid),
            ..Default::default()
        };
        let cover = Tile {
            title: "Cover".to_owned(),
            subtitle: waiting(
                Armed::Cover,
                match (any, covering) {
                    (false, _) => "No squadrons".to_owned(),
                    (_, true) => "On guard".to_owned(),
                    _ => "Guard a place".to_owned(),
                },
            ),
            tooltip: format!(
                "Click a place within {:.0} tiles. Squadrons circle it, {} seconds at a time, \
                 and fight enemy aircraft that come within {COVER_RADIUS:.0} tiles. They keep \
                 at it, and keep burning oil, until you call them home.",
                flight.reach, flight.cover_seconds
            ),
            enabled: any,
            selected: armed == Some(Armed::Cover),
            hotkey: self.keys.cap(Action::Cover),
            mark: Some(Mark::Cover),
            ..Default::default()
        };
        let home = Tile {
            title: "Call home".to_owned(),
            subtitle: match (away, covering) {
                (0, false) => "All at home".to_owned(),
                (0, true) => "End the cover".to_owned(),
                (n, _) => format!("{n} in the air"),
            },
            tooltip: "Every squadron in the air turns back, with any bombs it still has, and \
                      none goes out to cover a place again."
                .to_owned(),
            enabled: away > 0 || covering,
            hotkey: self.keys.cap(Action::Stop),
            mark: Some(Mark::Home),
            ..Default::default()
        };
        [raid, cover, home]
    }

    /// One base's berths: its squadrons, those in training, one to train and
    /// the rest empty. Then its research.
    fn berths(&self, base: EntityId, wing: &Wing, def: &sim::UnitDef) -> Vec<(Berth, Tile)> {
        let entity = self.snapshot.entities.iter().find(|e| e.id == base);
        let queue = entity
            .and_then(|e| e.production_queue.as_ref())
            .map_or(&[][..], |queue| &queue.items);
        let mut berths: Vec<_> = wing
            .squadrons
            .iter()
            .map(|(air, health)| {
                (
                    Berth::Squadrons(def.name.clone()),
                    self.squadron(air, *health),
                )
            })
            .collect();
        for (at, item) in queue.iter().enumerate() {
            if item.kind == QueueKind::Unit(UnitType::Squadron) {
                berths.push((Berth::Training(base, at), self.training(at, item)));
            }
        }
        if (berths.len() as u32) < wing.room {
            berths.push((Berth::Train(base), self.train(def, queue.len())));
        }
        while (berths.len() as u32) < wing.room {
            let title = "Empty".to_owned();
            let tile = Tile {
                title,
                ..Default::default()
            };
            berths.push((Berth::Empty, tile));
        }
        let researches = entity.and_then(|e| match e.entity_type {
            EntityType::Building(kind) => {
                let def = self.session.info.as_ref()?.building_def(kind)?;
                def.researches.then_some(kind)
            }
            _ => None,
        });
        if let Some(kind) = researches {
            let full = research_full(self.snapshot, self.player.id, kind, PRODUCTION_QUEUE_SIZE);
            let lines = research::lines(
                self.session,
                self.snapshot,
                self.player,
                self.modifiers.research_discount(),
                kind,
                full,
                self.research,
            );
            berths.extend(lines.into_iter().flat_map(|line| line.steps).map(|step| {
                let subtitle = match &step.tile.blocker {
                    Some(blocker) => in_brief(blocker),
                    None => step.tile.subtitle.clone(),
                };
                let tile = Tile {
                    subtitle,
                    ..step.tile
                };
                (Berth::Upgrade(base, step.id), tile)
            }));
        }
        berths
    }

    /// Several bases': how many are about what, and one to train at the
    /// first with a berth free.
    fn tally(&self, bases: &[EntityId], wings: &[Wing], def: &sim::UnitDef) -> Vec<(Berth, Tile)> {
        let mut berths: Vec<_> = counted(wings)
            .into_iter()
            .map(|(count, title, what)| {
                let tile = Tile {
                    title: title.to_owned(),
                    tooltip: format!("{count} {what}, of all these bases' squadrons."),
                    enabled: title == "Ready" && count > 0,
                    badge: Some(count),
                    icon: self.picture(),
                    ..Default::default()
                };
                (Berth::Squadrons(def.name.clone()), tile)
            })
            .collect();
        let queue = |base: EntityId| {
            let entity = self.snapshot.entities.iter().find(|e| e.id == base);
            entity.and_then(|e| e.production_queue.as_ref())
        };
        let free = bases.iter().zip(wings).find_map(|(&base, wing)| {
            let queued = queue(base).map_or(0, |queue| {
                let squadrons = queue.items.iter();
                squadrons
                    .filter(|item| item.kind == QueueKind::Unit(UnitType::Squadron))
                    .count()
            });
            let taken = (wing.squadrons.len() + queued) as u32;
            (taken < wing.room).then_some(base)
        });
        if let Some(base) = free {
            let waiting = queue(base).map_or(0, |queue| queue.items.len());
            berths.push((Berth::Train(base), self.train(def, waiting)));
        }
        berths
    }

    fn picture(&self) -> Option<theme::Portrait> {
        let info = self.session.info.as_ref()?;
        let tier = info.tier_of(Some(self.player.id), UnitType::Squadron);
        self.pictures.get(&(UnitType::Squadron, tier)).copied()
    }

    /// A squadron in its berth: bright while it is ready to go.
    fn squadron(&self, air: &AirState, health: f32) -> Tile {
        let (title, left) = doing(air, self.session.tick_rate);
        let mut about = vec![if left.is_empty() {
            title.to_owned()
        } else {
            format!("{title}  ·  {left}")
        }];
        if health < 1.0 {
            about.push(format!("Health {:.0}%, mended at its base", health * 100.0));
        }
        if air.laden {
            about.push("Carrying bombs".to_owned());
        }
        let seconds = self
            .session
            .info
            .as_ref()
            .and_then(|info| {
                info.unit_def_of(Some(self.player.id), UnitType::Squadron)?
                    .flight
            })
            .map_or(1, |flight| flight.rearm_seconds);
        let whole = (seconds * self.session.tick_rate.max(1)).max(1);
        Tile {
            title: title.to_owned(),
            subtitle: if left.is_empty() && health < 1.0 {
                format!("{:.0}% health", health * 100.0)
            } else {
                left
            },
            tooltip: about.join("\n"),
            enabled: air.phase == AirPhase::Ready,
            progress: (air.phase == AirPhase::Rearming)
                .then(|| 1.0 - air.ticks_left as f32 / whole as f32),
            icon: self.picture(),
            ..Default::default()
        }
    }

    fn training(&self, at: usize, item: &shared::QueueItem) -> Tile {
        let done = 1.0 - item.ticks_remaining as f32 / item.total_ticks.max(1) as f32;
        Tile {
            title: if at == 0 { "Training" } else { "Queued" }.to_owned(),
            subtitle: if at == 0 {
                format!("{:.0}%", done * 100.0)
            } else {
                String::new()
            },
            progress: (at == 0).then_some(done),
            icon: self.picture(),
            ..Default::default()
        }
    }

    /// One more, for the first empty berth.
    fn train(&self, def: &sim::UnitDef, queued: usize) -> Tile {
        let player = self.player;
        let cost = def.cost_for(player.ordered(UnitType::Squadron));
        let coming = queued_population(self.snapshot, self.session, player.id);
        let room = player.population + coming + def.population <= player.population_cap;
        let blocker = train_blocker(queued, None, room);
        let short = cost::shortfall(&cost, &player.resources);
        Tile {
            title: def.name.clone(),
            subtitle: blocker.as_deref().map(in_brief).unwrap_or_default(),
            tooltip: "Raids buildings, ships and siege engines, and fights other aircraft. It \
                      lives here, and takes its orders from here."
                .to_owned(),
            recruit: Some(UnitStats::new(def, self.modifiers)),
            time: training_time(def, self.modifiers, self.session.tick_rate),
            price: Some(cost),
            short,
            enabled: blocker.is_none() && short == ResourceBundle::ZERO,
            blocker,
            hotkey: self.keys.cap(Action::Train(UnitType::Squadron)),
            icon: self.picture(),
            ..Default::default()
        }
    }
}

impl Berth {
    /// What a click asks for, on a tile that may be used, and what a right
    /// click does.
    fn press(&self, secondary: bool) -> Option<GameCommand> {
        match self {
            Berth::Train(building) if !secondary => Some(GameCommand::QueueUnit {
                building: *building,
                unit_type: UnitType::Squadron,
            }),
            Berth::Upgrade(building, id) if !secondary => Some(GameCommand::ResearchTech {
                building: *building,
                tech_id: TechId::new(id.clone()),
            }),
            Berth::Training(building, queue_index) if secondary => {
                Some(GameCommand::CancelProduction {
                    building: *building,
                    queue_index: *queue_index,
                })
            }
            _ => None,
        }
    }

    fn explain(&self, ui: &mut egui::Ui, tile: &Tile) {
        match self {
            Berth::Squadrons(name) => {
                tooltip::heading_with_picture(ui, name, None, tile.icon);
                tooltip::line(ui, &tile.tooltip, palette::PARCHMENT);
            }
            Berth::Training(..) => {
                tooltip::heading(ui, &tile.title, None);
                let undo = "Right-click to cancel it for a full refund.";
                tooltip::line(ui, undo, palette::GOLD_BRIGHT);
            }
            Berth::Empty => {
                let what = "Room for another squadron, once the one before it is ordered.";
                tooltip::line(ui, what, palette::PARCHMENT);
            }
            Berth::Train(_) | Berth::Upgrade(..) => icon_tooltip(ui, tile),
        }
    }
}

/// Where the berths go, `count` of them: tiles as large as the orders' if
/// they fit side by side.
fn berth(places: &Places, count: usize, index: usize) -> Rect {
    let tile = places.tile(0).size();
    let side = places.side;
    let width = ((side.width() + floating::TILE_GAP) / count.max(1) as f32 - floating::TILE_GAP)
        .min(tile.x);
    let at = vec2(index as f32 * (width + floating::TILE_GAP), 0.0);
    Rect::from_min_size(side.min + at, vec2(width, tile.y.min(side.height())))
}

/// Draw the card. `train` is a press of the key that trains a squadron.
pub(super) fn show(ui: &mut egui::Ui, menu: f32, board: &Board, train: bool) -> Option<Press> {
    let places = Places::of(ui.available_rect_before_wrap(), menu);
    heading_at(ui, places.head, "Orders");
    heading_at(ui, places.side_head, &board.head);
    let mut press = match floating::tiles(ui, &places, &board.orders.each_ref()) {
        Some(TileClick::Primary(0)) => Some(Press::Arm(Armed::Raid)),
        Some(TileClick::Primary(1)) => Some(Press::Arm(Armed::Cover)),
        Some(TileClick::Primary(_)) => Some(Press::Order(GameCommand::Stop {
            entities: board.bases.clone(),
        })),
        _ => None,
    };
    let note = places.note(PLACES, false);
    floating::words(ui, note, &board.rules, 12.0, palette::PARCHMENT_DIM);

    let count = board.berths.len();
    let tiles: Vec<&Tile> = board.berths.iter().map(|(_, tile)| tile).collect();
    let size = berth(&places, count, 0).size();
    let words = Words::plan(ui.painter(), &tiles, size, false);
    for (index, (what, tile)) in board.berths.iter().enumerate() {
        let rect = berth(&places, count, index);
        let response = ui.interact(rect, ui.id().with(("berth", index)), Sense::click());
        let usable = tile.enabled && what.press(false).is_some();
        words.paint_tile(ui, index, rect, tile, usable && response.hovered(), None);
        let clicked = response.clicked() && usable;
        let keyed = train && usable && matches!(what, Berth::Train(_));
        if let Some(order) = (clicked || keyed)
            .then(|| what.press(false))
            .or_else(|| response.secondary_clicked().then(|| what.press(true)))
            .flatten()
        {
            press = Some(Press::Order(order));
        }
        let response = response.on_hover_ui(|ui| what.explain(ui, tile));
        if usable {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    let under = places.side.with_min_y(places.side.top() + size.y + 6.0);
    let ink = if board.dry {
        palette::DANGER
    } else {
        palette::PARCHMENT_DIM
    };
    floating::words(ui, under, &board.fuel, 12.0, ink);
    press
}

#[cfg(test)]
mod tests {
    use super::super::tests::click_card;
    use super::*;
    use crate::dev_capture::scene_player;
    use crate::input::sorties::tests::{airfield, squadron};

    /// A match with an airfield (id 1) that has these squadrons, and this
    /// much of everything.
    fn session(phases: &[AirPhase], age: &str, each: u32) -> SimSession {
        let setup = shared::SkirmishSetup {
            map: shared::MapKind::Open,
            ..Default::default()
        };
        let mut session = SimSession::default();
        session.info = Some(crate::session::MatchInfo::new(
            1,
            &setup,
            Default::default(),
        ));
        session.tick_rate = 20;
        let mut world = WorldSnapshot::new(10);
        let mut player = scene_player(PlayerId(1), age);
        player.resources = ResourceBundle::splat(each);
        player.population_cap = 100;
        world.players = vec![player];
        let mut base = airfield(1, 0.);
        base.production_queue = Some(Default::default());
        world.entities.push(base);
        for (i, &phase) in phases.iter().enumerate() {
            world.entities.push(squadron(10 + i as u64, 1, phase));
        }
        session.current = Some(world);
        session
    }

    fn board(session: &SimSession, bases: &[u64], armed: Option<Armed>) -> Board {
        let snapshot = session.current.as_ref().unwrap();
        let bases: Vec<EntityId> = bases.iter().copied().map(EntityId).collect();
        Look {
            session,
            snapshot,
            player: &snapshot.players[0],
            modifiers: &sim::Modifiers::default(),
            pictures: &HashMap::new(),
            research: &HashMap::new(),
            keys: &Keys::default(),
        }
        .board(&bases, armed)
        .expect("a board")
    }

    fn titles(board: &Board) -> Vec<&str> {
        board.berths.iter().map(|(_, t)| t.title.as_str()).collect()
    }

    fn queue(session: &mut SimSession, kinds: &[QueueKind]) {
        let world = session.current.as_mut().unwrap();
        world.entities[0].production_queue.as_mut().unwrap().items = kinds
            .iter()
            .map(|kind| shared::QueueItem {
                kind: kind.clone(),
                ticks_remaining: 180,
                total_ticks: 240,
            })
            .collect();
    }

    #[test]
    fn each_berth_shows_its_squadron_and_the_next_to_train() {
        use AirPhase::*;
        let mut session = session(&[Ready, Rearming], "industrial_age", 500);
        let world = session.current.as_mut().unwrap();
        world.entities[2].air.as_mut().unwrap().ticks_left = 300;
        world.entities[2].health = Some((75, 150));
        let shown = board(&session, &[1], None);
        assert_eq!(shown.head, "Squadrons  2 / 3");
        assert_eq!(
            titles(&shown),
            ["Ready", "Rearming", "Biplane Squadron", "Fighter-Bombers"]
        );
        // The ready one is lit, and the other counts down.
        let tile = |i: usize| &shown.berths[i].1;
        assert!(tile(0).enabled && !tile(1).enabled);
        assert_eq!(
            (tile(1).subtitle.as_str(), tile(1).progress),
            ("15 s", Some(0.5))
        );
        assert!(tile(1).tooltip.contains("Health 50%"));
        assert!(tile(2).enabled && tile(2).hotkey.as_deref() == Some("Q"));
        // The upgrade says what it waits for.
        assert_eq!(tile(3).subtitle, "Needs the Modern Age");
        // Nothing yet: one to train, and two empty.
        let none = self::session(&[], "industrial_age", 500);
        let none = board(&none, &[1], None);
        assert_eq!(titles(&none)[..3], ["Biplane Squadron", "Empty", "Empty"]);
        assert!(none.orders.iter().all(|tile| !tile.enabled));
    }

    #[test]
    fn a_full_base_trains_no_more_and_a_queued_one_can_be_taken_back() {
        use AirPhase::*;
        let mut session = session(&[Ready, Raiding], "modern_age", 900);
        let squadron = QueueKind::Unit(UnitType::Squadron);
        queue(
            &mut session,
            &[QueueKind::Research("squadron_2".into()), squadron],
        );
        let shown = board(&session, &[1], None);
        assert_eq!(
            titles(&shown),
            ["Ready", "On a raid", "Queued", "Fighter-Bombers"]
        );
        let (berth, _) = &shown.berths[2];
        assert_eq!(*berth, Berth::Training(EntityId(1), 1));
        assert!(berth.press(false).is_none());
        assert!(matches!(
            berth.press(true),
            Some(GameCommand::CancelProduction { queue_index: 1, .. })
        ));
        // The research under way shows how far it is.
        assert_eq!(shown.berths[3].1.progress, Some(0.25));
    }

    #[test]
    fn the_orders_say_who_can_go_and_wait_for_the_map() {
        use AirPhase::*;
        let mut session = session(&[Ready, Ready, Covering], "industrial_age", 25);
        let shown = board(&session, &[1], None);
        let said = |b: &Board| b.orders.each_ref().map(|t| t.subtitle.clone());
        assert_eq!(said(&shown), ["2 ready", "Guard a place", "1 in the air"]);
        assert_eq!(
            shown.orders.each_ref().map(|t| t.hotkey.as_deref()),
            [Some("R"), Some("C"), Some("S")]
        );
        assert!(shown.orders.iter().all(|t| t.enabled && !t.selected));
        assert!(shown.fuel.ends_with("enough for 2."), "{}", shown.fuel);
        let armed = board(&session, &[1], Some(Armed::Raid));
        assert!(armed.orders[0].selected && armed.orders[0].subtitle == "Click the map");
        // All at home and nothing to cover: nobody to call.
        let world = session.current.as_mut().unwrap();
        world.entities[3].air.as_mut().unwrap().phase = Rearming;
        world.players[0].resources.oil = 9;
        let home = board(&session, &[1], None);
        assert!(!home.orders[2].enabled && home.dry);
        // A place still to be covered is something to call off.
        let world = session.current.as_mut().unwrap();
        world.entities[0].air_base.as_mut().unwrap().cover = Some([4., 4.]);
        let covering = board(&session, &[1], None);
        assert_eq!(said(&covering)[1..], ["On guard", "End the cover"]);
        assert!(covering.orders[2].enabled);
    }

    #[test]
    fn several_bases_count_their_squadrons_and_train_where_there_is_room() {
        use AirPhase::*;
        let mut session = session(&[Ready, Ready, Raiding], "industrial_age", 500);
        let world = session.current.as_mut().unwrap();
        let mut second = airfield(2, 40.);
        second.production_queue = Some(Default::default());
        world.entities.insert(1, second);
        let shown = board(&session, &[1, 2], None);
        assert_eq!(shown.head, "Squadrons  3 / 6");
        assert_eq!(
            titles(&shown),
            ["Ready", "Rearming", "In the air", "Biplane Squadron"]
        );
        let counts: Vec<_> = shown.berths.iter().map(|(_, t)| t.badge).collect();
        assert_eq!(counts, [Some(2), Some(0), Some(1), None]);
        assert_eq!(shown.berths[3].0, Berth::Train(EntityId(2)));
        assert_eq!(
            in_a_line(session.current.as_ref().unwrap(), EntityId(1)).as_deref(),
            Some("2 ready · 1 away")
        );
    }

    #[test]
    fn every_part_of_the_card_can_be_pressed_in_any_window() {
        let session = session(&[AirPhase::Ready, AirPhase::Covering], "modern_age", 900);
        let shown = board(&session, &[1], None);
        for size in [vec2(626., 186.), vec2(420., 143.), vec2(200., 150.)] {
            let card = Rect::from_min_size(egui::pos2(0., 0.), size);
            let places = Places::of(card, size.x);
            let press = |at: egui::Pos2, train: bool| {
                let mut press = None;
                click_card(size, at, egui::PointerButton::Primary, |ui| {
                    if let Some(got) = show(ui, size.x, &shown, train) {
                        press = Some(got);
                    }
                });
                press
            };
            assert!(matches!(
                press(places.tile(0).center(), false),
                Some(Press::Arm(Armed::Raid))
            ));
            assert!(matches!(
                press(places.tile(1).center(), false),
                Some(Press::Arm(Armed::Cover))
            ));
            assert!(matches!(
                press(places.tile(2).center(), false),
                Some(Press::Order(GameCommand::Stop { .. }))
            ));
            let at = |index| berth(&places, shown.berths.len(), index);
            for index in 0..shown.berths.len() {
                assert!(card.contains_rect(at(index)), "{index} in {size:?}");
                assert!(!at(index).intersects(places.tile(2)), "{index} in {size:?}");
            }
            // A squadron is only to look at.
            assert!(press(at(0).center(), false).is_none());
            assert!(matches!(
                press(at(2).center(), false),
                Some(Press::Order(GameCommand::QueueUnit { .. }))
            ));
            assert!(matches!(
                press(at(3).center(), false),
                Some(Press::Order(GameCommand::ResearchTech { .. }))
            ));
            // The key trains one too, wherever the pointer is.
            assert!(matches!(
                press(at(0).center(), true),
                Some(Press::Order(GameCommand::QueueUnit { .. }))
            ));
        }
    }
}
