//! Hands and stores: which resource each citizen works at, what is mended,
//! and what is bought and sold.
use super::*;

/// As much of a resource as it likes to have in store in the first age,
/// besides what it is saving up. The more it has for that, the fewer hands
/// it gives it.
const COMFORT: u32 = 120;
/// And this much more in every age after: prices grow with them.
const COMFORT_PER_AGE: u32 = 60;
/// Every so many ticks it moves a worker to where one is short, and another
/// for every so many workers it has: often enough to follow its needs, and
/// not so often that they are always on their way.
const MOVES_EVERY: u64 = 5 * 20;
const WORKERS_PER_MOVE: u32 = 20;
/// A resource must have this many workers more than its share gives it before
/// one is taken off it, in hundredths of a worker.
const HANDS_TO_SPARE: i64 = 130;

/// A finished building with less than this much of its health, in percent,
/// is mended.
const MEND_BELOW: u32 = 80;
/// Nobody mends within this many tiles of an enemy soldier.
const MEND_CLEAR: f32 = 12.0;
/// One citizen in this many may be mending at a time.
const MENDERS: u32 = 8;
/// Menders to a town center or a castle.
const BIG_CREW: u32 = 2;
/// Up to this age (its order) a town center that is struck is mended at once.
/// Later on it stands longer, and a wave brings more than menders make good.
const UNDER_FIRE_UNTIL: u32 = 2;
/// Enemies this near a town center are at it, in tiles from its middle.
const AT_THE_TOWN: f32 = 8.0;
/// Whoever is further from it than this doesn't come running, in tiles.
const COMES_RUNNING: f32 = 24.0;

/// Soldiers whose gold it likes to have in store.
const PAID_AHEAD: u32 = 8;
/// It sells for gold only above this price, in percent of the starting one.
const CHEAPEST_SALE: u32 = 65;
/// Something is coming in fast enough to count on if this many minutes of it
/// make up what is missing.
const SOON: u32 = 8;

impl<'a> Turn<'a> {
    /// Of each resource, how much it likes to have in store at its age,
    /// besides what it is saving up.
    pub(super) fn comfort(&self) -> u32 {
        COMFORT + COMFORT_PER_AGE * self.age_order().saturating_sub(1)
    }

    /// The shares of its workforce each resource should have now: its
    /// profile's, more for a resource it has little of for what it likes to
    /// have and is saving up, less for one it has plenty of. What holds its
    /// spending back is always near nothing in store, so the hands drift to
    /// that. Its profile's alone until every one of them has someone at it,
    /// and in the first age of a level that takes its time
    /// ([`Turn::takes_its_time`]).
    pub(super) fn shares(&self) -> Vec<(ResourceType, u32)> {
        let mut shares: Vec<(ResourceType, u32)> = self.profile.work.to_vec();
        if self.pumps_oil() {
            shares.push((ResourceType::Oil, self.weight_of(ResourceType::Oil)));
        }
        let steady = self.takes_its_time()
            || self
                .profile
                .work
                .iter()
                .any(|&(resource, _)| self.workforce(resource) == 0);
        let comfort = self.comfort();
        for (resource, share) in &mut shares {
            *share *= 100;
            if !steady {
                // Twice its share with nothing in store, two thirds of it
                // with all it likes to have, and less the more there is.
                let likes = comfort + self.saving.get(*resource);
                let stock = self.state.resources.get(*resource);
                *share = (*share * likes / (stock + likes / 2)).max(1);
            }
        }
        shares
    }

    /// The share of `resource` in [`Self::shares`].
    pub(super) fn share_of(&self, resource: ResourceType) -> u32 {
        self.shares()
            .into_iter()
            .find(|(r, _)| *r == resource)
            .map_or(1, |(_, share)| share)
    }

    /// Whether it has to start over: fewer citizens are left than it has in
    /// its opening, and fewer than it has trained since, so that several
    /// have died. Nothing is worth more to it then than the next one.
    pub(super) fn starts_over(&self) -> bool {
        if lab_named("OLD", self.player) && lab_undoes("workers") { return false }
        let left = self.count_units(UnitType::Citizen);
        left < self.profile.citizens && left < self.state.ordered(UnitType::Citizen)
    }

    /// Whether nobody grows the food that it lacks for another citizen.
    fn starves(&self) -> bool {
        if lab_named("OLD", self.player) && lab_undoes("workers") { return false }
        self.workforce(ResourceType::Food) == 0
            && self
                .price_of(UnitType::Citizen)
                .is_some_and(|price| self.state.resources.food < price.food)
    }

    /// Food before anything else for an opponent that would never have
    /// another citizen otherwise: whoever is left grows some while it starts
    /// over, or one of them if nobody else does. Those without work go
    /// first. Whoever finds no room at the farms, and no wood for another,
    /// cuts some if nobody does.
    pub(super) fn feed_itself(&mut self) {
        if lab_fixes("nofeed", self.player) { return }
        let everyone = self.starts_over();
        if !everyone && !self.starves() {
            return;
        }
        let farms: BTreeSet<EntityId> = self
            .own_buildings()
            .filter(|b| b.building_type == BuildingType::Farm)
            .map(|b| b.id)
            .collect();
        let works = |u: &UnitView| match u.task {
            Some(Task::Work { building, .. }) => Some(building),
            _ => None,
        };
        let mine = self.view.units.iter().filter(|u| u.owner == self.player);
        let mut hands: Vec<(EntityId, Option<EntityId>)> = mine
            .filter(|u| self.idle.contains(&u.id) || works(u).is_some_and(|b| !farms.contains(&b)))
            .map(|u| (u.id, works(u)))
            .collect();
        hands.sort_by_key(|(_, workplace)| workplace.is_some());
        for (citizen, workplace) in hands {
            let goes = self.employ_at(citizen, ResourceType::Food)
                || self.workforce(ResourceType::Wood) == 0
                    && self.employ_at(citizen, ResourceType::Wood);
            if !goes {
                return;
            }
            self.idle.retain(|idle| *idle != citizen);
            if let Some(crew) = workplace.and_then(|b| self.crew.get_mut(&b)) {
                *crew = crew.saturating_sub(1);
            }
            self.reassigned.push(citizen);
            if !everyone {
                return;
            }
        }
    }

    /// With everyone at work and its opening behind it, move a worker (more
    /// in a large workforce) from the resource with the most hands to spare
    /// for its share to the one shortest of them that has a place for one.
    pub(super) fn move_workers(&mut self) {
        let turn = (self.now + u64::from(self.player.0) * 20) % MOVES_EVERY;
        if turn >= self.profile.think_interval.max(1)
            || self.takes_its_time()
            || !self.idle.is_empty()
            || !self.has_a_finished(BuildingType::Barracks)
        {
            return;
        }
        let hands: u32 = self
            .shares()
            .iter()
            .map(|&(r, _)| self.workforce(r))
            .sum::<u32>();
        for _ in 0..=hands / WORKERS_PER_MOVE {
            if !self.move_a_worker() {
                return;
            }
        }
    }

    fn move_a_worker(&mut self) -> bool {
        let shares = self.shares();
        let whole: u32 = shares.iter().map(|(_, share)| share).sum::<u32>().max(1);
        let counts: Vec<(ResourceType, u32)> = shares
            .iter()
            .map(|&(r, _)| (r, self.workforce(r)))
            .collect();
        let hands: u32 = counts.iter().map(|(_, count)| count).sum();
        // Workers more (or fewer) than its share gives a resource, in
        // hundredths of one.
        let mut spare: Vec<(i64, ResourceType)> = shares
            .iter()
            .zip(&counts)
            .map(|(&(resource, share), &(_, count))| {
                let fair = i64::from(hands) * 100 * i64::from(share) / i64::from(whole);
                (i64::from(count) * 100 - fair, resource)
            })
            .collect();
        spare.sort_by_key(|&(over, _)| over);
        let Some(&(over, from)) = spare.last() else {
            return false;
        };
        if over < HANDS_TO_SPARE {
            return false;
        }
        let Some((worker, workplace)) = self.newest_worker_on(from) else {
            return false;
        };
        for (short, to) in spare {
            if short > -100 {
                return false;
            }
            if self.employ_at(worker, to) {
                if let Some(crew) = self.crew.get_mut(&workplace) {
                    *crew = crew.saturating_sub(1);
                }
                self.reassigned.push(worker);
                return true;
            }
        }
        false
    }

    /// The newest citizen working at `resource`, and where, of those not
    /// given something else to do this turn.
    fn newest_worker_on(&self, resource: ResourceType) -> Option<(EntityId, EntityId)> {
        let works: BTreeSet<EntityId> = self
            .own_buildings()
            .filter(|b| {
                self.def(b.building_type)
                    .and_then(|def| def.work)
                    .is_some_and(|work| work.resource == resource)
            })
            .map(|b| b.id)
            .collect();
        self.view
            .units
            .iter()
            .rev()
            .filter(|u| u.owner == self.player && !self.reassigned.contains(&u.id))
            .find_map(|u| match u.task {
                Some(Task::Work { building, .. }) if works.contains(&building) => {
                    Some((u.id, building))
                }
                _ => None,
            })
    }

    /// A few soldiers bring a town center down in half a minute, sooner than
    /// it can train any. So the citizens nearest to one that is struck mend
    /// it meanwhile, a few at a time ([`AiProfile::menders_under_fire`]):
    /// each makes good what four men on foot do to it.
    pub(super) fn mend_under_fire(&mut self) {
        let crew = self.profile.menders_under_fire;
        if crew == 0 || self.age_order() > UNDER_FIRE_UNTIL {
            return;
        }
        let struck: Vec<&'a BuildingView> = self
            .towns()
            .filter(|t| !t.assimilating && t.health < MEND_BELOW)
            .filter(|t| {
                self.view.units.iter().any(|u| {
                    u.owner != self.player
                        && !u.owner.is_neutral()
                        && u.inside.is_none()
                        && u.unit_type.is_land_military()
                        && shared::distance(u.x, u.z, t.x, t.z) <= AT_THE_TOWN
                })
            })
            .collect();
        for town in struck {
            let at_it = self.mending.get(&town.id).copied().unwrap_or(0);
            let far = |u: &UnitView| shared::distance(u.x, u.z, town.x, town.z);
            let mut hands: Vec<&UnitView> = self
                .view
                .units
                .iter()
                .filter(|u| u.owner == self.player && !self.reassigned.contains(&u.id))
                .filter(|u| u.task.is_some_and(|task| !matches!(task, Task::Repair(_))))
                .filter(|u| far(u) <= COMES_RUNNING)
                .collect();
            hands.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.id.cmp(&b.id)));
            for hand in hands.into_iter().take(crew.saturating_sub(at_it) as usize) {
                if let Some(Task::Build(b) | Task::Work { building: b, .. }) = hand.task {
                    if let Some(there) = self.crew.get_mut(&b) {
                        *there = there.saturating_sub(1);
                    }
                }
                self.idle.retain(|idle| *idle != hand.id);
                if std::env::var("WATCH").is_ok() { println!("MEND {}:{:02} p{} citizen {} from {:.0} tiles off to the town center, {}% left", self.now / 1200, self.now / 20 % 60, self.player.0, hand.id.0, far(hand), town.health); }
                self.reassigned.push(hand.id);
                *self.mending.entry(town.id).or_default() += 1;
                self.commands.push(GameCommand::Work {
                    entities: vec![hand.id],
                    building: town.id,
                });
            }
        }
    }

    /// Mend what has been damaged once the enemy has gone: its town centers
    /// and castles first, then whatever is worst off.
    pub(super) fn mend(&mut self) {
        if !self.profile.mends {
            return;
        }
        let most = (self.count_units(UnitType::Citizen) / MENDERS).max(1);
        let mut at_it: u32 = self.mending.values().sum();
        if at_it >= most {
            return;
        }
        let big = |b: &BuildingView| {
            matches!(
                b.building_type,
                BuildingType::TownCenter | BuildingType::Castle
            )
        };
        let mut damaged: Vec<&'a BuildingView> = self
            .own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating && b.health < MEND_BELOW)
            .collect();
        damaged.sort_by_key(|b| (!big(b), b.building_type.is_wall(), b.health, b.id));
        for building in damaged {
            let safe = !self.view.units.iter().any(|u| {
                u.owner != self.player
                    && !u.owner.is_neutral()
                    && u.unit_type.is_military()
                    && u.inside.is_none()
                    && shared::distance(u.x, u.z, building.x, building.z) <= MEND_CLEAR
            });
            if !safe {
                continue;
            }
            let crew = if big(building) { BIG_CREW } else { 1 };
            for _ in self.mending.get(&building.id).copied().unwrap_or(0)..crew {
                if at_it >= most {
                    return;
                }
                let Some(mender) = self.take_builder() else {
                    return;
                };
                *self.mending.entry(building.id).or_default() += 1;
                at_it += 1;
                self.commands.push(GameCommand::Work {
                    entities: vec![mender],
                    building: building.id,
                });
            }
        }
    }

    /// Gold it likes to have in store: the next age's price, a piece of its
    /// own age's research, a few soldiers' and the warships it lacks. None in
    /// an age where none of them cost any.
    pub(super) fn gold_wanted(&self) -> u32 {
        let tree = &self.rules.data.tech_tree;
        let age = self.next_age().map_or(0, |next| next.cost.gold);
        let research = tree
            .library_tracks_in(&self.state.current_age.0)
            .map(|tech| tech.cost.gold)
            .max()
            .unwrap_or(0);
        let mods = self.modifiers();
        let soldier = self
            .rules
            .data
            .unit_defs
            .for_tier(UnitType::Infantry, mods.tier(UnitType::Infantry))
            .map_or(0, |def| def.cost.gold);
        age + research + soldier * PAID_AHEAD + self.gold_for_ships()
    }

    /// A finished, settled market of its own.
    pub(super) fn market(&self) -> Option<EntityId> {
        self.own_buildings()
            .find(|b| {
                !b.under_construction
                    && !b.assimilating
                    && self.def(b.building_type).is_some_and(|def| def.exchange)
            })
            .map(|b| b.id)
    }

    /// What to sell for gold: when it has less than it wants, the resource
    /// it has most of beyond its comfort, while that sells well. For ships
    /// against a fleet it couldn't beat it goes without comfort, and
    /// everything else it was saving up for waits.
    pub(super) fn to_sell_for_gold(&self, traded: &[ResourceType]) -> Option<ResourceType> {
        if self.budget.gold >= self.gold_wanted() {
            return None;
        }
        let ship = self.unpaid_ship();
        let keeps = |r: ResourceType| match &ship {
            Some(ship) => ship.get(r),
            None => self.comfort() + self.saving.get(r) + shared::LOT,
        };
        let prices = self.rules.market;
        traded
            .iter()
            .copied()
            .filter(|&r| self.budget.get(r) >= keeps(r) + shared::LOT)
            .filter(|&r| {
                prices.price(r).unwrap_or(0) * 100 >= shared::base_price(r) * CHEAPEST_SALE
            })
            .max_by_key(|&r| (self.budget.get(r), std::cmp::Reverse(r as u8)))
    }

    /// What to buy with gold it has no other use for: the resource it is
    /// all but out of.
    pub(super) fn to_buy_with_gold(&self, traded: &[ResourceType]) -> Option<ResourceType> {
        let scarce = self.comfort() / 2;
        traded
            .iter()
            .copied()
            .filter(|&r| self.budget.get(r) < scarce)
            // Oil only once it takes some to go on.
            .filter(|&r| r != ResourceType::Oil || self.wants_oil())
            .min_by_key(|&r| (self.budget.get(r), r as u8))
    }

    /// Whether anything it is after costs oil: its soldiers', or the next
    /// age.
    fn wants_oil(&self) -> bool {
        let mods = self.modifiers();
        self.next_age().is_some_and(|next| next.cost.oil > 0)
            || self
                .rules
                .data
                .unit_defs
                .for_tier(UnitType::Infantry, mods.tier(UnitType::Infantry))
                .is_some_and(|def| def.cost.oil > 0)
    }

    /// Whether enough of `resource` comes in to make up `need` before long.
    pub(super) fn comes_in(&self, resource: ResourceType, need: u32) -> bool {
        let missing = need.saturating_sub(self.state.resources.get(resource));
        missing <= self.state.income.get(resource) * SOON
    }

    /// Whether what is missing of `cost` comes in within `minutes`.
    pub(super) fn within(&self, cost: &ResourceBundle, minutes: u32) -> bool {
        ResourceType::ALL.into_iter().all(|r| {
            cost.get(r).saturating_sub(self.budget.get(r)) <= self.state.income.get(r) * minutes
        })
    }

    /// Something to come by gold with, once its age or the next costs any:
    /// boats where there are fish, and a market to sell what it has plenty
    /// of.
    pub(super) fn earn_gold(&mut self) -> Progress {
        if self.gold_wanted() == 0 {
            return Progress::OutOfReach;
        }
        if self.fish_in_reach() && self.coast_in_reach() {
            let docked = self
                .own_buildings()
                .any(|b| b.building_type == BuildingType::Dockyard);
            if !docked {
                return self.raise(BuildingType::Dockyard, None);
            }
            if self.train(UnitType::FishingBoat, self.boats_wanted()) {
                return Progress::Ordered;
            }
        }
        let has_market = self
            .own_buildings()
            .any(|b| self.def(b.building_type).is_some_and(|def| def.exchange));
        if has_market {
            return Progress::OutOfReach;
        }
        let capital = self.towns().next();
        self.raise(BuildingType::Market, capital)
    }
}
