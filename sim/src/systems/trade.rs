//! Trade: caravans carrying goods between their owner's cities, for gold.
//!
//! A caravan ([`Trader`]) walks between two of its owner's finished trade
//! posts (`trade_post` in buildings.roe: a market or a town center; a
//! captured one once it has assimilated) that stand in different cities, and is paid [`shared::paid_per_trip`] at each,
//! through `PlayerState::gather`, so storage caps it. [`trade_system`] runs
//! right after `work_system`, every caravan in id order:
//!
//! - a new caravan waiting at the market that trained it sets out for its
//!   owner's farthest trade post in another city, once there is one;
//! - an end of a route that is lost (gone, taken, unfinished, no longer in
//!   a city of its owner's, or across water it can't cross), or both ends in
//!   one city, is replaced by the trade post nearest the other end in
//!   another city; with none, the caravan stops trading;
//! - one that arrives is paid and turns for the other end (paid at each end
//!   in turn: never twice running at one post, so re-sending a caravan to
//!   where it was just paid pays nothing); one that stopped short (it
//!   couldn't get there) gives up;
//! - an arrival that is paid for (a trip, not a return to where it was last
//!   paid) opens a trade road between the two posts the first time
//!   (`PlayerState::trade_roads`), which `road_system` lays from the next
//!   tick and the caravans then walk, as roads are quicker; one whose post
//!   is gone is forgotten;
//! - and what each trading caravan brings in a minute is added to its
//!   owner's income, which `work_system` has just counted.
//!
//! Caravans cross water like other land units, each rowing a little boat,
//! once their owner has a finished dockyard (`sailing_system`). Without one
//! a caravan trades only with cities on the land it stands on ([`reaches`]).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{
    gold_per_minute, paid_per_trip, route_tiles, BuildingType, Domain, EntityId, LandRegions,
    PlayerId, ResourceBundle, Territory, TRADE_REACH,
};

use crate::components::*;
use crate::data::{GameData, PlayerModifiers};
use crate::systems::{build_spot, TerritoryMap};
use crate::world::SimWorld;
use crate::WorldMap;

/// Each settled city supports one caravan anywhere in its owner's empire.
/// Count idle caravans too, even when they have no route yet.
#[derive(bevy_ecs::system::SystemParam)]
pub struct CaravanRoom<'w, 's> {
    cities: Query<
        'w,
        's,
        &'static Owner,
        (
            With<TownCenter>,
            Without<UnderConstruction>,
            Without<Assimilating>,
        ),
    >,
    caravans: Query<'w, 's, (&'static SimEntity, &'static Owner), With<Trader>>,
}

impl CaravanRoom<'_, '_> {
    /// Places left before accounting for orders in the markets' queues.
    pub(super) fn available(&self, world: &SimWorld, player: PlayerId) -> usize {
        let cities = self.cities.iter().filter(|o| o.player_id == player).count();
        // A Delete earlier this tick unregisters immediately. The deferred
        // despawn won't remove the unit from the query until commands flush.
        let live = self
            .caravans
            .iter()
            .filter(|(unit, o)| o.player_id == player && world.get_bevy_entity(unit.id).is_some())
            .count();
        cities.saturating_sub(live)
    }
}

/// A finished trade post in a city of its owner's, as trade sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Post {
    pub id: EntityId,
    pub owner: PlayerId,
    pub x: f32,
    pub z: f32,
    pub footprint: u32,
    /// The town center whose city it stands in.
    pub city: u64,
}

impl Post {
    pub fn at(&self) -> (f32, f32) {
        (self.x, self.z)
    }

    /// How far `at` is from the edge of its square footprint, in tiles.
    fn edge_distance(&self, at: (f32, f32)) -> f32 {
        let half = self.footprint as f32 / 2.0;
        let dx = ((at.0 - self.x).abs() - half).max(0.0);
        let dz = ((at.1 - self.z).abs() - half).max(0.0);
        (dx * dx + dz * dz).sqrt()
    }

    /// Where a caravan at `from` makes for to reach it: the nearest point
    /// of the building (pathfinding moves it to the nearest free spot
    /// beside it).
    pub fn approach(&self, from: (f32, f32)) -> (f32, f32) {
        build_spot(self.at(), self.footprint, from)
    }
}

/// A move order to `(x, z)`.
fn toward((x, z): (f32, f32)) -> MoveTarget {
    MoveTarget::new(x, z)
}

/// Every finished trade post among `buildings` (id, owner, position, type)
/// that stands in a city of its owner's, in id order.
pub(crate) fn trade_posts(
    game_data: &GameData,
    territory: &Territory,
    buildings: impl Iterator<Item = (EntityId, PlayerId, (f32, f32), BuildingType)>,
) -> Vec<Post> {
    let mut posts: Vec<Post> = buildings
        .filter_map(|(id, owner, (x, z), building_type)| {
            let def = game_data.building_defs.for_type(building_type)?;
            if !def.trade_post {
                return None;
            }
            let city = territory.city_at(owner, x, z)?.id;
            Some(Post {
                id,
                owner,
                x,
                z,
                footprint: def.footprint,
                city,
            })
        })
        .collect();
    posts.sort_by_key(|post| post.id);
    posts
}

/// Whether a caravan at `at` that goes by `domain` can get to `post`:
/// anywhere once it can cross water, otherwise only on the land it stands
/// on.
pub(crate) fn reaches(regions: &LandRegions, domain: Domain, at: (f32, f32), post: &Post) -> bool {
    domain != Domain::Land || regions.at(at.0, at.1) == regions.at(post.x, post.z)
}

/// How long the route between two trade posts is, in tiles.
pub(crate) fn route_tiles_of(a: &Post, b: &Post) -> u32 {
    route_tiles(a.at(), b.at())
}

/// `owner`'s trade posts in a city other than `city` that pass `reach`.
fn elsewhere(
    posts: &[Post],
    owner: PlayerId,
    city: u64,
    reach: impl Fn(&Post) -> bool,
) -> impl Iterator<Item = &Post> {
    posts
        .iter()
        .filter(move |post| post.owner == owner && post.city != city && reach(post))
}

/// The trade post of `from`'s owner farthest from it in another city (the
/// lower id on a tie), of those that pass `reach`: where a new caravan goes
/// first.
pub(crate) fn farthest_other<'a>(
    posts: &'a [Post],
    from: &Post,
    reach: impl Fn(&Post) -> bool,
) -> Option<&'a Post> {
    elsewhere(posts, from.owner, from.city, reach)
        .map(|post| (route_tiles(from.at(), post.at()), post))
        // Longest first; of equals, the lower id.
        .max_by(|a, b| a.0.cmp(&b.0).then(b.1.id.cmp(&a.1.id)))
        .map(|(_, post)| post)
}

/// The trade post of `owner`'s nearest `at` in a city other than `city`
/// (the lower id on a tie), of those that pass `reach`.
pub(crate) fn nearest_other(
    posts: &[Post],
    owner: PlayerId,
    city: u64,
    at: (f32, f32),
    reach: impl Fn(&Post) -> bool,
) -> Option<&Post> {
    elsewhere(posts, owner, city, reach).min_by_key(|post| (route_tiles(at, post.at()), post.id))
}

/// Pay caravans that arrived, send new ones off, mend routes that lost an
/// end, and count trade in each player's income. See the module docs.
#[allow(clippy::type_complexity)]
pub fn trade_system(
    rules: Res<crate::CustomRules>,
    mut commands: Commands,
    mut sim_world: ResMut<SimWorld>,
    game_data: Res<GameData>,
    territory: Res<TerritoryMap>,
    map: Res<WorldMap>,
    modifiers: Res<PlayerModifiers>,
    // A captured post trades once it has settled in, as it trains and
    // researches only then.
    buildings: Query<
        (&SimEntity, &Owner, &SimPosition, &Building),
        (Without<UnderConstruction>, Without<Assimilating>),
    >,
    mut caravans: Query<(
        Entity,
        &SimEntity,
        &Owner,
        &SimPosition,
        &Unit,
        &mut Trader,
        Has<MoveTarget>,
        Option<&Mobility>,
    )>,
    // Derived from the map alone, so not part of the state.
    mut regions: Local<Option<LandRegions>>,
) {
    // A trade road whose post is gone is forgotten.
    if sim_world
        .players
        .values()
        .any(|state| !state.trade_roads.is_empty())
    {
        let standing: std::collections::BTreeSet<EntityId> =
            buildings.iter().map(|(sim, ..)| sim.id).collect();
        for state in sim_world.players.values_mut() {
            state
                .trade_roads
                .retain(|(a, b)| standing.contains(a) && standing.contains(b));
        }
    }
    if caravans.is_empty() {
        return;
    }
    if regions.is_none() || map.is_changed() {
        *regions = Some(map.0.land_regions());
    }
    let regions = regions.as_ref().expect("worked out above");
    let posts = trade_posts(
        &game_data,
        &territory.0,
        buildings.iter().map(|(sim, owner, pos, building)| {
            (
                sim.id,
                owner.player_id,
                (pos.x, pos.z),
                building.building_type,
            )
        }),
    );
    let mut order: Vec<(EntityId, Entity)> = caravans
        .iter()
        .map(|(entity, sim, ..)| (sim.id, entity))
        .collect();
    order.sort_by_key(|(id, _)| *id);

    // Gold a minute from trade, by player.
    let mut income: BTreeMap<u8, u32> = BTreeMap::new();
    for (_, entity) in order {
        let Ok((_, _, owner, pos, unit, mut trader, moving, mobility)) = caravans.get_mut(entity)
        else {
            continue;
        };
        if trader.home.is_none() && trader.away.is_none() {
            continue; // not trading
        }
        let player = owner.player_id;
        let at = (pos.x, pos.z);
        // Where it can get to: across water only once it can row there.
        let domain = mobility.map_or(Domain::Land, |m| m.0);
        let reach = |post: &Post| reaches(regions, domain, at, post);
        let find = |id: Option<EntityId>| {
            id.and_then(|id| {
                posts
                    .iter()
                    .find(|post| post.id == id && post.owner == player && reach(post))
            })
        };
        let mut home = find(trader.home);
        let mut away = find(trader.away);
        // Whether it was given somewhere new to go this tick.
        let mut retargeted = false;

        if trader.away.is_none() {
            // Waiting at the market that trained it.
            let Some(market) = home else {
                trader.stop();
                continue;
            };
            let Some(far) = farthest_other(&posts, market, reach) else {
                continue; // no other city it can get to yet
            };
            *trader = Trader {
                home: Some(market.id),
                away: Some(far.id),
                heading_away: true,
                route_tiles: route_tiles(market.at(), far.at()),
                paid_at: trader.paid_at,
            };
            away = Some(far);
            commands.entity(entity).insert(toward(far.approach(at)));
            retargeted = true;
        }

        // An end lost, or both in one city: the post nearest the other end
        // in another city takes its place.
        let one_city = matches!((home, away), (Some(h), Some(a)) if h.city == a.city);
        if home.is_none() || away.is_none() || one_city {
            let (kept_home, survivor) = match (home, away) {
                (Some(home), _) => (true, home),
                (None, Some(away)) => (false, away),
                (None, None) => {
                    trader.stop();
                    commands.entity(entity).remove::<(MoveTarget, Path)>();
                    continue;
                }
            };
            let Some(other) = nearest_other(&posts, player, survivor.city, survivor.at(), reach)
            else {
                trader.stop();
                commands.entity(entity).remove::<(MoveTarget, Path)>();
                continue;
            };
            if kept_home {
                away = Some(other);
                trader.away = Some(other.id);
            } else {
                home = Some(other);
                trader.home = Some(other.id);
            }
            trader.route_tiles = route_tiles(survivor.at(), other.at());
            // It was on its way to the end that was replaced.
            if trader.heading_away == kept_home {
                commands.entity(entity).insert(toward(other.approach(at)));
                retargeted = true;
            }
        }
        let (Some(home), Some(away)) = (home, away) else {
            continue;
        };

        let destination = if trader.heading_away { away } else { home };
        if destination.edge_distance(at) <= TRADE_REACH {
            // Arrived: paid (unless it was paid last here, or in this city:
            // a market and a town center side by side are not a trip), and
            // back to the other end.
            let mut paid = ResourceBundle::ZERO;
            let paid_city = trader
                .paid_at
                .and_then(|id| posts.iter().find(|post| post.id == id))
                .map(|post| post.city);
            let trip =
                trader.paid_at != Some(destination.id) && paid_city != Some(destination.city);
            if trip {
                paid.gold = rules.0.income_factor()
                    * paid_per_trip(trader.route_tiles, modifiers.get(player).trade_bonus);
            }
            trader.paid_at = Some(destination.id);
            if let Some(state) = sim_world.get_player_mut(player) {
                if paid.gold > 0 {
                    state.gather(&paid);
                }
                // The first trip between the two opens a road, if they are
                // on one island: roads are laid only over land.
                if trip && regions.at(home.x, home.z) == regions.at(away.x, away.z) {
                    let (a, b) = (home.id.min(away.id), home.id.max(away.id));
                    state.trade_roads.insert((a, b));
                }
            }
            trader.heading_away = !trader.heading_away;
            let next = if trader.heading_away { away } else { home };
            commands.entity(entity).insert(toward(next.approach(at)));
        } else if !moving && !retargeted {
            // It stopped short: it can't get there.
            trader.stop();
            continue;
        }

        let mods = modifiers.get(player);
        let speed = mods.speed(unit.unit_type, unit.move_speed);
        let speed_centi = (speed * 100.0).round().max(0.0) as u32;
        let bonus = mods.trade_bonus;
        *income.entry(player.0).or_default() +=
            rules.0.income_factor() * gold_per_minute(trader.route_tiles, speed_centi, bonus);
    }

    for (player, gold) in income {
        if let Some(state) = sim_world.players.get_mut(&player) {
            state.income.gold = state.income.gold.saturating_add(gold);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::Claim;

    const ME: PlayerId = PlayerId(1);

    fn post(id: u64, x: f32, z: f32, city: u64) -> Post {
        Post {
            id: EntityId(id),
            owner: ME,
            x,
            z,
            footprint: 3,
            city,
        }
    }

    #[test]
    fn only_finished_trade_posts_in_a_city_count() {
        let data = GameData::default();
        let territory = Territory::compute(
            80,
            &[Claim::new(1, ME, 0.0, 0.0), Claim::new(2, ME, 30.0, 0.0)],
        );
        let posts = trade_posts(
            &data,
            &territory,
            [
                (EntityId(2), ME, (30.0, 0.0), BuildingType::TownCenter),
                (EntityId(1), ME, (0.0, 0.0), BuildingType::TownCenter),
                (EntityId(5), ME, (5.0, 5.0), BuildingType::Market),
                // Not a trade post.
                (EntityId(6), ME, (-5.0, 5.0), BuildingType::Library),
                // On its land, but outside every city.
                (EntityId(7), ME, (15.0, 12.0), BuildingType::Market),
            ]
            .into_iter(),
        );
        let found: Vec<(u64, u64)> = posts.iter().map(|p| (p.id.0, p.city)).collect();
        assert_eq!(found, vec![(1, 1), (2, 2), (5, 1)]);
    }

    #[test]
    fn a_new_caravan_goes_to_the_farthest_city_and_a_lost_end_to_the_nearest() {
        let market = post(5, 0.0, 0.0, 1);
        let posts = [
            post(1, 2.0, 0.0, 1),
            post(2, 20.0, 0.0, 2),
            post(3, -40.0, 0.0, 3),
            post(4, 0.0, 40.0, 4),
            market,
        ];
        // The farthest: 40 tiles either way, so the lower id.
        let anywhere = |_: &Post| true;
        assert_eq!(
            farthest_other(&posts, &market, anywhere).map(|p| p.id.0),
            Some(3)
        );
        // Its own city's town center doesn't count.
        assert_eq!(
            nearest_other(&posts, ME, 1, market.at(), anywhere).map(|p| p.id.0),
            Some(2)
        );
        // Of those it can get to.
        let not_west = |post: &Post| post.x >= 0.0;
        assert_eq!(
            farthest_other(&posts, &market, not_west).map(|p| p.id.0),
            Some(4)
        );
        let alone = [market, post(1, 2.0, 0.0, 1)];
        assert!(farthest_other(&alone, &market, anywhere).is_none());
    }
}

/// The market's prices creep back toward where they started, a gold every
/// [`shared::SETTLE_SECONDS`] each.
pub fn market_system(
    tick: Res<crate::tick::TickScheduler>,
    config: Res<crate::tick::TickConfig>,
    mut sim_world: ResMut<SimWorld>,
) {
    let every = u64::from(shared::SETTLE_SECONDS * config.tick_rate.max(1));
    if tick.tick() > 0 && tick.tick() % every == 0 {
        sim_world.market.settle();
    }
}
