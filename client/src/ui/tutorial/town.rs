//! The town a later part starts from: the steps before it, played at full
//! speed before the match is first shown.
//!
//! It is built by the same commands a player gives, so it is what the steps
//! themselves ask for whatever the data says by then, and the sim knows
//! nothing of it. The attack is left out: the three soldiers stay at home.

use std::collections::BTreeSet;

use shared::{
    check_site, route_tiles, tile_grid_step, BuildingType, CitizenActivity, Deal, EntityId,
    EntityType, GameCommand, Occupant, RallyPoint, ResourceType, TechId, UnitType,
};

use super::facts::Facts;
use super::steps::{Goal, PARTS, STEPS};
use super::Tutorial;
use crate::session::SimSession;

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
        taken = crate::render::occupants(session);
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

/// Build the town `part` starts from, in a match that has only just begun.
/// Returns whether every step before it was done, which a test checks.
pub fn raise(session: &mut SimSession, part: usize) -> bool {
    let first = PARTS[part].steps.start;
    let mut tutorial = Tutorial::hand();
    let looks = LONGEST * session.tick_rate / LOOK_EVERY;
    let mut stands = false;
    for _ in 0..looks {
        if tutorial.step < first {
            let everyone = citizens(session);
            tutorial.watch(session, &everyone);
            if STEPS[tutorial.step].goal == Goal::RivalFalls {
                tutorial.step += 1;
            }
        }
        let Some(facts) = Facts::of(session, &[]) else {
            break;
        };
        if tutorial.step < first {
            for order in orders(STEPS[tutorial.step].goal, &facts, session) {
                session.enqueue(order);
            }
        } else if facts.buildings.len() == facts.finished.len() && facts.training.is_empty() {
            // Nothing half built, and nobody on their way out of a building.
            stands = true;
            break;
        }
        run(session, LOOK_EVERY);
    }
    if !stands {
        bevy::log::warn!("the town for tutorial part {} isn't finished", part + 1);
    }
    // Its orders are nothing the player gave.
    session.feedback = Default::default();
    stands
}
