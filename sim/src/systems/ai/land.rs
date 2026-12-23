//! A match won by land ([`VictoryCondition::Territory`]), for the levels
//! that play for it ([`AiProfile::land_cities`]). They settle and push their
//! borders early, sit out a countdown of their own, and stop a rival's: by
//! settling, if a city can go up in time and takes enough of the rival's
//! share, or else by taking a city of theirs (`tactics.rs`).
//!
//! What they go by is what everyone is shown: each empire's share of the
//! settled land, its cities and its countdown ([`Standing`]).
use super::*;
use shared::{TERRITORY_CITIES, TERRITORY_WIN_PERMILLE};

type Point = (f32, f32);

/// A rival this many thousandths short of the share that wins, and no more
/// than a city short of enough, is close to a countdown: what the client
/// calls close, too.
const CLOSE: u32 = 100;
/// A city of its own founded for land lies at least this far from the
/// others, in tiles: each keeps most of a city district to build in.
const APART: f32 = 18.;
/// And this far from a rival's, whose soldiers would be there before it is
/// up.
const CLEAR_OF_RIVALS: f32 = 30.;
/// Sites for a city are weighed on every third tile, and so is the land one
/// would bring.
const STEP: i32 = 3;
/// Hands that raise a city or a temple for land, and while a rival's
/// countdown runs: they build it that many times as fast.
const SETTLERS: u32 = 3;
const SETTLERS_IN_A_HURRY: u32 = 8;
/// Of its citizens, one in this many goes along at most, and in a hurry.
const HANDS_PER_SETTLER: u32 = 6;
const HANDS_PER_SETTLER_IN_A_HURRY: u32 = 2;
/// Citizens it keeps for every city past its first: they pay for what
/// settling costs it, in ages and soldiers.
const HANDS_PER_CITY: u32 = 3;
/// How long the settlers are on their way, at a guess, in ticks.
const ON_THE_WAY: u64 = 15 * 20;

/// How a player stands in the race for the land, as every player sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Standing {
    /// Their share of the settled land, in thousandths.
    pub share: u32,
    /// Their cities that count: finished, and settled if taken.
    pub cities: u32,
    /// The tick they win at, while their countdown runs.
    pub wins_at: Option<u64>,
}

/// How everyone still in a territory match stands.
pub(super) fn race<'a>(
    players: impl Iterator<Item = &'a PlayerState>,
    buildings: &[BuildingView],
) -> BTreeMap<PlayerId, Standing> {
    let cities = |player: PlayerId| {
        let counts = |b: &&BuildingView| {
            b.owner == player
                && b.building_type == BuildingType::TownCenter
                && !b.under_construction
                && !b.assimilating
        };
        buildings.iter().filter(counts).count() as u32
    };
    players
        .filter(|state| state.playing())
        .map(|state| {
            let standing = Standing {
                share: state.settled_share,
                cities: cities(state.id),
                wins_at: state.wins_at,
            };
            (state.id, standing)
        })
        .collect()
}

impl<'a> Turn<'a> {
    /// Whether it plays for land: that wins the match, and its level is
    /// after it.
    pub(super) fn after_land(&self) -> bool {
        self.rules.victory == VictoryCondition::Territory && self.profile.land_cities > 0
    }

    fn rivals_standing(&self) -> impl Iterator<Item = (PlayerId, Standing)> + '_ {
        let after = self.after_land();
        self.view
            .race
            .iter()
            .map(|(&player, &standing)| (player, standing))
            .filter(move |(player, _)| after && *player != self.player)
    }

    /// Whether its own countdown runs: it wins if it keeps what it has.
    pub(super) fn winning(&self) -> bool {
        let mine = self.view.race.get(&self.player);
        self.after_land() && mine.is_some_and(|standing| standing.wins_at.is_some())
    }

    /// The rival whose countdown runs, and how many ticks it has to go.
    pub(super) fn rival_winning(&self) -> Option<(PlayerId, u64)> {
        self.rivals_standing()
            .find_map(|(rival, s)| Some((rival, s.wins_at?.saturating_sub(self.now))))
    }

    /// The rival nearest to a countdown, for a level that doesn't wait for
    /// it to start ([`AiProfile::foresees`]): a little more land, or a city,
    /// away from it.
    pub(super) fn rival_close(&self) -> Option<PlayerId> {
        self.rivals_standing()
            .filter(|_| self.profile.foresees)
            .filter(|(_, s)| {
                s.share + CLOSE >= TERRITORY_WIN_PERMILLE && s.cities + 1 >= TERRITORY_CITIES
            })
            .max_by_key(|(rival, s)| (s.share, std::cmp::Reverse(*rival)))
            .map(|(rival, _)| rival)
    }

    /// Citizens it keeps beyond its usual ones in a match won by land: some
    /// for every city it founds past its first.
    pub(super) fn hands_for_its_land(&self) -> u32 {
        if !self.after_land() {
            return 0;
        }
        let cities = (self.towns().count() as u32).min(self.profile.land_cities);
        HANDS_PER_CITY * cities.saturating_sub(1)
    }

    /// Its citizens who go to raise a city or a temple for land.
    fn settlers(&self) -> u32 {
        let (each, most) = if self.rival_winning().is_some() {
            (HANDS_PER_SETTLER_IN_A_HURRY, SETTLERS_IN_A_HURRY)
        } else {
            (HANDS_PER_SETTLER, SETTLERS)
        };
        (self.count_units(UnitType::Citizen) / each).clamp(1, most)
    }

    /// Up to `count` citizens to build at `site`: the nearest who aren't
    /// building already, on its side of the water if anyone is there. Taken
    /// off their work.
    pub(super) fn take_settlers(&mut self, site: Point, count: u32) -> Vec<EntityId> {
        let region = |x: f32, z: f32| self.rules.regions.map(|regions| regions.at(x, z));
        let there = region(site.0, site.1);
        let mut near: Vec<(bool, f32, EntityId, Option<EntityId>)> = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player && !self.reassigned.contains(&u.id))
            .filter_map(|u| match u.task {
                Some(Task::Idle) if self.idle.contains(&u.id) => Some((u, None)),
                Some(Task::Work { building, .. }) => Some((u, Some(building))),
                _ => None,
            })
            .map(|(u, at)| {
                let far = shared::distance(u.x, u.z, site.0, site.1);
                (region(u.x, u.z) != there, far, u.id, at)
            })
            .collect();
        near.sort_by(|a, b| {
            let nearer = a.1.total_cmp(&b.1).then(a.2.cmp(&b.2));
            a.0.cmp(&b.0).then(nearer)
        });
        let over_the_water = near.first().is_some_and(|first| first.0);
        near.retain(|settler| settler.0 == over_the_water);
        near.truncate(count as usize);
        for &(_, _, citizen, workplace) in &near {
            match workplace {
                Some(workplace) => {
                    if let Some(crew) = self.crew.get_mut(&workplace) {
                        *crew = crew.saturating_sub(1);
                    }
                    self.reassigned.push(citizen);
                }
                None => self.idle.retain(|idle| *idle != citizen),
            }
        }
        near.into_iter().map(|(.., citizen, _)| citizen).collect()
    }

    /// Lay a city for the land it brings, with the settlers to raise it, or
    /// `None` where there is no site for one.
    pub(super) fn settle_for_land(&mut self, def: &'a BuildingDef) -> Option<Progress> {
        let site = self.find_land_site(def)?;
        Some(self.settle_at(def, site))
    }

    /// Lay a city at `site`: with one builder, or, in a match won by land,
    /// with all it can spare for it. There it keeps the price while everyone
    /// is busy building something else.
    pub(super) fn settle_at(&mut self, def: &'a BuildingDef, site: (i32, i32)) -> Progress {
        let for_land = self.after_land();
        let settlers = if for_land {
            self.take_settlers((site.0 as f32, site.1 as f32), self.settlers())
        } else {
            self.take_builder().into_iter().collect()
        };
        if settlers.is_empty() {
            return if for_land {
                self.save_for(def.cost)
            } else {
                Progress::OutOfReach
            };
        }
        self.lay_at(def, settlers, site);
        Progress::Ordered
    }

    /// The clear site on its land for a city that brings the most land. The
    /// nearest to the capital of those that bring as much.
    pub(super) fn find_land_site(&self, def: &BuildingDef) -> Option<(i32, i32)> {
        let radius = self.modifiers().reach().radius;
        self.best_city_site(def, |site| self.land_gained(site, radius))
    }

    /// The clear site on its land for a city that `gain` likes best, on the
    /// capital's landmass and with room between it and every other city. The
    /// nearest to the capital of those it likes as much; none it doesn't.
    pub(super) fn best_city_site(
        &self,
        def: &BuildingDef,
        gain: impl Fn((i32, i32)) -> u32,
    ) -> Option<(i32, i32)> {
        let capital = self.towns().next()?;
        let region = |x: f32, z: f32| self.rules.regions.map(|regions| regions.at(x, z));
        let home = region(capital.x, capital.z);
        let cities: Vec<(bool, Point)> = self
            .view
            .buildings
            .iter()
            .filter(|b| b.building_type == BuildingType::TownCenter)
            .map(|b| (b.owner == self.player, (b.x, b.z)))
            .collect();
        let mut sites: BTreeSet<(i32, i32)> = BTreeSet::new();
        for claim in self.rules.territory.cities() {
            if claim.owner != self.player {
                continue;
            }
            let reach = claim.radius as i32 / STEP * STEP;
            let (cx, cz) = (claim.x.round() as i32, claim.z.round() as i32);
            for dz in (-reach..=reach).step_by(STEP as usize) {
                for dx in (-reach..=reach).step_by(STEP as usize) {
                    let (x, z) = (cx + dx, cz + dz);
                    let at = (x as f32, z as f32);
                    if self.rules.territory.owner(x, z) == Some(self.player)
                        && region(at.0, at.1) == home
                        && cities.iter().all(|&(own, city)| {
                            let apart = if own { APART } else { CLEAR_OF_RIVALS };
                            shared::distance(at.0, at.1, city.0, city.1) >= apart
                        })
                    {
                        sites.insert((x, z));
                    }
                }
            }
        }
        let mut best: Vec<(u32, u32, (i32, i32))> = sites
            .into_iter()
            .map(|(x, z)| {
                let far = shared::distance(x as f32, z as f32, capital.x, capital.z);
                (gain((x, z)), far as u32, (x, z))
            })
            .filter(|(gain, ..)| *gain > 0)
            .collect();
        best.sort_by_key(|&(gain, far, site)| (std::cmp::Reverse(gain), far, site));
        let occupants = self.occupants(|_, _| true);
        best.into_iter().map(|(.., site)| site).find(|&(x, z)| {
            let (px, pz) = (x as f32, z as f32);
            let crowded = occupants.iter().any(|o| match o.kind {
                OccupantKind::Resource(_) | OccupantKind::Rare => {
                    shared::distance(o.x, o.z, px, pz) < NODE_MARGIN
                }
                OccupantKind::Building(_) => {
                    let reach = (def.footprint + o.size) as f32 / 2.0 + BUILDING_GAP;
                    (o.x - px).abs() < reach && (o.z - pz).abs() < reach
                }
            });
            !crowded
                && check_site(
                    self.rules.map,
                    self.rules.territory,
                    self.player,
                    def,
                    tile_grid_step(x),
                    tile_grid_step(z),
                    &occupants,
                )
                .is_ok()
        })
    }

    /// The land, in tiles, a city at `site` with borders `radius` out would
    /// bring it: what is nobody's, and what is a rival's but would lie
    /// nearer to it than to any city of theirs.
    fn land_gained(&self, site: (i32, i32), radius: f32) -> u32 {
        let territory = self.rules.territory;
        let reach = radius as i32;
        let mut gained = 0;
        for dz in (-reach..=reach).step_by(STEP as usize) {
            for dx in (-reach..=reach).step_by(STEP as usize) {
                let far = (dx * dx + dz * dz) as f32;
                let (x, z) = (site.0 + dx, site.1 + dz);
                if far > radius * radius || !self.rules.map.is_land(x as f32, z as f32) {
                    continue;
                }
                gained += u32::from(match territory.owner(x, z) {
                    None => true,
                    Some(owner) if owner == self.player => false,
                    Some(owner) => territory.cities().filter(|c| c.owner == owner).all(|c| {
                        let (cx, cz) = (x as f32 - c.x, z as f32 - c.z);
                        cx * cx + cz * cz > far
                    }),
                });
            }
        }
        gained * (STEP * STEP) as u32
    }

    /// The land cities of its own that are going up will bring it within
    /// `left` ticks, in tiles.
    fn land_on_its_way(&self, left: u64) -> u32 {
        let Some(def) = self.def(BuildingType::TownCenter) else {
            return 0;
        };
        let radius = self.modifiers().reach().radius;
        self.own_buildings()
            .filter(|b| b.building_type == BuildingType::TownCenter && b.under_construction)
            .filter(|b| {
                // A foundation's health grows from a tenth to full with it.
                let to_go = u64::from(def.build_ticks) * u64::from(100 - b.health.min(100)) / 90;
                let hands = u64::from(self.crew_of(b.id));
                hands > 0 && to_go / hands + ON_THE_WAY < left
            })
            .map(|b| self.land_gained((b.x.round() as i32, b.z.round() as i32), radius))
            .sum()
    }

    /// Whether `rival` has the cities and the share that win, as the land is
    /// now (everyone is told once a second) and with `more` of it settled.
    fn holds_enough(&self, rival: PlayerId, more: u32) -> bool {
        let map = self.rules.map;
        let held = self
            .rules
            .territory
            .tally(|x, z| map.is_land(x as f32, z as f32));
        let settled = held.iter().skip(1).sum::<u32>() + more;
        let theirs = held[usize::from(rival.0)];
        let cities = self.view.race.get(&rival).map_or(0, |s| s.cities);
        cities >= TERRITORY_CITIES
            && u64::from(theirs) * 1000 >= u64::from(settled) * u64::from(TERRITORY_WIN_PERMILLE)
    }

    /// Whether it is raising a city: it raises them one at a time.
    fn is_settling(&self) -> bool {
        self.own_buildings()
            .any(|b| b.building_type == BuildingType::TownCenter && b.under_construction)
    }

    /// Whether it can lay another city now: it has the price, and its city
    /// limit and its land have room for one, as far as it knows.
    fn may_settle_now(&self) -> bool {
        let kind = BuildingType::TownCenter;
        let towns = self.count_buildings(kind);
        self.def(kind).is_some_and(|def| {
            def.locked_for(&self.state.researched_techs).is_none()
                && self.age_allows(def)
                && self.state.resources.can_afford(&def.cost)
        }) && towns < self.modifiers().city_limit()
            && !self.is_settling()
            && !self.gave_up_on(kind, None)
    }

    /// The rival whose countdown only a city taken from them stops now, and
    /// the ticks that are left for it: not one that is about to stop, by a
    /// city that has just fallen or by one of its own that is going up.
    pub(super) fn must_take_a_city(&self) -> Option<(PlayerId, u64)> {
        self.rival_winning().filter(|&(rival, left)| {
            !self.may_settle_now() && self.holds_enough(rival, self.land_on_its_way(left))
        })
    }

    /// Put land before everything else while a rival's countdown runs, and
    /// a level that foresees it while a rival is close to one: every hand
    /// that helps at the cities it is raising, another city, and what pushes
    /// the borders of those it has. Returns whether anything was ordered.
    pub(super) fn settle_against_the_clock(&mut self) -> bool {
        let running = self.rival_winning().is_some();
        if !running && self.rival_close().is_none() {
            return false;
        }
        if running {
            self.hurry_the_settlers();
        }
        for step in [Self::one_more_city, Self::push_borders] {
            let progress = step(self);
            // Soldiers before what it won't have the price of in time.
            let too_late = progress == Progress::Saving && !self.within(&self.price, 1);
            if !(running && too_late) && self.settle(progress) {
                return true;
            }
        }
        false
    }

    /// Bring everyone it can spare to the cities and temples it is raising.
    fn hurry_the_settlers(&mut self) {
        let sites: Vec<(EntityId, Point)> = self
            .own_buildings()
            .filter(|b| {
                let kinds = [BuildingType::TownCenter, BuildingType::Temple];
                b.under_construction && kinds.contains(&b.building_type)
            })
            .map(|b| (b.id, (b.x, b.z)))
            .collect();
        for (site, at) in sites {
            let missing = self.settlers().saturating_sub(self.crew_of(site));
            let settlers = self.take_settlers(at, missing);
            if settlers.is_empty() {
                continue;
            }
            *self.crew.entry(site).or_default() += settlers.len() as u32;
            self.commands.push(GameCommand::Work {
                entities: settlers,
                building: site,
            });
        }
    }

    /// Another city, however many it has: at its limit, the research that
    /// raises it (and pushes its borders) first.
    fn one_more_city(&mut self) -> Progress {
        if self.is_settling() {
            Progress::Underway
        } else if self.count_buildings(BuildingType::TownCenter) < self.modifiers().city_limit() {
            self.found_city()
        } else {
            self.raise_the_city_limit()
        }
    }

    /// Whether researching `tech` pushes borders out: every city's, or those
    /// of its cities with a temple.
    pub(super) fn is_for_land(tech: &crate::data::TechDef) -> bool {
        tech.effects.iter().any(|effect| match effect {
            TechEffect::BorderBonus { tiles } => *tiles > 0,
            TechEffect::CityDefenceBonus { border, .. } => *border > 0,
            _ => false,
        })
    }

    /// Of the Library research its next age needs, which comes first in a
    /// match won by land: what makes the rest cheaper and what pushes its
    /// borders, then room for more people. The storage it leaves for last,
    /// since every city has storehouses of its own.
    pub(super) fn rank_for_land(tech: &crate::data::TechDef) -> u32 {
        let has = |wanted: fn(&TechEffect) -> bool| tech.effects.iter().any(wanted);
        if Self::is_for_land(tech) || has(|e| matches!(e, TechEffect::ResearchDiscount { .. })) {
            0
        } else if has(|e| matches!(e, TechEffect::PopulationCapBonus { .. })) {
            1
        } else {
            2
        }
    }

    /// More land for the cities it has: the Civic research its age allows, a
    /// temple in every city, and the religion that takes a temple's border
    /// further. The most land for its price first.
    pub(super) fn push_borders(&mut self) -> Progress {
        if !self.after_land() {
            return Progress::OutOfReach;
        }
        let civic = self.research_for_land(BuildingType::Library);
        if matches!(civic, Progress::Ordered | Progress::Saving) {
            return civic;
        }
        let kind = BuildingType::Temple;
        let holdings = self.holdings();
        let without = self.towns().filter(|town| !town.assimilating).find(|town| {
            !holdings.city_has(town.id.0, kind)
                && !self.gave_up_on(kind, Some(town.id))
                && !self.own_buildings().any(|b| {
                    b.building_type == kind
                        && b.under_construction
                        && self.city_of(b.x, b.z) == Some(town.id)
                })
        });
        if let Some(town) = without {
            let temple = self.raise(kind, Some(town));
            if matches!(temple, Progress::Ordered | Progress::Saving) {
                return temple;
            }
        }
        match self.research_for_land(kind) {
            Progress::OutOfReach => civic,
            progress => progress,
        }
    }

    /// Work toward the next research at `place` that pushes its borders.
    fn research_for_land(&mut self, place: BuildingType) -> Progress {
        let tree = &self.rules.data.tech_tree;
        let researched = &self.state.researched_techs;
        let next = tree
            .offered_at(place, researched)
            .into_iter()
            .filter(|tech| Self::is_for_land(tech))
            .find(|tech| tree.can_research(&tech.id, &self.state.current_age.0, researched));
        match next {
            Some(tech) if self.has_any(place) => self.research_toward(&tech.id),
            _ => Progress::OutOfReach,
        }
    }
}
