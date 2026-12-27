//! Read-only forecasts. The city circle counts toward growth. The wider
//! territory pays for outlying workplaces and determines refinery coverage.
use std::collections::BTreeMap;

use bevy::prelude::*;
use shared::{
    BuildingType, CitizenActivity, EntityId, EntitySnapshot, EntityType, NodeClaim, PlayerId,
    ResourceType, RoadFingerprint, RoadInputs, RoadNetwork, RoadSite, UnitType, WorkDef,
    WorldSnapshot,
};

use crate::cities::CitySize;
use crate::fog::FogOfWar;
use crate::session::{MatchInfo, SimSession};

pub(crate) struct Forecast {
    pub kind: BuildingType,
    pub city: Option<EntityId>,
    pub growth: Option<String>,
    pub work: Option<Output>,
    pub improvement: Option<Improvement>,
    pub road: Approach,
}

pub(crate) struct Output {
    pub resource: ResourceType,
    pub scholars: bool,
    pub slots: u32,
    pub per_minute: u32,
    pub boost: u32,
}

pub(crate) struct Improvement {
    pub resource: ResourceType,
    pub percent: u32,
    pub plots: Vec<(Vec2, f32)>,
    pub now: u32,
    pub full: u32,
}

#[derive(Default, Clone, PartialEq)]
pub(crate) struct Approach {
    pub path: Vec<(i32, i32)>,
    pub ring: Vec<[(i32, i32); 2]>,
}

/// Routes depend on the candidate, borders and visible obstacles. Moving a
/// unit, changing the camera or receiving another tick needn't reroute them.
#[derive(Default)]
pub(crate) struct RoadPreview {
    key: Option<RoadFingerprint>,
    /// The roads with the last candidate, which the next one hardly changes.
    network: RoadNetwork,
    road: Approach,
}

impl RoadPreview {
    fn route(
        &mut self,
        info: &MatchInfo,
        world: &WorldSnapshot,
        fog: Option<&FogOfWar>,
        site: RoadSite,
    ) -> Approach {
        let Some(owner) = site.owner else {
            return Approach::default();
        };
        let sites = || {
            info.road_sites(world)
                // Valid sites never cover another building except where a
                // dockyard replaces a section of the player's own wall.
                .filter(|(kind, s)| {
                    !(kind.is_wall()
                        && s.owner == site.owner
                        && shared::squares_overlap(
                            s.x,
                            s.z,
                            s.footprint,
                            site.x,
                            site.z,
                            site.footprint,
                        ))
                })
                .map(|(_, s)| s)
                .filter(|s| {
                    s.owner == Some(owner) || fog.is_none_or(|f| f.shows(owner, s.owner, s.x, s.z))
                })
                .chain([site])
        };
        let nodes = || {
            info.nodes()
                .iter()
                .filter(|n| n.resource.solid_half() > 0.0)
                .map(|n| (n.resource, n.position[0], n.position[2]))
                .filter(|&(_, x, z)| fog.is_none_or(|f| f.shows(owner, None, x, z)))
        };
        let mut key = RoadFingerprint::new(info.map(), info.territory());
        for s in sites() {
            key.site(&s);
        }
        for (r, x, z) in nodes() {
            key.node(r, x, z);
        }
        if self.key != Some(key) {
            self.key = Some(key);
            self.road.path.clear();
            // The next building joins last, after its footprint and ring
            // have displaced existing approaches. Trade roads are laid later.
            let inputs = RoadInputs::new(sites(), nodes());
            self.network = RoadNetwork::compute_after(
                &self.network,
                info.map(),
                info.territory(),
                inputs,
                |id, tile| {
                    if id == Some(site.id) {
                        self.road.path.push(tile);
                    }
                },
            );
            self.road.ring = self.network.ring_links(&site).collect();
        }
        self.road.clone()
    }
}

struct Economy<'a> {
    info: &'a MatchInfo,
    world: &'a WorldSnapshot,
    player: &'a shared::PlayerSnapshot,
    mods: sim::Modifiers,
    ticks: u32,
}

impl<'a> Economy<'a> {
    fn new(session: &'a SimSession, me: PlayerId) -> Option<Self> {
        let info = session.info.as_ref()?;
        let world = session.current.as_ref()?;
        let player = world.players.iter().find(|p| p.id == me)?;
        Some(Self {
            info,
            world,
            player,
            mods: info.modifiers(player, world),
            ticks: session.tick_rate.max(1),
        })
    }

    fn city(&self, x: f32, z: f32, lands: bool) -> Option<EntityId> {
        let territory = self.info.territory();
        let claim = if lands {
            territory.claim_holding(self.player.id, x, z)
        } else {
            territory.city_at(self.player.id, x, z)
        };
        claim.map(|c| EntityId(c.id))
    }

    fn buildings(&self) -> impl Iterator<Item = (&'a EntitySnapshot, BuildingType)> + '_ {
        self.world.entities.iter().filter_map(|e| {
            let EntityType::Building(kind) = e.entity_type else {
                return None;
            };
            (e.owner == Some(self.player.id) && e.construction.is_none()).then_some((e, kind))
        })
    }

    // Use workers who actually arrived, not every unit assigned a slot.
    fn active(&self) -> BTreeMap<EntityId, u32> {
        let mut counts = BTreeMap::new();
        for e in &self.world.entities {
            if e.owner != Some(self.player.id) {
                continue;
            }
            let workplace = e.inside.or_else(|| {
                e.citizen
                    .as_ref()
                    .filter(|c| c.activity == CitizenActivity::Working)?
                    .building
            });
            if let Some(id) = workplace {
                *counts.entry(id).or_default() += 1;
            }
        }
        counts
    }

    fn milli(&self, work: WorkDef, workers: u32, boost: u32) -> u64 {
        let bonus = self
            .mods
            .gather_rate_bonus
            .get(&work.resource)
            .copied()
            .unwrap_or(0);
        let rate = shared::worker_rate(work.per_minute, self.ticks);
        u64::from(shared::workplace_output(rate, workers, bonus, boost))
            * u64::from(self.info.setup().rules.income_factor())
    }

    fn minute(&self, milli: u64) -> u32 {
        self.mods.worker_income(milli, u64::from(self.ticks) * 60)
    }

    fn production(&self, work: WorkDef, x: f32, z: f32, claims: &[NodeClaim]) -> Output {
        let slots = if work.per_node {
            NodeClaim::spots(claims).count() as u32
        } else {
            work.slots
        };
        let boost = self
            .buildings()
            .filter_map(|(e, kind)| {
                let b = self.info.building_def(kind)?.boost?;
                let city = self.city(e.position[0], e.position[2], false)?;
                (b.resource == work.resource && self.city(x, z, b.lands) == Some(city))
                    .then(|| b.percent + self.mods.boost_bonus(b.resource))
            })
            .max()
            .unwrap_or(0);
        Output {
            slots,
            resource: work.resource,
            scholars: work.workers == UnitType::Scholar,
            per_minute: self.minute(self.milli(work, slots, boost)),
            boost,
        }
    }

    fn improved(&self, bonus: shared::BoostDef, city: EntityId) -> Improvement {
        let percent = bonus.percent + self.mods.boost_bonus(bonus.resource);
        let active = self.active();
        let (mut now, mut full) = (0, 0);
        let mut plots = Vec::new();
        for (e, kind) in self.buildings() {
            let Some(place) = &e.workplace else { continue };
            let [x, _, z] = e.position;
            if place.resource != bonus.resource
                || place.city_boost >= percent
                || self.city(x, z, bonus.lands) != Some(city)
            {
                continue;
            }
            let Some(def) = self.info.building_def(kind) else {
                continue;
            };
            let Some(work) = def.work else { continue };
            plots.push((Vec2::new(x, z), def.footprint as f32 / 2.0));
            let gain = |n| self.milli(work, n, percent) - self.milli(work, n, place.city_boost);
            now += gain(active.get(&e.id).copied().unwrap_or(0));
            full += gain(place.slots);
        }
        Improvement {
            resource: bonus.resource,
            percent,
            plots,
            now: self.minute(now),
            full: self.minute(full),
        }
    }
}

impl Forecast {
    pub fn at(
        session: &SimSession,
        owner: PlayerId,
        kind: BuildingType,
        step: IVec2,
        claims: &[NodeClaim],
        fog: Option<&FogOfWar>,
        roads: &mut RoadPreview,
    ) -> Option<Self> {
        let econ = Economy::new(session, owner)?;
        let info = econ.info;
        let def = info.building_def(kind)?;
        let (x, z) = shared::grid_position(step.x, step.y);
        let city = econ.city(x, z, false);
        let growth = city
            .filter(|_| kind != BuildingType::TownCenter && !kind.is_wall())
            .and_then(|id| {
                let size = info.city_size(id, Some(owner));
                let (next, age, goal) = size.next()?;
                let count = info.city_types(id);
                if info.city_has(id, kind) {
                    return Some(format!("Already counted  ·  {}", size.progress(count)));
                }
                let after = CitySize::unlocked(info.tech_tree(), &econ.player.current_age.0)
                    .with_types(count + 1);
                Some(if after != size {
                    format!("{} on completion  ·  {goal}/{goal} types", after.name())
                } else if count + 1 >= goal {
                    format!("{} types  ·  {} in the {age} Age", count + 1, next.name())
                } else {
                    format!("New type  ·  {}/{goal} for {}", count + 1, next.name())
                })
            });
        let site = RoadSite {
            id: u64::MAX,
            owner: Some(owner),
            town_center: kind == BuildingType::TownCenter,
            x,
            z,
            footprint: def.footprint,
            finished: true,
            barrier: shared::Barrier::of(kind),
        };
        Some(Self {
            kind,
            city,
            growth,
            work: def.work.map(|w| econ.production(w, x, z, claims)),
            improvement: def
                .boost
                .zip(city)
                .map(|(boost, id)| econ.improved(boost, id)),
            road: roads.route(info, econ.world, fog, site),
        })
    }
}

#[derive(Default)]
pub(crate) struct Sector {
    pub assigned: u32,
    pub active: u32,
    pub slots: u32,
    pub now: u32,
    pub full: u32,
    pub boost: u32,
    pub boosted: u32,
    pub sites: u32,
}

pub(crate) struct Overview {
    pub rows: Vec<(ResourceType, Sector)>,
    pub size: CitySize,
    pub types: usize,
    pub suggestions: Vec<String>,
}

impl Overview {
    pub fn for_city(session: &SimSession, me: PlayerId, town: &EntitySnapshot) -> Option<Self> {
        if town.owner != Some(me)
            || town.entity_type != EntityType::Building(BuildingType::TownCenter)
            || town.construction.is_some()
            || town.assimilating.is_some()
        {
            return None;
        }
        let econ = Economy::new(session, me)?;
        let info = econ.info;
        let city = town.id;
        let size = info.city_size(city, Some(me));
        let types = info.city_types(city);
        let active = econ.active();
        let mut sectors =
            ResourceType::ALL.map(|resource| (resource, Sector::default(), 0u64, 0u64));
        // Group outlying workplaces with the city holding the land. They
        // generate income, but never count toward growth outside the circle.
        for (e, kind) in econ.buildings() {
            let Some(place) = &e.workplace else { continue };
            let [x, _, z] = e.position;
            if econ.city(x, z, false).or_else(|| econ.city(x, z, true)) != Some(city) {
                continue;
            }
            let Some(work) = info.building_def(kind).and_then(|def| def.work) else {
                continue;
            };
            let (_, row, now, full) = &mut sectors[place.resource as usize];
            let present = active.get(&e.id).copied().unwrap_or(0);
            row.assigned += place.workers;
            row.slots += place.slots;
            row.active += present;
            row.sites += 1;
            if place.city_boost > 0 {
                row.boosted += 1;
                row.boost = row.boost.max(place.city_boost);
            }
            *now += econ.milli(work, present, place.city_boost);
            *full += econ.milli(work, place.slots, place.city_boost);
        }
        let rows = sectors
            .into_iter()
            .filter(|(_, s, _, _)| s.sites > 0)
            .map(|(r, mut row, now, full)| {
                row.now = econ.minute(now);
                row.full = econ.minute(full);
                (r, row)
            })
            .collect();
        let mut suggestions = Vec::new();
        if size.next().is_some_and(|(_, _, goal)| types < goal) {
            // Examples of missing types, never a promise of room or money.
            for kind in [
                BuildingType::Farm,
                BuildingType::Library,
                BuildingType::Temple,
                BuildingType::Market,
                BuildingType::Granary,
                BuildingType::University,
                BuildingType::Barracks,
                BuildingType::Stable,
                BuildingType::LumberMill,
                BuildingType::Smelter,
                BuildingType::Castle,
            ] {
                let Some(def) = info.building_def(kind) else {
                    continue;
                };
                if def.required_age.as_deref().is_some_and(|age| {
                    !info
                        .tech_tree()
                        .age_reached(&econ.player.current_age.0, age)
                }) || info
                    .locked_because(kind, &econ.player.researched_techs)
                    .is_some()
                    || info.requires_first(kind, me, econ.world).is_some()
                    || econ.world.entities.iter().any(|e| {
                        e.owner == Some(me)
                            && e.entity_type == EntityType::Building(kind)
                            && econ.city(e.position[0], e.position[2], false) == Some(city)
                    })
                {
                    continue;
                }
                suggestions.push(def.name.clone());
                if suggestions.len() == 2 {
                    break;
                }
            }
        }
        Some(Self {
            rows,
            size,
            types,
            suggestions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::{scene_piece, scene_player};
    use crate::session::DEFAULT_SEED;
    use shared::{BuildingType::*, CitizenState, WorkplaceState};

    const ME: PlayerId = PlayerId(1);

    fn building(id: u64, kind: BuildingType, x: f32, z: f32) -> EntitySnapshot {
        scene_piece(EntityId(id), ME, EntityType::Building(kind), x, z)
    }

    fn fixture(age: &str, sites: Vec<EntitySnapshot>) -> SimSession {
        let mut session = SimSession {
            info: Some(MatchInfo::new(
                DEFAULT_SEED,
                &shared::SkirmishSetup {
                    map: shared::MapKind::Open,
                    ..default()
                },
                default(),
            )),
            ..default()
        };
        let mut world = WorldSnapshot::new(1);
        world.players.push(scene_player(ME, age));
        world.entities.push(building(1, TownCenter, 0., 0.));
        world.entities.extend(sites);
        session.show(world, true);
        session
    }

    fn workplace(
        id: u64,
        kind: BuildingType,
        x: f32,
        z: f32,
        resource: ResourceType,
        workers: u32,
        slots: u32,
    ) -> EntitySnapshot {
        let mut e = building(id, kind, x, z);
        e.workplace = Some(WorkplaceState {
            resource,
            workers,
            slots,
            city_boost: 0,
            nodes: vec![],
        });
        e
    }

    fn plan(session: &SimSession, kind: BuildingType) -> Forecast {
        Forecast::at(
            session,
            ME,
            kind,
            IVec2::new(18, 0),
            &[],
            None,
            &mut RoadPreview::default(),
        )
        .unwrap()
    }

    #[test]
    fn forecasts_the_completed_route_and_growth_without_changing_the_snapshot() {
        let mut session = fixture(
            "medieval_age",
            vec![
                building(2, Farm, -5., 0.),
                building(3, Library, 0., -6.),
                building(4, Market, 0., 5.),
                building(5, Barracks, 5., 0.),
            ],
        );
        let before = session.current.clone().unwrap();
        let f = plan(&session, Granary);
        assert_eq!(f.city, Some(EntityId(1)));
        assert!(f.growth.unwrap().contains("Large City on completion"));
        assert!(!f.road.path.is_empty());
        assert!(!f.road.ring.is_empty());
        assert!(plan(&session, Farm)
            .growth
            .unwrap()
            .contains("Already counted"));
        assert_eq!(session.current.as_ref(), Some(&before));
        let mut built = before;
        built.entities.push(building(6, Granary, 9., 0.));
        session.show(built, true);
        let info = session.info.as_ref().unwrap();
        assert_eq!(info.city_size(EntityId(1), Some(ME)), CitySize::Large);
        assert!(f.road.path.iter().all(|&(x, z)| info.roads().is_road(x, z)));
        for [(x, z), (nx, _)] in f.road.ring {
            assert!(info.roads().joined(x, z, x != nx));
        }
    }

    #[test]
    fn age_gates_and_construction_limit_growth_suggestions() {
        let mut foundation = building(6, Temple, 5., 6.);
        foundation.construction = Some(0.5);
        let session = fixture(
            "classical_age",
            vec![
                building(2, Farm, -5., 0.),
                building(3, Library, 0., -6.),
                building(4, Market, 0., 5.),
                building(5, Barracks, 5., 0.),
                foundation,
            ],
        );
        let text = plan(&session, Granary).growth.unwrap();
        assert!(text.contains("Medieval") && !text.contains("on completion"));
        let town = &session.current.as_ref().unwrap().entities[0];
        let report = Overview::for_city(&session, ME, town).unwrap();
        assert_eq!(report.types, 4);
        assert!(report
            .suggestions
            .iter()
            .all(|name| !["Farm", "Temple", "Library", "Market", "Barracks"]
                .contains(&name.as_str())));
        assert!(Overview::for_city(&session, PlayerId(2), town).is_none());
    }

    #[test]
    fn workers_in_transit_reserve_jobs_but_only_arrivals_earn_income() {
        let citizen = |id, activity| {
            let mut e = scene_piece(
                EntityId(id),
                ME,
                EntityType::Unit(UnitType::Citizen),
                -5.,
                0.,
            );
            e.citizen = Some(CitizenState {
                activity,
                building: Some(EntityId(2)),
                facing: None,
            });
            e
        };
        let mut scholar = scene_piece(EntityId(7), ME, EntityType::Unit(UnitType::Citizen), 0., 6.);
        scholar.vocation = Some(UnitType::Scholar);
        scholar.inside = Some(EntityId(4));
        let session = fixture(
            "medieval_age",
            vec![
                workplace(2, Farm, -5., 0., ResourceType::Food, 2, 2),
                workplace(3, Farm, -16., 0., ResourceType::Food, 0, 2),
                workplace(4, University, 0., 6., ResourceType::Knowledge, 1, 6),
                citizen(5, CitizenActivity::Working),
                citizen(6, CitizenActivity::ToWork),
                scholar,
            ],
        );
        let improvement = plan(&session, Granary).improvement.unwrap();
        assert_eq!(improvement.plots.len(), 1);
        assert_eq!((improvement.now, improvement.full), (7, 14));
        let town = &session.current.as_ref().unwrap().entities[0];
        let report = Overview::for_city(&session, ME, town).unwrap();
        let sector = |resource| &report.rows.iter().find(|(r, _)| *r == resource).unwrap().1;
        let f = sector(ResourceType::Food);
        assert_eq!(
            (f.active, f.assigned, f.slots, f.now, f.full),
            (1, 2, 4, 30, 120)
        );
        let u = sector(ResourceType::Knowledge);
        assert_eq!((u.active, u.now, u.full), (1, 12, 72));
    }

    #[test]
    fn refinery_covers_outlying_wells_but_they_do_not_advance_growth() {
        let session = fixture(
            "industrial_age",
            vec![
                workplace(2, OilWell, -16., 0., ResourceType::Oil, 0, 5),
                workplace(3, OilWell, -26., 0., ResourceType::Oil, 0, 5),
            ],
        );
        let b = plan(&session, Refinery).improvement.unwrap();
        assert_eq!(b.plots.len(), 1);
        assert_eq!(b.plots[0].0, Vec2::new(-16., 0.));
        assert!(b.full > 0 && b.now == 0);
        let f = Forecast::at(
            &session,
            ME,
            OilWell,
            IVec2::new(32, 0),
            &[],
            None,
            &mut RoadPreview::default(),
        )
        .unwrap();
        assert!(f.city.is_none() && f.growth.is_none());
    }

    #[test]
    fn second_miner_requires_an_actual_stand_and_bonus_truncates_per_tick() {
        let session = fixture("medieval_age", vec![building(2, Granary, 0., 6.)]);
        let farm = plan(&session, Farm).work.unwrap();
        assert_eq!((farm.slots, farm.per_minute, farm.boost), (2, 74, 25));
        let claim = |id, second| NodeClaim {
            node: EntityId(id),
            x: 10.,
            z: 2.,
            stand: (9., 1.),
            second,
        };
        let claims = [claim(20, None), claim(21, Some((10., 1.)))];
        let mine = Forecast::at(
            &session,
            ME,
            Mine,
            IVec2::new(18, 0),
            &claims,
            None,
            &mut RoadPreview::default(),
        )
        .unwrap()
        .work
        .unwrap();
        assert_eq!((mine.slots, mine.per_minute), (3, 54));
    }

    #[test]
    fn an_unseen_enemy_does_not_steer_the_route_and_scouting_invalidates_the_cache() {
        let mut session = fixture("medieval_age", vec![]);
        let mut fog = FogOfWar::new(30, default(), default());
        let mut cache = RoadPreview::default();
        let preview = |s: &SimSession, f: &FogOfWar, c: &mut RoadPreview| {
            Forecast::at(s, ME, Farm, IVec2::new(24, 0), &[], Some(f), c)
                .unwrap()
                .road
        };
        let clear = preview(&session, &fog, &mut cache);
        assert!(!clear.path.is_empty());
        let (x, z) = clear.path[clear.path.len() / 2];
        let mut enemy = building(2, Barracks, x as f32, z as f32);
        enemy.owner = Some(PlayerId(2));
        let mut world = session.current.clone().unwrap();
        world.entities.push(enemy);
        session.show(world, true);
        assert!(preview(&session, &fog, &mut cache) == clear);
        fog.reveal_all = true;
        let seen = preview(&session, &fog, &mut cache);
        assert!(!seen.path.contains(&(x, z)));
        assert!(seen != clear);
    }
}
