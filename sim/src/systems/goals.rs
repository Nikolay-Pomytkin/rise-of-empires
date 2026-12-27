//! Goals (`shared::goals`, `assets/data/goals.roe`): once a second, every
//! player still in the match who now has everything a goal asks is paid its
//! reward, once. A race is closed once anyone has reached it; everyone who
//! reaches it in the same check shares it.

use bevy_ecs::prelude::*;
use shared::{GoalDef, Holdings, PlayerId, ResourceType, UnitType, GOAL_CHECK_SECONDS};

use crate::components::*;
use crate::data::{GameData, PlayerModifiers};
use crate::systems::production::spawn_unit;
use crate::systems::TerritoryMap;
use crate::world::{EntityIdGenerator, Goals, SimWorld, WorldMap};

/// How far round the spot in front of a town center a goal's units look
/// for land to step out on.
const SPAWN_SEARCH_RINGS: i32 = 6;

#[allow(clippy::too_many_arguments)]
pub fn goals_system(
    mut commands: Commands,
    tick: Res<crate::tick::TickScheduler>,
    config: Res<crate::tick::TickConfig>,
    goals: Res<Goals>,
    game_data: Res<GameData>,
    modifiers: Res<PlayerModifiers>,
    territory: Res<TerritoryMap>,
    map: Res<WorldMap>,
    mut sim_world: ResMut<SimWorld>,
    mut id_gen: ResMut<EntityIdGenerator>,
    buildings: Query<(
        &SimEntity,
        &Owner,
        &Building,
        &SimPosition,
        Has<UnderConstruction>,
        Has<Assimilating>,
    )>,
    units: Query<(&Unit, &Owner)>,
) {
    let every = u64::from(GOAL_CHECK_SECONDS * config.tick_rate.max(1));
    if !goals.0 || game_data.goals.is_empty() || tick.tick() == 0 || tick.tick() % every != 0 {
        return;
    }
    let standing = || {
        buildings
            .iter()
            .filter(|(.., site, settling)| !site && !settling)
            .map(|(_, owner, b, at, ..)| (b.building_type, owner.player_id, at.x, at.z))
    };
    let all_units = || {
        units
            .iter()
            .map(|(unit, owner)| (unit.unit_type, owner.player_id))
    };
    let reached = reached(
        &game_data.goals,
        sim_world.players.values().map(|state| {
            let holdings = Holdings::of(state.id, &territory.0, standing(), all_units())
                .standing(state.standing());
            (state.id, state.playing(), state.goals.as_slice(), holdings)
        }),
    );

    for (player, goal) in reached {
        let Some(def) = game_data.goal(&goal) else {
            continue;
        };
        let Some(state) = sim_world.get_player_mut(player) else {
            continue;
        };
        state.goals.push(goal.clone());
        // In full, past what their stores hold.
        for resource in ResourceType::ALL {
            let amount = def.reward.resources.get(resource);
            state.resources.set(
                resource,
                state.resources.get(resource).saturating_add(amount),
            );
        }
        let capital = state.capital;
        let Some((x, z)) = step_out_at(player, capital, &buildings, &map) else {
            continue;
        };
        for &(unit, count) in &def.reward.units {
            grant_units(
                &mut commands,
                &mut sim_world,
                &mut id_gen,
                &game_data,
                &modifiers,
                player,
                unit,
                std::iter::repeat_n((x, z), count as usize),
                |_| {},
            );
        }
    }
}

/// Starting armies and goal rewards use the same unit as a new recruit.
/// A raid needs the new IDs to give orders. A goal has no orders to give.
#[allow(clippy::too_many_arguments)]
pub(crate) fn grant_units(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    id_gen: &mut EntityIdGenerator,
    game_data: &GameData,
    modifiers: &PlayerModifiers,
    player: PlayerId,
    unit: UnitType,
    positions: impl IntoIterator<Item = (f32, f32)>,
    mut on_spawn: impl FnMut(shared::EntityId),
) {
    let tier = modifiers.get(player).tier(unit);
    let Some(def) = game_data.unit_defs.for_player(player, unit, tier) else {
        return;
    };
    for (x, z) in positions {
        on_spawn(spawn_unit(commands, sim_world, id_gen, def, player, x, z));
    }
}

/// Where a goal's units step out for `player`: in front of their capital
/// while it is still theirs and standing, else their town center with the
/// lowest id; `None` with none.
fn step_out_at(
    player: PlayerId,
    capital: Option<shared::EntityId>,
    buildings: &Query<(
        &SimEntity,
        &Owner,
        &Building,
        &SimPosition,
        Has<UnderConstruction>,
        Has<Assimilating>,
    )>,
    map: &WorldMap,
) -> Option<(f32, f32)> {
    let towns = buildings.iter().filter(|(_, owner, b, _, site, _)| {
        owner.player_id == player && b.building_type == shared::BuildingType::TownCenter && !site
    });
    let (_, _, building, at, ..) =
        towns.min_by_key(|(entity, ..)| (Some(entity.id) != capital, entity.id))?;
    let front = SpawnPoint::in_front(building.footprint);
    map.0.nearest_land(
        at.x + front.offset_x,
        at.z + front.offset_z,
        SPAWN_SEARCH_RINGS,
    )
}

/// The goals each player reaches in this check, in player then data order:
/// every goal a player still in the match now meets and hasn't reached, but
/// a race someone reached in an earlier check. `players` gives each one's
/// id, whether they are still playing, the goals they have reached and
/// their holdings.
pub fn reached<'a>(
    goals: &[GoalDef],
    players: impl Iterator<Item = (PlayerId, bool, &'a [String], Holdings)>,
) -> Vec<(PlayerId, String)> {
    let players: Vec<_> = players.collect();
    let closed = |goal: &GoalDef| {
        goal.race
            && players
                .iter()
                .any(|(_, _, done, _)| done.iter().any(|id| *id == goal.id))
    };
    let mut reached = Vec::new();
    for (player, playing, done, holdings) in &players {
        if !playing {
            continue;
        }
        for goal in goals {
            if done.iter().any(|id| *id == goal.id) || closed(goal) || !goal.met(holdings) {
                continue;
            }
            reached.push((*player, goal.id.clone()));
        }
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{Requirement, ResourceBundle, Reward, Standing};

    fn goal(id: &str, population: u32, race: bool) -> GoalDef {
        GoalDef {
            id: id.to_owned(),
            name: id.to_owned(),
            requires: vec![Requirement::Population { count: population }],
            reward: Reward {
                resources: ResourceBundle {
                    gold: 100,
                    ..ResourceBundle::ZERO
                },
                units: Vec::new(),
            },
            race,
        }
    }

    fn of(population: u32) -> Holdings {
        Holdings::default().standing(Standing {
            population,
            trade_roads: 0,
            rares: 0,
        })
    }

    #[test]
    fn a_goal_is_reached_once_by_everyone_who_meets_it() {
        let goals = [goal("big", 40, false)];
        let none: Vec<String> = Vec::new();
        let done = vec!["big".to_owned()];
        let players = vec![
            (PlayerId(1), true, none.as_slice(), of(40)),
            (PlayerId(2), true, none.as_slice(), of(39)),
            (PlayerId(3), true, done.as_slice(), of(50)),
            (PlayerId(4), false, none.as_slice(), of(50)),
        ];
        assert_eq!(
            reached(&goals, players.into_iter()),
            vec![(PlayerId(1), "big".to_owned())]
        );
    }

    #[test]
    fn a_race_is_shared_in_the_check_it_is_won_and_closed_after() {
        let goals = [goal("first", 40, true)];
        let none: Vec<String> = Vec::new();
        let both = vec![
            (PlayerId(1), true, none.as_slice(), of(40)),
            (PlayerId(2), true, none.as_slice(), of(45)),
        ];
        assert_eq!(
            reached(&goals, both.into_iter()),
            vec![
                (PlayerId(1), "first".to_owned()),
                (PlayerId(2), "first".to_owned())
            ]
        );
        let won = vec!["first".to_owned()];
        let later = vec![
            (PlayerId(1), true, won.as_slice(), of(40)),
            (PlayerId(2), true, none.as_slice(), of(45)),
        ];
        assert!(reached(&goals, later.into_iter()).is_empty());
    }
}
