//! The town a later part starts from: the steps before it, played at full
//! speed before the match begins ([`GameState::Preparing`]), a slice of each
//! frame so that the game keeps answering.
//!
//! It is built by the same commands a player gives, so it is what the steps
//! themselves ask for whatever the data says by then, and the sim knows
//! nothing of it. The attack is left out: the three soldiers stay at home.

use std::collections::BTreeSet;
use std::time::Duration;

use bevy::ecs::system::NonSendMut;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use shared::{
    check_site, route_tiles, tile_grid_step, BuildingType, CitizenActivity, Deal, EntityId,
    EntityType, GameCommand, Occupant, RallyPoint, ResourceType, SkirmishSetup, TechId, UnitType,
};

use super::facts::Facts;
use super::steps::{Goal, PARTS, STEPS};
use super::Tutorial;
use crate::game_state::{GameSetupData, GameState};
use crate::session::{SimSession, DEFAULT_TICK_RATE};

/// Where the town's buildings go, in tiles from its capital: each on the
/// open ground nearest there. The second city goes to [`city_site`].
const PLAN: [(BuildingType, (f32, f32)); 9] = [
    (BuildingType::Farm, (0.0, -7.0)),
    (BuildingType::LumberCamp, (-7.0, -3.0)),
    (BuildingType::Mine, (5.0, 5.0)),
    (BuildingType::Barracks, (7.0, -4.0)),
    (BuildingType::Library, (-7.0, 4.0)),
    (BuildingType::University, (7.0, 1.0)),
    (BuildingType::Market, (0.0, 8.0)),
    (BuildingType::Stable, (11.0, -5.0)),
    (BuildingType::Temple, (-5.0, 9.0)),
];

/// Where its soldiers gather, in tiles from its capital.
const MUSTER: (f32, f32) = (17.0, 17.0);

/// How many citizens lay a building together, and a city.
const CREW: usize = 2;
const CITY_CREW: usize = 4;

/// How much of each frame goes into building it: as much as a replay's jump
/// ahead takes. Nothing moves on the loading note, so shorter slices would
/// only make the wait longer.
const SLICE: Duration = Duration::from_millis(24);

/// Ticks between two looks at the town while it is being built.
const LOOK_EVERY: u32 = 5;

/// The longest a town may take, in seconds of the match's own clock. Far
/// more than it does: only so that a broken plan can't hang the game.
const LONGEST: u32 = 15 * 60;

/// How far from a city its owner may build, at most, in tiles: past any
/// border a city has in the ages the tutorial goes through.
const WIDEST_BORDER: i32 = 30;

/// Every tile a building of the type could be centred on now, whatever it
/// costs and whatever it waits for.
fn open_ground(
    session: &SimSession,
    building: BuildingType,
) -> impl Iterator<Item = (i32, i32)> + '_ {
    let mut towns: Vec<(f32, f32)> = Vec::new();
    let mut taken: Vec<Occupant> = Vec::new();
    if let Some(snapshot) = &session.current {
        towns = snapshot
            .entities
            .iter()
            .filter(|e| e.owner == Some(session.player))
            .filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
            .filter(|e| e.construction.is_none())
            .map(|e| (e.position[0], e.position[2]))
            .collect();
        // What stands far from every city can't be in the way.
        let near = WIDEST_BORDER as f32 * 1.5 + shared::MAX_FOOTPRINT as f32;
        taken = crate::render::occupants(session, session.player, None);
        taken.retain(|o| {
            towns
                .iter()
                .any(|&(x, z)| (o.x - x).abs() <= near && (o.z - z).abs() <= near)
        });
    }
    let tiles: BTreeSet<(i32, i32)> = towns
        .iter()
        .map(|&(x, z)| (x.round() as i32, z.round() as i32))
        .flat_map(|(x, z)| {
            let reach = -WIDEST_BORDER..=WIDEST_BORDER;
            reach
                .clone()
                .flat_map(move |dx| reach.clone().map(move |dz| (x + dx, z + dz)))
        })
        .collect();
    let rules = session
        .info
        .as_ref()
        .and_then(|info| Some((info, info.building_def(building)?)));
    tiles.into_iter().filter(move |&(x, z)| {
        rules.is_some_and(|(info, def)| {
            check_site(
                info.map(),
                info.territory(),
                session.player,
                def,
                tile_grid_step(x),
                tile_grid_step(z),
                &taken,
            )
            .is_ok()
        })
    })
}

/// Whether there is anywhere left for a building of the type.
pub fn has_room(session: &SimSession, building: BuildingType) -> bool {
    open_ground(session, building).next().is_some()
}

/// Where the town center the player began with stands.
pub fn capital(session: &SimSession) -> Option<(f32, f32)> {
    let snapshot = session.current.as_ref()?;
    let id = snapshot
        .players
        .iter()
        .find(|p| p.id == session.player)?
        .capital?;
    let town = snapshot.entities.iter().find(|e| e.id == id)?;
    Some((town.position[0], town.position[2]))
}

/// The best ground for a second city: as far from the first as the border
/// allows, since a caravan is paid by the length of its route.
pub fn city_site(session: &SimSession) -> Option<(i32, i32)> {
    let from = capital(session)?;
    open_ground(session, BuildingType::TownCenter)
        .max_by_key(|&(x, z)| (route_tiles(from, (x as f32, z as f32)), x, z))
}

/// The rare resource nearest the capital of those the player's age knows.
pub fn nearest_rare(session: &SimSession) -> Option<shared::MapRare> {
    let (x, z) = capital(session)?;
    let info = session.info.as_ref()?;
    let snapshot = session.current.as_ref()?;
    let me = snapshot.players.iter().find(|p| p.id == session.player)?;
    let gap = |site: &&shared::MapRare| shared::distance(site.at().0, site.at().1, x, z);
    info.rares()
        .iter()
        .filter(|site| info.rare_revealed(&me.current_age.0, site.rare))
        .min_by(|a, b| gap(a).total_cmp(&gap(b)))
        .copied()
}

/// The open ground for `building` nearest a place given in tiles from the
/// capital.
pub fn ground_near(
    session: &SimSession,
    building: BuildingType,
    (dx, dz): (f32, f32),
) -> Option<(i32, i32)> {
    let (x, z) = capital(session)?;
    let gap = |&(tx, tz): &(i32, i32)| shared::distance(tx as f32, tz as f32, x + dx, z + dz);
    open_ground(session, building).min_by(|a, b| gap(a).total_cmp(&gap(b)))
}

/// The orders `goal` needs now, of a town that is being built: none while
/// what was ordered is still on its way, or for a goal that takes an army.
pub fn orders(goal: Goal, facts: &Facts, session: &SimSession) -> Vec<GameCommand> {
    let Some(snapshot) = session.current.as_ref() else {
        return Vec::new();
    };
    let mine = || {
        snapshot
            .entities
            .iter()
            .filter(|e| e.owner == Some(session.player))
    };
    let standing = |wanted: &dyn Fn(BuildingType) -> bool| {
        mine()
            .filter(|e| e.construction.is_none() && e.assimilating.is_none())
            .find(|e| matches!(e.entity_type, EntityType::Building(kind) if wanted(kind)))
            .map(|e| e.id)
    };
    let build = |building: BuildingType, site: Option<(i32, i32)>, crew: usize| {
        let Some((x, z)) = site else {
            return Vec::new();
        };
        // Those not building something already, the nearest first.
        let mut citizens: Vec<(bool, f32, EntityId)> = mine()
            .filter_map(|e| {
                let citizen = e.citizen.as_ref()?;
                let busy = matches!(
                    citizen.activity,
                    CitizenActivity::ToSite | CitizenActivity::Building
                );
                let gap = shared::distance(e.position[0], e.position[2], x as f32, z as f32);
                Some((busy, gap, e.id))
            })
            .collect();
        citizens.sort_by(|a, b| {
            (a.0.cmp(&b.0))
                .then(a.1.total_cmp(&b.1))
                .then(a.2.cmp(&b.2))
        });
        vec![GameCommand::Build {
            builders: citizens.into_iter().take(crew).map(|(.., id)| id).collect(),
            building_type: building,
            grid_x: tile_grid_step(x),
            grid_z: tile_grid_step(z),
        }]
    };
    let train = |unit: UnitType, count: u32| {
        let trains = |kind: BuildingType| {
            session
                .info
                .as_ref()
                .and_then(|info| info.building_def(kind))
                .is_some_and(|def| def.trains.contains(&unit))
        };
        let missing = count.saturating_sub(facts.units_due(unit));
        standing(&trains)
            .map(|building| GameCommand::QueueUnit {
                building,
                unit_type: unit,
            })
            .into_iter()
            .flat_map(|order| std::iter::repeat_n(order, missing as usize))
            .collect::<Vec<_>>()
    };
    let research = |ids: Vec<String>| {
        standing(&|kind| kind == BuildingType::Library).map_or_else(Vec::new, |building| {
            ids.into_iter()
                .map(|id| GameCommand::ResearchTech {
                    building,
                    tech_id: TechId::new(id),
                })
                .collect()
        })
    };
    match goal {
        Goal::Placed(building) => {
            let place = PLAN.into_iter().find(|(kind, _)| *kind == building);
            let site = place.and_then(|(_, near)| ground_near(session, building, near));
            build(building, site, CREW)
        }
        Goal::Cities(_) => build(BuildingType::TownCenter, city_site(session), CITY_CREW),
        Goal::Citizens(count) => train(UnitType::Citizen, count),
        Goal::Soldiers(count) => train(UnitType::Infantry, count),
        Goal::Army(army) => army
            .iter()
            .flat_map(|(unit, count)| train(*unit, *count))
            .collect(),
        Goal::Research => {
            let tracks = facts.tracks_to_order();
            research(tracks.iter().map(|track| track.id.clone()).collect())
        }
        Goal::Age(_) if facts.tracks_done() < facts.tracks_needed || facts.advancing.is_some() => {
            Vec::new()
        }
        Goal::Age(_) => research(vec![facts.second_age.clone()]),
        Goal::Exploring => {
            let scouts: Vec<EntityId> = mine()
                .filter(|e| e.entity_type == EntityType::Unit(UnitType::Scout))
                .map(|e| e.id)
                .collect();
            if scouts.is_empty() {
                train(UnitType::Scout, 1)
            } else {
                vec![GameCommand::Explore { scouts }]
            }
        }
        Goal::Scholars(count) => train(UnitType::Scholar, count),
        Goal::Gold => standing(&|kind| kind == BuildingType::Market)
            .map(|market| GameCommand::Exchange {
                market,
                resource: ResourceType::Wood,
                deal: Deal::Sell,
            })
            .into_iter()
            .collect(),
        Goal::Rare => {
            let merchants: Vec<EntityId> = mine()
                .filter(|e| e.entity_type == EntityType::Unit(UnitType::Merchant))
                .map(|e| e.id)
                .collect();
            match nearest_rare(session) {
                Some(site) if !merchants.is_empty() => vec![GameCommand::Exploit {
                    merchants,
                    site: site.id,
                }],
                _ => train(UnitType::Merchant, 1),
            }
        }
        Goal::TradeRoad => train(UnitType::Caravan, 1),
        Goal::Rally => {
            let barracks = standing(&|kind| kind == BuildingType::Barracks);
            let place = capital(session).map(|(x, z)| (x + MUSTER.0, z + MUSTER.1));
            barracks
                .zip(place)
                .map(|(building, (x, z))| GameCommand::SetRally {
                    building,
                    rally: Some(RallyPoint::Ground { x, z }),
                })
                .into_iter()
                .collect()
        }
        Goal::SelectCitizens
        | Goal::RivalFalls
        | Goal::March(_)
        | Goal::CapitalTaken
        | Goal::Victory => Vec::new(),
    }
}

/// The player's citizens, as a box round all of them selects them.
pub fn citizens(session: &SimSession) -> Vec<EntityId> {
    let entities = session.current.iter().flat_map(|s| s.entities.iter());
    entities
        .filter(|e| e.owner == Some(session.player))
        .filter(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
        .map(|e| e.id)
        .collect()
}

/// Run the match on by a few ticks at once.
pub fn run(session: &mut SimSession, ticks: u32) {
    let Some(runtime) = session.runtime.as_mut() else {
        return;
    };
    for _ in 0..ticks {
        runtime.step();
    }
    if let Some(snapshot) = runtime.get_snapshot().cloned() {
        session.show(snapshot, true);
    }
}

/// The match a later part starts from, on its way to its town.
pub struct Town {
    seed: u64,
    setup: SkirmishSetup,
    pub(super) session: SimSession,
    /// Goes through the steps before the part, as a player's own does.
    tutorial: Tutorial,
    /// The part's first step.
    first: usize,
    /// How many looks it may still take.
    looks: u32,
}

impl Town {
    /// The town for the part of the tutorial `setup` starts with. Nothing of
    /// it is there yet, not even its match.
    pub fn new(setup: &GameSetupData) -> Self {
        let part = setup.tutorial_part.min(PARTS.len() - 1);
        Self {
            seed: setup.match_seed(),
            setup: setup.skirmish_setup(),
            session: SimSession::default(),
            tutorial: Tutorial::hand(),
            first: PARTS[part].steps.start,
            looks: LONGEST * DEFAULT_TICK_RATE / LOOK_EVERY,
        }
    }

    /// The steps behind it, and how many there are.
    pub fn progress(&self) -> (usize, usize) {
        (self.tutorial.step.min(self.first), self.first)
    }

    /// Build on until `slice` is spent. Returns whether the town is done. It
    /// comes out the same whatever the slices, since one only ever ends
    /// between two looks.
    pub fn build(&mut self, slice: Duration) -> bool {
        let started = Instant::now();
        while self.look() {
            if started.elapsed() >= slice {
                return false;
            }
        }
        true
    }

    /// Look at the town, order what it needs next and run on to the next
    /// look. Returns whether there is more to do.
    fn look(&mut self) -> bool {
        let session = &mut self.session;
        if !session.started {
            session.start_skirmish(DEFAULT_TICK_RATE, self.seed, &self.setup);
            session.prepared = true;
            return true;
        }
        if self.looks == 0 {
            warn!("The town isn't finished after {LONGEST} seconds");
            return false;
        }
        self.looks -= 1;
        if self.tutorial.step < self.first {
            let everyone = citizens(session);
            self.tutorial.watch(session, &everyone);
            if STEPS[self.tutorial.step].goal == Goal::RivalFalls {
                self.tutorial.step += 1;
            }
        }
        let Some(facts) = Facts::of(session, &[]) else {
            return false;
        };
        if self.tutorial.step < self.first {
            for order in orders(STEPS[self.tutorial.step].goal, &facts, session) {
                session.enqueue(order);
            }
        } else if facts.buildings.len() == facts.finished.len() && facts.training.is_empty() {
            // Nothing half built, and nobody on their way out of a building.
            return false;
        }
        run(session, LOOK_EVERY);
        true
    }

    /// The match, for the player to take over.
    pub fn into_match(mut self) -> SimSession {
        // Its orders are nothing the player gave.
        self.session.feedback = Default::default();
        self.session
    }
}

/// The town being built, while the game is in [`GameState::Preparing`].
#[derive(Default)]
pub struct PendingTown(pub(super) Option<Town>);

impl PendingTown {
    /// The match to begin with, if a town was built for it.
    pub fn take(&mut self) -> Option<SimSession> {
        self.0.take().map(Town::into_match)
    }

    /// The steps behind the town, and how many there are.
    pub fn progress(&self) -> (usize, usize) {
        self.0.as_ref().map_or((0, 0), Town::progress)
    }
}

/// Builds the town of a later part before its match begins.
pub struct TownPlugin;

impl Plugin for TownPlugin {
    fn build(&self, app: &mut App) {
        app.insert_non_send(PendingTown::default())
            .add_systems(OnEnter(GameState::Preparing), plan_town)
            .add_systems(Update, build_town.run_if(in_state(GameState::Preparing)))
            // Left halfway: nothing of it is kept.
            .add_systems(OnEnter(GameState::MainMenu), forget_town);
    }
}

fn plan_town(setup: Res<GameSetupData>, mut pending: NonSendMut<PendingTown>) {
    pending.0 = Some(Town::new(&setup));
}

fn forget_town(mut pending: NonSendMut<PendingTown>) {
    pending.0 = None;
}

/// Build on for a slice of this frame, and begin the match once the town
/// stands. Esc goes back to the menu.
fn build_town(
    state: Res<State<GameState>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut pending: NonSendMut<PendingTown>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if keyboard.just_pressed(KeyCode::Escape) {
        next_state.set(GameState::MainMenu);
        return;
    }
    // The first frame is the loading note's, so that it is up before the
    // match is set up, which takes longer than a slice.
    if state.is_changed() {
        return;
    }
    if pending.0.as_mut().is_some_and(|town| town.build(SLICE)) {
        next_state.set(GameState::InGame);
    }
}
