// fuzz-air: fuzz.rs with everybody in an age that has aircraft, many airfields, and raids, cover and calls home among the orders.
//   seed=1 count=40        the matches of these seeds, one after another; everything about a match follows from its seed
//   seconds=60             begin no new match after so long (send many short jobs side by side rather than one long one)
//   ticks=0                how long each is (0: by its seed, 3 to 40 minutes)
//   shrink=1               for the first of each kind of breach: the smallest set of orders that still brings it about
//   quiet=rule,rule        rules not to look at
//   say=1                  a line for every match
// Laid WITH="fuzz" (lay.sh adds the protocol crate and builds with overflow checks). A line BROKEN names the rule, the seed and the tick.
use protocol::delta;
use shared::*;
use sim::{CombatOrder, GameData, SavedEntity, SavedMatch, SimRuntime, Task, UnderConstruction};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

type P = (f32, f32);
type Breach = (&'static str, String);

thread_local! { static SAID: RefCell<String> = RefCell::default(); }

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }
    fn one_in(&mut self, n: usize) -> bool { self.below(n) == 0 }
    fn within(&mut self, reach: f32) -> f32 { ((self.next() >> 40) as f32 / 16_777_216.0 * 2.0 - 1.0) * reach }
    fn pick<T: Copy>(&mut self, all: &[T]) -> Option<T> { (!all.is_empty()).then(|| all[self.below(all.len())]) }
}

// ---- how a match is played -------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Mood { Flood(usize), Steady(usize), Quiet }

struct Hand { me: u8, from: u64, folly: usize, mood: Mood, until: u64, leaves: u64, resigns: u64, crowd: Vec<EntityId> }

struct Plan { setup: SkirmishSetup, ticks: u64, age: usize, hurry: bool, war: bool, every: u64, hands: Vec<Hand> }

fn plan(seed: u64, ticks: u64, data: &GameData) -> (Plan, Dice) {
    let mut d = Dice(seed.wrapping_mul(0x1000_0001_B3) ^ 0x5EED);
    const MAPS: [MapKind; 7] = [MapKind::Islands, MapKind::EastWest, MapKind::NorthSouth, MapKind::Riverlands, MapKind::InlandSea, MapKind::TwinBays, MapKind::Open];
    let players = [2, 2, 3, 3, 4, 4, 5, 6, 8][d.below(9)];
    let humans = (1 + d.below(4)).min(players);
    let ticks = if ticks > 0 { ticks } else { [3600, 6000, 9000, 12000, 18000, 24000, 48000][d.below(7)] };
    let ages = data.tech_tree.ages.len();
    let empires = data.empires.all_empires();
    let rulers = (0..humans).map(|_| {
        let empire = empires[d.below(empires.len())];
        let leaders = data.empires.get_leaders_for_empire(&empire.id);
        (!d.one_in(4) && !leaders.is_empty()).then(|| Ruler { empire: empire.id.clone(), leader: leaders[d.below(leaders.len())].id.clone() })
    }).collect();
    let setup = SkirmishSetup {
        map: MAPS[d.below(MAPS.len())], opening: d.pick(&Opening::ALL).unwrap(), ai_opponents: (players - humans) as u8, difficulty: d.pick(&AiDifficulty::ALL).unwrap(),
        extra_humans: (humans - 1) as u8, victory: d.pick(&VictoryCondition::ALL).unwrap(), rulers, requirements: d.one_in(4), goals: !d.one_in(3), fair_starts: !d.one_in(4),
    };
    let mut hands = vec![];
    for me in 1..=players as u8 {
        let computer = usize::from(me) > humans;
        if computer && !d.one_in(4) { continue }
        let from = if computer { d.below(ticks as usize / 2) as u64 } else { d.below(400) as u64 };
        let end = |d: &mut Dice, n| if d.one_in(n) { from + d.below(ticks as usize) as u64 } else { u64::MAX };
        hands.push(Hand { me, from, folly: [2, 4, 10, 30][d.below(4)], mood: Mood::Quiet, until: from, leaves: end(&mut d, 5), resigns: if computer { u64::MAX } else { end(&mut d, 4) }, crowd: vec![] });
    }
    // Sometimes two give up on the same tick.
    if d.one_in(12) { let when = hands.iter().map(|h| h.resigns).min().unwrap_or(u64::MAX); for h in &mut hands { if usize::from(h.me) <= humans { h.resigns = when; } } }
    let plan = Plan { setup, ticks, age: 5 + d.below(ages - 5), hurry: !d.one_in(8), war: d.one_in(2), every: [1, 5, 10, 20, 37][d.below(5)], hands };
    (plan, d)
}

/// The population cap that goes with an age, what was researched and what stands.
fn cap_of(data: &GameData, age: &str, techs: &[String], buildings: u32) -> u32 {
    let bonus: u32 = techs.iter().filter_map(|t| data.tech_tree.get_tech(t)).flat_map(|t| &t.effects).map(|e| if let Effect::PopulationCapBonus { amount } = e { *amount } else { 0 }).sum();
    data.tech_tree.get_age(age).map_or(0, |a| a.population_cap) + bonus + buildings
}

fn houses(data: &GameData, saved: &SavedMatch, player: PlayerId) -> u32 {
    saved.entities.iter().filter(|e| e.owner.as_ref().is_some_and(|o| o.player_id == player) && e.under_construction.is_none())
        .filter_map(|e| e.building.as_ref()).filter_map(|b| data.building_defs.for_type(b.building_type)).map(|d| d.population).sum()
}

/// Everybody at age number `age`, with all its Library research, and goods to go with it.
fn later(saved: &mut SavedMatch, data: &GameData, age: usize) {
    let mut ages: Vec<_> = data.tech_tree.ages.iter().collect(); ages.sort_by_key(|a| a.order);
    let to = ages[age.min(ages.len() - 1)];
    let techs: Vec<String> = data.tech_tree.techs.iter().filter(|t| t.researched_at == BuildingType::Library && data.tech_tree.age_of_tech(t).order <= to.order).map(|t| t.id.clone()).collect();
    let caps: Vec<u32> = saved.players.iter().map(|p| houses(data, saved, p.id)).collect();
    for (p, built) in saved.players.iter_mut().zip(caps) {
        if p.capital.is_none() { continue }
        p.current_age = AgeId::new(&to.id); p.researched_techs = techs.clone(); p.population_cap = cap_of(data, &to.id, &techs, built);
        p.resources = ResourceBundle::splat(4000);
    }
}

/// Goods for everyone, foundations a hammer blow from finished, and everything in training nearly out of the door.
fn hurry(saved: &mut SavedMatch) {
    for p in &mut saved.players { if p.playing() { for r in ResourceType::ALL { let has = p.resources.get(r).max(3000); p.resources.set(r, has); } } }
    for e in &mut saved.entities {
        if let Some(UnderConstruction { progress, total }) = &mut e.under_construction { *progress = (*progress).max(total.saturating_sub(300)); }
        if let Some(queue) = &mut e.queue { for item in &mut queue.items { item.ticks_remaining = item.ticks_remaining.min(3); } }
    }
}

/// War: armies grown several times over where they stand, and towns that hardly hold.
fn arm(saved: &mut SavedMatch, data: &GameData, map: &GameMap, d: &mut Dice) {
    let mut more: Vec<SavedEntity> = vec![];
    let towns: Vec<(PlayerId, P)> = saved.entities.iter().filter(|e| e.building.as_ref().is_some_and(|b| b.building_type == BuildingType::TownCenter)).filter_map(|e| Some((e.owner.as_ref()?.player_id, { let p = e.position?; (p.x, p.z) }))).collect();
    for e in &saved.entities {
        let (Some(unit), Some(owner), Some(at), None) = (&e.unit, &e.owner, e.position, &e.inside) else { continue };
        if !unit.unit_type.is_military() || unit.unit_type == UnitType::Squadron || !d.one_in(3) { continue }
        let domain = e.mobility.map_or(Domain::Land, |m| m.0);
        for _ in 0..1 + d.below(5) {
            saved.next_id += 1;
            // Beside its like, or right before somebody's town.
            let rival: Vec<P> = towns.iter().filter(|(p, _)| *p != owner.player_id).map(|(_, at)| *at).collect();
            let near = if d.one_in(3) { d.pick(&rival).map_or((at.x, at.z), |(x, z)| (x + d.within(12.0), z + d.within(12.0))) } else { (at.x + d.within(3.0), at.z + d.within(3.0)) };
            let (x, z) = map.nearest_for(domain, near.0, near.1, 6).unwrap_or((at.x, at.z));
            let mut position = at; position.x = x; position.z = z;
            more.push(SavedEntity { id: saved.next_id, position: Some(position), move_target: None, path: None, repath: None, path_due: None, garrisoning: None, facing: None, orders: None, rallying: None, ..e.clone() });
            if let Some(p) = saved.players.iter_mut().find(|p| p.id == owner.player_id) { p.population += data.unit_defs.for_type(unit.unit_type).map_or(1, |def| def.population); }
        }
    }
    saved.entities.extend(more);
    for e in &mut saved.entities {
        if e.building.as_ref().is_some_and(|b| b.building_type == BuildingType::TownCenter) && e.under_construction.is_none() && d.one_in(2) { if let Some(h) = &mut e.health { h.current = h.current.min(1 + d.below(60) as u32); } }
    }
}

// ---- the orders ------------------------------------------------------------------------------------------------------------------------------------

struct Ground { nodes: Vec<(EntityId, ResourceType, P)>, rares: Vec<EntityId>, occupants: Vec<Occupant>, techs: Vec<String>, ages: Vec<String> }

impl Ground {
    fn of(sim: &SimRuntime) -> Self {
        let thing = |at: [f32; 3], size, kind| Occupant { x: at[0], z: at[2], size, kind, owner: None, claimed: false };
        Self {
            occupants: sim.nodes().iter().map(|n| thing(n.position, n.resource.footprint(), OccupantKind::Resource(n.resource))).chain(sim.rares().iter().map(|r| thing(r.position, SITE_SIZE, OccupantKind::Rare))).collect(),
            nodes: sim.nodes().iter().map(|n| (n.id, n.resource, (n.position[0], n.position[2]))).collect(), rares: sim.rares().iter().map(|r| r.id).collect(),
            techs: sim.tech_tree().techs.iter().map(|t| t.id.clone()).collect(), ages: sim.tech_tree().ages.iter().map(|a| a.id.clone()).collect(),
        }
    }
}

/// What was, for orders that come too late: the dead, and places where something stood.
#[derive(Default)]
struct Past { dead: Vec<EntityId>, places: Vec<P>, said: Vec<GameCommand> }

struct View<'a> { sim: &'a SimRuntime, world: &'a WorldSnapshot, ground: &'a Ground, past: &'a Past, players: u8, occupants: Vec<Occupant>, folly: usize }

impl View<'_> {
    fn owned(&self, by: u8) -> impl Iterator<Item = &EntitySnapshot> { self.world.entities.iter().filter(move |e| e.owner == Some(PlayerId(by))) }
    fn units(&self, by: u8, wanted: impl Fn(UnitType) -> bool) -> Vec<&EntitySnapshot> { self.owned(by).filter(|e| matches!(e.entity_type, EntityType::Unit(u) if wanted(u))).collect() }
    fn buildings(&self, by: u8, wanted: impl Fn(BuildingType) -> bool) -> Vec<&EntitySnapshot> { self.owned(by).filter(|e| matches!(e.entity_type, EntityType::Building(b) if wanted(b))).collect() }
    fn anyone(&self, d: &mut Dice) -> u8 { 1 + d.below(usize::from(self.players)) as u8 }
    fn rival(&self, d: &mut Dice, me: u8) -> u8 { let other = self.anyone(d); if other == me { 1 + other % self.players } else { other } }
    fn foolish(&self, d: &mut Dice) -> bool { d.one_in(self.folly) }

    /// The very edge of the map, along all four sides and on the corners, a hair inside and a hair out.
    fn edge(&self, d: &mut Dice) -> P {
        let half = self.sim.map().half() as f32;
        let brink = |d: &mut Dice| { let far = d.pick(&[half, half - 0.5, half + 0.49, half - 1.0, half - 0.01, half + 0.5, half * 2.0, half - 3.0]).unwrap(); if d.one_in(2) { far } else { -far } };
        match d.below(3) { 0 => (brink(d), d.within(half)), 1 => (d.within(half), brink(d)), _ => (brink(d), brink(d)) }
    }

    fn place(&self, d: &mut Dice, me: u8) -> P {
        if self.foolish(d) {
            const ODD: [f32; 14] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN, 0.0, -0.0, f32::MIN_POSITIVE, 1.0e-45, 2_147_483_648.0, -2_147_483_648.0, 16_777_217.0, 0.5, -0.5];
            return match d.below(8) {
                0 => (d.pick(&ODD).unwrap(), d.within(200.0)),
                1 => (d.within(200.0), d.pick(&ODD).unwrap()),
                2 => (d.pick(&ODD).unwrap(), d.pick(&ODD).unwrap()),
                3 => d.pick(&self.past.places).unwrap_or((0.0, 0.0)),
                4 => (d.within(1.0e9), d.within(300.0)),
                _ => self.edge(d),
            };
        }
        let (near, reach) = match d.below(20) {
            0..=1 => return (d.within(256.0), d.within(256.0)),
            2 => return self.edge(d),
            3..=8 => (self.buildings(self.rival(d, me), |_| true), 10.0),
            9..=13 => (self.units(me, |_| true), 9.0),
            _ => (self.buildings(me, |_| true), 16.0),
        };
        let at = d.pick(&near).map_or([0.0; 3], |e| e.position);
        if d.one_in(8) { return (at[0], at[2]) }
        (at[0] + d.within(reach), at[2] + d.within(reach))
    }

    fn thing(&self, d: &mut Dice, me: u8) -> EntityId {
        let among = match d.below(24) {
            0 => return EntityId(d.next() % 6000), 1 => return d.pick(&[EntityId(0), EntityId(u64::MAX), EntityId(1), EntityId(u64::MAX - 1)]).unwrap(),
            2 => return EntityId(self.world.entities.last().map_or(1, |e| e.id.0) + d.below(4) as u64), // not born yet
            3 => return d.pick(&self.ground.nodes).map_or(EntityId(1), |n| n.0), 4 => return d.pick(&self.ground.rares).unwrap_or(EntityId(1)),
            5..=6 => return d.pick(&self.past.dead).unwrap_or(EntityId(2)),
            7..=11 => self.units(self.rival(d, me), |_| true), 12..=15 => self.buildings(self.rival(d, me), |_| true), 16..=18 => self.units(me, |_| true), _ => self.buildings(me, |_| true),
        };
        d.pick(&among).map_or(EntityId(0), |e| e.id)
    }

    fn crowd(&self, d: &mut Dice, me: u8, last: &[EntityId], wanted: impl Fn(UnitType) -> bool) -> Vec<EntityId> {
        if !last.is_empty() && d.one_in(4) { return last.to_vec() } // the same ones again
        let mut among = self.units(me, wanted);
        if among.is_empty() || d.one_in(8) { among = self.units(me, |_| true); }
        let most = [3, 6, 12, 40, 200][d.below(5)];
        let mut ids: Vec<EntityId> = if d.one_in(6) { among.iter().map(|e| e.id).collect() } else { (0..1 + d.below(most)).filter_map(|_| d.pick(&among)).map(|u| u.id).collect() };
        if !self.foolish(d) { ids.sort(); ids.dedup(); return ids }
        match d.below(8) {
            0 => ids.clear(),
            1 => ids.push(self.thing(d, me)),
            2 => ids.extend(ids.clone()),
            3 => ids = self.world.entities.iter().map(|e| e.id).collect(), // everything there is
            4 => ids = (0..1000).map(|_| self.thing(d, me)).collect(),
            5 => ids = vec![d.pick(&ids).unwrap_or(EntityId(3)); 600],
            6 => ids.extend(self.past.dead.iter().rev().take(5)),
            _ => ids.reverse(),
        }
        ids
    }

    fn building(&self, d: &mut Dice, me: u8, wanted: impl Fn(BuildingType) -> bool) -> EntityId {
        match d.pick(&self.buildings(me, wanted)) { Some(b) if !self.foolish(d) || d.one_in(2) => b.id, _ => self.thing(d, me) }
    }

    fn trains(&self, b: BuildingType) -> &[UnitType] { self.sim.building_def(b).map_or(&[], |def| &def.trains) }

    fn site(&self, d: &mut Dice, me: u8, kind: BuildingType) -> (i32, i32) {
        let steps = |(x, z): P| ((x * 2.0) as i32, (z * 2.0) as i32);
        if self.foolish(d) {
            const ODD: [i32; 9] = [i32::MIN, i32::MAX, i32::MIN + 1, 512, -512, 511, -511, 513, 1 << 30];
            return match d.below(3) { 0 => (d.pick(&ODD).unwrap(), d.pick(&ODD).unwrap()), 1 => (d.pick(&ODD).unwrap(), d.below(1024) as i32 - 512), _ => steps(self.place(d, me)) };
        }
        let Some(def) = self.sim.building_def(kind) else { return (0, 0) };
        let town = self.buildings(me, |_| true);
        let fits = |(x, z)| check_site(self.sim.map(), self.sim.territory(), PlayerId(me), def, x, z, &self.occupants).is_ok();
        // Beside what it stands on or at, if it stands on something.
        let wanted = match kind { BuildingType::LumberCamp => Some(ResourceType::Wood), BuildingType::Mine => Some(ResourceType::Stone), BuildingType::OilWell => Some(ResourceType::Oil), _ => None };
        let near: Vec<P> = wanted.map_or(vec![], |r| self.ground.nodes.iter().filter(|n| n.1 == r && self.sim.territory().owner_at(n.2 .0, n.2 .1) == Some(PlayerId(me))).map(|n| n.2).collect());
        for _ in 0..50 {
            let Some(at) = d.pick(&near).or_else(|| d.pick(&town).map(|b| (b.position[0], b.position[2]))) else { break };
            let reach = if near.is_empty() { 20.0 } else { 4.0 };
            let site = steps((at.0 + d.within(reach), at.1 + d.within(reach)));
            if fits(site) { return site }
        }
        steps(self.place(d, me))
    }

    fn tile(&self, d: &mut Dice, me: u8) -> [i32; 2] {
        if self.foolish(d) { const ODD: [i32; 8] = [i32::MIN, i32::MAX, 256, -256, 257, -257, 255, 1 << 24]; return [d.pick(&ODD).unwrap(), if d.one_in(2) { d.pick(&ODD).unwrap() } else { d.below(512) as i32 - 256 }] }
        let at = d.pick(&self.buildings(me, |b| b == BuildingType::TownCenter)).map_or([0.0; 3], |e| e.position);
        [(at[0] + d.within(26.0)) as i32, (at[2] + d.within(26.0)) as i32]
    }

    fn direction(&self, d: &mut Dice) -> Option<[f32; 2]> {
        match d.below(9) { 0..=4 => None, 5..=7 => Some([d.within(1.0), d.within(1.0)]), _ => Some([d.pick(&[f32::NAN, f32::INFINITY, 0.0, -0.0, f32::MAX, 1.0e-45]).unwrap(), d.pick(&[0.0, f32::NAN, f32::MAX, -1.0e-45, 1.0]).unwrap()]) }
    }

    fn order(&self, d: &mut Dice, hand: &Hand) -> GameCommand {
        let me = hand.me; let last = &hand.crowd[..];
        if self.foolish(d) && d.one_in(6) && !self.past.said.is_empty() { return self.past.said[d.below(self.past.said.len())].clone() } // something somebody said long ago
        let (target_x, target_z) = self.place(d, me); let any = |_: UnitType| true; let citizen = |u| u == UnitType::Citizen; let soldier = UnitType::is_military;
        let trainer = |b| !self.trains(b).is_empty(); let holder = |b| matches!(b, BuildingType::Castle | BuildingType::University);
        let kind = |d: &mut Dice| if d.one_in(3) { d.pick(&[BuildingType::Airfield, BuildingType::Airfield, BuildingType::Airfield, BuildingType::OilWell, BuildingType::AntiAirGun, BuildingType::TownCenter]).unwrap() } else { d.pick(&BuildingType::ALL).unwrap() };
        let field = |b| b == BuildingType::Airfield; let fields = |d: &mut Dice| -> Vec<EntityId> { let n = if self.foolish(d) { 400 } else { 1 + d.below(4) }; (0..n).map(|_| self.building(d, me, field)).collect() };
        // At something of a rival's, or at any place.
        let (raid_x, raid_z) = if d.one_in(3) { (target_x, target_z) } else { let near = self.buildings(self.rival(d, me), |_| true); d.pick(&near).map_or((target_x, target_z), |e| (e.position[0] + d.within(3.0), e.position[2] + d.within(3.0))) };
        let command = match d.below(310) {
            0..=9 => GameCommand::Move { entities: self.crowd(d, me, last, any), target_x, target_z, facing: self.direction(d) },
            10..=24 => GameCommand::Work { entities: self.crowd(d, me, last, citizen), building: self.building(d, me, |_| true) },
            25..=62 => { let building_type = kind(d); let (grid_x, grid_z) = self.site(d, me, building_type); GameCommand::Build { builders: self.crowd(d, me, last, citizen), building_type, grid_x, grid_z } }
            63..=92 => {
                let building = self.building(d, me, trainer);
                let trained = self.world.entities.iter().find(|e| e.id == building).and_then(|e| match e.entity_type { EntityType::Building(b) => d.pick(self.trains(b)), _ => None });
                let anything = d.pick(&UnitType::ALL).unwrap(); GameCommand::QueueUnit { building, unit_type: trained.filter(|_| !self.foolish(d)).unwrap_or(anything) }
            }
            93..=102 => {
                let odd = ["", "no such thing", "ages", "\u{0}", "zażółć gęślą"]; let among = if d.one_in(4) { &self.ground.ages } else { &self.ground.techs };
                GameCommand::ResearchTech { building: self.building(d, me, |_| true), tech_id: if d.one_in(30) { TechId::new(d.pick(&odd).unwrap()) } else { TechId::new(among[d.below(among.len())].clone()) } }
            }
            103..=106 => GameCommand::CancelProduction { building: self.building(d, me, trainer), queue_index: d.pick(&[0, 0, 0, 1, 2, 5, 9, 10, usize::MAX]).unwrap() },
            107..=110 => GameCommand::SetRally { building: self.building(d, me, trainer), rally: match d.below(4) { 0 => None, 1 => Some(RallyPoint::Building(self.thing(d, me))), _ => Some(RallyPoint::Ground { x: target_x, z: target_z }) } },
            111..=113 => GameCommand::Stop { entities: self.crowd(d, me, last, any) },
            114..=117 => { let fish: Vec<EntityId> = self.ground.nodes.iter().filter(|n| n.1 == ResourceType::Food).map(|n| n.0).collect(); GameCommand::Fish { boats: self.crowd(d, me, last, |u| u == UnitType::FishingBoat), node: if self.foolish(d) { self.thing(d, me) } else { d.pick(&fish).unwrap_or(EntityId(1)) } } }
            118..=121 => GameCommand::GrantResources { resources: if self.foolish(d) { d.pick(&[ResourceBundle::ZERO, ResourceBundle::splat(u32::MAX), ResourceBundle::splat(1)]).unwrap() } else { ResourceBundle::splat(1500) } },
            122..=123 => GameCommand::Explore { scouts: self.crowd(d, me, last, |u| u == UnitType::Scout) },
            124..=133 => { let rival = self.rival(d, me); GameCommand::Attack { entities: self.crowd(d, me, last, soldier), target: if d.one_in(2) { d.pick(&self.buildings(rival, |b| b == BuildingType::TownCenter)).map_or(EntityId(0), |e| e.id) } else { self.thing(d, me) } } }
            134..=145 => GameCommand::AttackMove { entities: self.crowd(d, me, last, soldier), target_x, target_z },
            146..=152 => GameCommand::Garrison { entities: self.crowd(d, me, last, any), building: self.building(d, me, holder) },
            153..=156 => GameCommand::Ungarrison { building: self.building(d, me, holder) },
            157..=159 => GameCommand::Trade { caravans: self.crowd(d, me, last, |u| u == UnitType::Caravan), to: self.building(d, me, |b| matches!(b, BuildingType::Market | BuildingType::TownCenter)) },
            160 => GameCommand::ReachAge { age: AgeId::new(self.ground.ages[d.below(self.ground.ages.len())].clone()) },
            161..=162 => GameCommand::Delete { entities: { let mut c = self.crowd(d, me, last, any); if !d.one_in(4) { c.truncate(4); } c } },
            163..=167 => GameCommand::Exchange { market: self.building(d, me, |b| b == BuildingType::Market), resource: d.pick(&ResourceType::ALL).unwrap(), deal: d.pick(&[Deal::Buy, Deal::Sell]).unwrap() },
            168..=171 => GameCommand::SetStance { entities: self.crowd(d, me, last, soldier), stance: d.pick(&Stance::ALL).unwrap() },
            172..=175 => GameCommand::Patrol { entities: self.crowd(d, me, last, soldier), target_x, target_z },
            176..=179 => GameCommand::Exploit { merchants: self.crowd(d, me, last, |u| u == UnitType::Merchant), site: d.pick(&self.ground.rares).unwrap_or(EntityId(1)) },
            180..=185 => GameCommand::BuildWall { builders: self.crowd(d, me, last, citizen), from: self.tile(d, me), to: self.tile(d, me) },
            186..=190 => { let sites: Vec<EntityId> = self.owned(me).filter(|e| e.construction.is_some()).map(|e| e.id).collect(); let n = [1, 1, 3, 20][d.below(4)]; GameCommand::CancelFoundation { sites: (0..n).map(|_| d.pick(&sites).filter(|_| !self.foolish(d)).unwrap_or_else(|| self.thing(d, me))).collect() } }
            191..=209 => { let order = self.waiting(d, me); GameCommand::Queue { units: self.crowd(d, me, last, any), order } }
            214..=259 => GameCommand::Raid { bases: fields(d), target_x: raid_x, target_z: raid_z, squadrons: d.pick(&[None, None, None, Some(0), Some(1), Some(2), Some(u32::MAX)]).unwrap() },
            260..=274 => GameCommand::Cover { bases: fields(d), target_x: raid_x, target_z: raid_z },
            275..=281 => GameCommand::Stop { entities: fields(d) },
            282..=305 => GameCommand::QueueUnit { building: self.building(d, me, field), unit_type: UnitType::Squadron },
            _ => GameCommand::UpgradeGate { gate: self.building(d, me, |b| b == BuildingType::Gate), upgrade: d.pick(&GateUpgrade::ALL).unwrap() },
        };
        command
    }

    fn waiting(&self, d: &mut Dice, me: u8) -> UnitOrder {
        let (x, z) = self.place(d, me); let id = self.thing(d, me);
        match d.below(13) {
            0..=1 => UnitOrder::Move { x, z, facing: self.direction(d) }, 2 => UnitOrder::AttackMove { x, z }, 3 => UnitOrder::Patrol { x, z }, 4 => UnitOrder::Attack(id),
            5 => UnitOrder::Work(self.building(d, me, |_| true)), 6 => UnitOrder::Garrison(self.building(d, me, |b| matches!(b, BuildingType::Castle | BuildingType::University))),
            7 => UnitOrder::Fish(d.pick(&self.ground.nodes).map_or(id, |n| n.0)), 8 => UnitOrder::Trade(self.building(d, me, |b| b == BuildingType::Market)), 9 => UnitOrder::Exploit(d.pick(&self.ground.rares).unwrap_or(id)), 10 => UnitOrder::Explore,
            11 => { let building_type = d.pick(&BuildingType::ALL).unwrap(); let (grid_x, grid_z) = self.site(d, me, building_type); UnitOrder::Build { building_type, grid_x, grid_z } }
            _ => UnitOrder::BuildWall { from: self.tile(d, me), to: self.tile(d, me) },
        }
    }
}

/// An order's name. A new sort of order doesn't compile until it is here: have `View::order` give it too.
fn name(c: &GameCommand) -> &'static str {
    use GameCommand::*;
    match c {
        Move { .. } => "Move", Work { .. } => "Work", Build { .. } => "Build", QueueUnit { .. } => "QueueUnit", ResearchTech { .. } => "ResearchTech", CancelProduction { .. } => "CancelProduction", SetRally { .. } => "SetRally", Stop { .. } => "Stop",
        Fish { .. } => "Fish", GrantResources { .. } => "GrantResources", Explore { .. } => "Explore", Attack { .. } => "Attack", AttackMove { .. } => "AttackMove", Garrison { .. } => "Garrison", Ungarrison { .. } => "Ungarrison", Trade { .. } => "Trade",
        ReachAge { .. } => "ReachAge", Delete { .. } => "Delete", Exchange { .. } => "Exchange", SetStance { .. } => "SetStance", Patrol { .. } => "Patrol", Exploit { .. } => "Exploit", BuildWall { .. } => "BuildWall", Resign => "Resign",
        UpgradeGate { .. } => "UpgradeGate", CancelFoundation { .. } => "CancelFoundation", Queue { .. } => "Queue", Raid { .. } => "Raid", Cover { .. } => "Cover",
    }
}

// ---- what must always hold -------------------------------------------------------------------------------------------------------------------------

/// What the checks remember from one time to the next.
#[derive(Default)]
struct Memory {
    /// Something that may last a moment but not for long: since when.
    since: BTreeMap<(&'static str, u64), u64>,
    seen: BTreeSet<(&'static str, u64)>,
    was: BTreeMap<u64, (P, Domain, bool, bool)>, // place, domain, inside, on terrain it may not cross
    at: u64,
    stock: BTreeMap<u8, ResourceBundle>,
    towns: BTreeMap<u8, usize>,
    out: BTreeMap<u8, ResourceBundle>,
    paid: bool,
}

impl Memory {
    /// True once `what` has gone on for `most` ticks.
    fn lasts(&mut self, what: &'static str, id: u64, now: u64, most: u64) -> bool { self.seen.insert((what, id)); now - *self.since.entry((what, id)).or_insert(now) >= most }
    fn sweep(&mut self) { let seen = std::mem::take(&mut self.seen); self.since.retain(|k, _| seen.contains(k)); }
}

/// The first float in `text` (RON) that is not a number or not finite, with what stands before it.
fn odd_float(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    for word in ["NaN", "inf"] {
        for (i, _) in text.match_indices(word) {
            let edge = |b: Option<&u8>| b.is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_' && *b != b'"');
            if edge(i.checked_sub(1).and_then(|j| bytes.get(j))) && edge(bytes.get(i + word.len())) { let from = text[..i].char_indices().rev().nth(120).map_or(0, |(j, _)| j); return Some(text[from..(i + 3).min(text.len())].to_string()) }
        }
    }
    None
}

fn look(saved: &SavedMatch, now: &WorldSnapshot, sim: &SimRuntime, data: &GameData, m: &mut Memory) -> Vec<Breach> {
    let mut out: Vec<Breach> = vec![]; let map = sim.map(); let half = map.half() as f32; let t = saved.tick;
    macro_rules! breach { ($rule:expr, $($say:tt)*) => { out.push(($rule, format!($($say)*))) } }
    let by_id: BTreeMap<u64, &SavedEntity> = saved.entities.iter().map(|e| (e.id, e)).collect();
    let nature: BTreeSet<u64> = sim.nodes().iter().map(|n| n.id.0).chain(sim.rares().iter().map(|r| r.id.0)).collect();
    for pair in saved.entities.windows(2) { if pair[0].id >= pair[1].id { breach!("ids", "{} and {} one after the other", pair[0].id, pair[1].id) } }
    if by_id.len() != now.entities.len() { breach!("ids", "{} things saved, {} in the snapshot", by_id.len(), now.entities.len()) }
    let owner = |e: &SavedEntity| e.owner.as_ref().map_or(0, |o| o.player_id.0);
    let kind = |e: &SavedEntity| e.building.as_ref().map(|b| b.building_type);
    let solid: Vec<(&SavedEntity, f32, f32, f32)> = saved.entities.iter().filter_map(|e| { let b = e.building.as_ref()?; let p = e.position?; Some((e, p.x, p.z, b.footprint as f32 / 2.0)) }).collect();
    let (mut slots, mut nets, mut camps, mut held): (BTreeSet<(u64, u32)>, BTreeSet<u64>, BTreeSet<(u64, u8)>, BTreeMap<u64, u32>) = Default::default();
    let mut people: BTreeMap<u8, u32> = BTreeMap::new(); let mut berths: BTreeMap<u64, u32> = BTreeMap::new();
    for e in &saved.entities {
        let say = || format!("{} {:?} of player {}", e.id, e.unit.as_ref().map(|u| format!("{:?}", u.unit_type)).or(kind(e).map(|k| format!("{k:?}"))), owner(e));
        if e.id > saved.next_id || nature.contains(&e.id) { breach!("ids", "{} has the id of something else ({} given out)", say(), saved.next_id) }
        let Some(p) = e.position else { breach!("ids", "{} is nowhere", say()); continue };
        if !(p.x.is_finite() && p.z.is_finite() && p.x.abs() <= half + 0.5 && p.z.abs() <= half + 0.5) { breach!("off the map", "{} at {}, {}", say(), p.x, p.z); continue }
        if e.health.as_ref().is_none_or(|h| h.current == 0 || h.current > h.max) { breach!("health", "{} has {:?}", say(), e.health) }
        let mine = |id: EntityId| by_id.get(&id.0).filter(|b| owner(b) == owner(e));
        if let Some(unit) = &e.unit {
            *people.entry(owner(e)).or_default() += data.unit_defs.for_tier(unit.unit_type, unit.tier).map_or(1, |def| def.population);
            let domain = e.mobility.map_or(Domain::Land, |m| m.0); let inside = e.inside.is_some(); let allowed = domain.allows(map, p.x, p.z);
            let before = m.was.get(&e.id).copied(); let dt = t - m.at;
            if !inside {
                // One left on the water when the last dockyard went stays there.
                let excused = before.is_some_and(|(_, d, _, wrong)| wrong || d != domain);
                if !allowed && !excused { breach!(if domain == Domain::Sea { "ship ashore" } else { "in the water" }, "{} at {:.2}, {:.2} ({domain:?}), was {before:?} {dt} ticks ago", say(), p.x, p.z) }
                if let Some(((x, z), _, false, _)) = before { let far = distance(x, z, p.x, p.z); if far > 4.0 + unit.move_speed * 2.5 * dt as f32 / 20.0 { breach!("jumped", "{} went {far:.1} tiles in {dt} ticks, from {x:.1}, {z:.1} to {:.1}, {:.1}", say(), p.x, p.z) } }
                let own = e.task.and_then(|t| t.building()).map_or(0, |b| b.0);
                if let Some((b, x, z, half)) = solid.iter().filter(|_| e.airborne.is_none()).find(|(b, x, z, half)| (p.x - x).abs() < half - 0.35 && (p.z - z).abs() < half - 0.35 && kind(b) != Some(BuildingType::Farm) && b.id != own && !(kind(b) == Some(BuildingType::Gate) && owner(b) == owner(e))) {
                    if m.lasts("inside a wall", e.id, t, 400) { breach!("in a building", "{} at {:.2}, {:.2} stands in {} {:?} at {x}, {z} (half {half}) since 20 seconds", say(), p.x, p.z, b.id, kind(b)) }
                }
            }
            m.was.insert(e.id, ((p.x, p.z), domain, inside, !allowed && !inside));
            if (unit.unit_type == UnitType::Squadron) != e.squadron.is_some() { breach!("squadron", "{} has {:?}", say(), e.squadron) }
            if let Some(s) = &e.squadron {
                let flies = e.airborne.is_some();
                if flies == inside { breach!("squadron", "{} flies {flies}, inside {inside}: {s:?}", say()) }
                if let Some(within) = &e.inside { if s.base != Some(within.0) || mine(within.0).is_none_or(|b| b.air_base.is_none()) { breach!("squadron", "{} is in {:?} and lives at {:?}", say(), within.0, s.base) } }
                if let Some(b) = s.base.filter(|b| mine(*b).is_some()) { *berths.entry(b.0).or_default() += 1; }
                if ((s.heading.0 * s.heading.0 + s.heading.1 * s.heading.1).sqrt() - 1.0).abs() > 0.001 { breach!("squadron", "{} heads {:?}", say(), s.heading) }
                if flies && !matches!(s.mission, sim::Mission::Cover { .. }) && m.lasts("a long flight", e.id, t, 2400) { breach!("a long flight", "{} at {:.1}, {:.1} for two minutes: {s:?}", say(), p.x, p.z) }
                if let (true, Some(foe)) = (flies, s.foe) { if by_id.get(&foe.0).is_some_and(|x| owner(x) == owner(e)) { breach!("after its own", "{} is after {}: {s:?}", say(), foe.0) } }
            }
            if unit.unit_type == UnitType::Scholar && !inside { breach!("scholar outside", "{}", say()) }
            if let Some(within) = &e.inside {
                *held.entry(within.0 .0).or_default() += 1;
                match mine(within.0) { Some(b) if b.building.is_some() && b.under_construction.is_none() => {} other => breach!("inside nothing", "{} is inside {} ({:?})", say(), within.0 .0, other.map(|b| b.id)) }
                if e.move_target.is_some() || e.path.is_some() || e.garrisoning.is_some() { if m.lasts("walks inside", e.id, t, 40) { breach!("walks inside", "{} is inside and walks: {:?} {:?} {:?}", say(), e.move_target, e.path, e.garrisoning) } }
            }
            if let Some(task) = &e.task {
                if let Some(b) = task.building() { if mine(b).is_none() && m.lasts("task", e.id, t, 40) { breach!("task for nothing", "{} has {:?}", say(), task) } }
                if let Task::Work { building, slot } = task.task {
                    let most = by_id.get(&building.0).and_then(|b| b.workplace.as_ref()).map_or(0, |w| w.slots);
                    if by_id.contains_key(&building.0) && slot >= most { breach!("work place", "{} has place {slot} of {most} in {}", say(), building.0) }
                    if !slots.insert((building.0, slot)) { breach!("work place", "{} shares place {slot} in {}", say(), building.0) }
                }
            }
            if let Some(node) = e.fisher.and_then(|f| f.node) { if !nets.insert(node.0) { breach!("nets", "{} shares fish site {}", say(), node.0) } }
            if let Some(c) = e.merchant { if let Some(site) = c.site { if !camps.insert((site.0, c.spot)) { breach!("camp", "{} shares spot {} at {}", say(), c.spot, site.0) } } }
            if let Some(tr) = e.trader { for post in [tr.home, tr.away].into_iter().flatten() { if mine(post).is_none() && m.lasts("trade", e.id, t, 60) { breach!("trade with nobody", "{} {tr:?}", say()) } } }
            if let Some(c) = &e.combatant {
                if let Some(flak) = c.flak { if by_id.get(&flak.0).is_none_or(|x| owner(x) == owner(e) || x.airborne.is_none()) && m.lasts("flak", e.id, t, 60) { breach!("shoots at nobody up there", "{} inside {:?} {c:?}", say(), e.inside) } }
                if let Some(target) = c.target { if by_id.get(&target.0).is_none_or(|x| owner(x) == owner(e)) && m.lasts("target", e.id, t, 60) { breach!("fights nobody", "{} {c:?}", say()) } }
                if let CombatOrder::Attack(target) = c.order { if !by_id.contains_key(&target.0) && m.lasts("order", e.id, t, 60) { breach!("fights nobody", "{} {c:?}", say()) } }
            }
            if let Some(g) = &e.garrisoning { if mine(g.0).is_none() && m.lasts("garrisoning", e.id, t, 40) { breach!("goes nowhere", "{} into {:?}", say(), g) } }
            if let Some(o) = &e.orders { if o.0.is_empty() || o.0.len() > MOST_WAITING { breach!("waiting orders", "{} has {}", say(), o.0.len()) } }
            for (x, z) in e.path.iter().flat_map(|p| &p.waypoints).copied().chain(e.move_target.iter().map(|g| (g.x, g.z))) { if x.abs() > half + 0.5 || z.abs() > half + 0.5 { breach!("goes off the map", "{} to {x}, {z}", say()) } }
        }
        if let (Some(b), Some(def)) = (&e.building, kind(e).and_then(|k| data.building_defs.for_type(k))) {
            if let Some((o, ..)) = solid.iter().find(|(o, x, z, half)| o.id < e.id && (p.x - x).abs() < half + b.footprint as f32 / 2.0 - 0.01 && (p.z - z).abs() < half + b.footprint as f32 / 2.0 - 0.01) { breach!("one on another", "{} on {} {:?}", say(), o.id, kind(o)) }
            if footprint_tiles(b.footprint, p.x, p.z).any(|(x, z)| !map.is_land(x as f32, z as f32)) { breach!("built on water", "{} at {}, {}", say(), p.x, p.z) }
            if let Some(site) = &e.under_construction { if site.progress > site.total { breach!("progress", "{} {site:?}", say()) } }
            if let Some(q) = &e.queue {
                if q.items.len() > q.max_size { breach!("queue", "{} holds {} of {}", say(), q.items.len(), q.max_size) }
                if !q.items.is_empty() && (e.under_construction.is_some() || e.assimilating.is_some()) { breach!("queue", "{} works though it is not ready", say()) }
                for item in &q.items { match &item.kind {
                    QueueKind::Unit(u) => if !def.trains.contains(u) { breach!("queue", "{} trains {u:?}", say()) },
                    QueueKind::Research(id) => { let done = saved.players.iter().find(|p| p.id.0 == owner(e)).is_some_and(|p| p.researched_techs.contains(id)); if done || data.tech_tree.researched_at(id) != Some(def.building_type) { breach!("queue", "{} researches {id} (done: {done})", say()) } }
                } }
            }
            if let Some(w) = &e.workplace { for claim in &w.nodes { if !nature.contains(&claim.node.0) { breach!("claims", "{} claims {:?}", say(), claim.node) } } }
            if let Some(target) = e.tower.and_then(|t| t.target) { if !by_id.contains_key(&target.0) && m.lasts("tower", e.id, t, 60) { breach!("fights nobody", "{} shoots at {target:?}", say()) } }
        }
    }
    for (id, n) in berths { if n > 3 { breach!("squadron", "{n} live at {id}") } }
    for (id, n) in held { if let Some(def) = by_id.get(&id).and_then(|b| kind(b)).and_then(|k| data.building_defs.for_type(k)) { let most = def.garrison.as_ref().map_or(def.work_inside().map_or(def.squadrons, |w| w.slots), |g| g.capacity); if n > most { breach!("too full", "{id} {:?} holds {n} of {most}", def.building_type) } } }
    let mut wonders: BTreeMap<String, u32> = BTreeMap::new(); let mut claims: BTreeMap<u64, u64> = BTreeMap::new();
    for e in &saved.entities { if kind(e).is_some_and(|k| k.is_wonder()) && e.under_construction.is_none() { *wonders.entry(format!("{:?}", kind(e).unwrap())).or_default() += 1; }
        for claim in e.workplace.iter().flat_map(|w| &w.nodes) { if let Some(other) = claims.insert(claim.node.0, e.id) { breach!("claims", "{} and {other} both claim {:?}", e.id, claim.node) } } }
    for (k, n) in wonders { if n > 1 { breach!("wonders", "{n} of {k}") } }
    let mut research: BTreeSet<(u8, String)> = BTreeSet::new();
    for e in &saved.entities { for item in e.queue.iter().flat_map(|q| &q.items) { if let QueueKind::Research(id) = &item.kind { if !research.insert((owner(e), id.clone())) { breach!("queue", "player {} researches {id} twice", owner(e)) } } } }
    let entrants = saved.players.iter().filter(|p| p.capital.is_some()).count(); let standing: Vec<_> = saved.players.iter().filter(|p| p.capital.is_some() && p.playing()).collect();
    if entrants >= 2 && standing.len() == 1 && standing[0].status != PlayerStatus::Won { breach!("no winner", "player {} is the last and has not won", standing[0].id.0) }
    if saved.players.iter().filter(|p| p.status == PlayerStatus::Won).count() > 1 { breach!("two winners", "{:?}", saved.players.iter().map(|p| p.status).collect::<Vec<_>>()) }
    for p in &saved.players {
        let id = p.id.0; let n = people.get(&id).copied().unwrap_or(0);
        if n != p.population { breach!("population", "player {id} counts {}, and {n} are there", p.population) }
        let towns = saved.entities.iter().filter(|e| owner(e) == id && kind(e) == Some(BuildingType::TownCenter) && e.under_construction.is_none()).count();
        if p.playing() && p.capital.is_some() {
            let cap = cap_of(data, &p.current_age.0, &p.researched_techs, houses(data, saved, p.id));
            if cap != p.population_cap { breach!("population cap", "player {id} has {}, and {cap} is right", p.population_cap) }
            // Nobody can put out a player without a city once none of theirs is settling in elsewhere.
            let back = saved.entities.iter().any(|e| kind(e) == Some(BuildingType::TownCenter) && e.assimilating.as_ref().is_some_and(|a| a.from == p.id));
            if towns == 0 && !back && p.status == PlayerStatus::Playing && m.lasts("no city", u64::from(id), t, 1300) { breach!("left in without a city", "player {id} has no city for over a minute, none that could come back, and is still in ({:?})", saved.setup.victory) }
        }
        for r in ResourceType::ALL {
            let (has, most) = (p.resources.get(r), p.storage.get(r)); let had = m.stock.get(&id).map_or(has, |s| s.get(r));
            if has > 2_000_000_000 && !m.paid { breach!("stock", "player {id} has {has} {r:?}, had {had}") }
            if has > most && has > had && !m.paid && p.goals.is_empty() && m.towns.get(&id) == Some(&towns) && p.playing() { breach!("over the store", "player {id} has {has} {r:?}, had {had}, room for {most}") }
        }
        if !p.playing() {
            let left: Vec<u64> = saved.entities.iter().filter(|e| owner(e) == id).map(|e| e.id).collect();
            if !left.is_empty() { breach!("out but there", "player {id} is out and owns {left:?}") }
            if let Some(then) = m.out.get(&id) { if *then != p.resources { breach!("out but there", "player {id} is out, had {then:?} and has {:?}", p.resources) } }
            m.out.insert(id, p.resources);
        }
        m.stock.insert(id, p.resources); m.towns.insert(id, towns);
    }
    for e in &saved.entities { if !saved.players.iter().any(|p| p.id.0 == owner(e)) { breach!("whose", "{} belongs to {}", e.id, owner(e)) } }
    m.was.retain(|id, _| by_id.contains_key(id)); m.at = t; m.paid = false; m.sweep();
    out
}

// ---- playing one ------------------------------------------------------------------------------------------------------------------------------------

/// A breach, with a state shortly before it and every order since.
struct Case { rule: &'static str, what: String, tick: u64, from: SavedMatch, orders: Vec<StampedCommand>, copied: Option<u64> }

#[derive(Default)]
struct Tally { ticks: u64, matches: u64, saves: u64, broken: u64, most: usize, orders: BTreeMap<&'static str, u64>, kinds: BTreeMap<String, u64>, wins: BTreeMap<String, u64>, taken: u64, out: u64 }

fn hash(sim: &SimRuntime) -> u64 { sim.get_snapshot().map_or(0, |s| s.compute_hash()) }

fn differ(a: &WorldSnapshot, b: &WorldSnapshot) -> String {
    let lines = |w: &WorldSnapshot| -> Vec<String> { w.players.iter().map(|p| format!("{p:?}")).chain(w.entities.iter().map(|e| format!("{e:?}"))).chain([format!("digest {} market {:?} waiting {:?}", w.sim_digest, w.market, w.waiting)]).collect() };
    let (a, b) = (lines(a), lines(b)); a.iter().zip(&b).find(|(x, y)| x != y).map_or_else(|| format!("{} things and {}", a.len(), b.len()), |(x, y)| format!("{x} | {y}"))
}

fn reread(sim: &mut SimRuntime) -> Result<SavedMatch, String> {
    let text = ron::to_string(&sim.save().ok_or("nothing to save")?).map_err(|e| e.to_string())?; ron::from_str(&text).map_err(|e| e.to_string())
}

/// Everything that can go wrong in one tick of a match and its copy, given what is told them.
fn tick(sim: &mut SimRuntime, copy: &mut Option<SimRuntime>, client: &mut WorldSnapshot, before: &mut WorldSnapshot, data: &GameData, m: &mut Memory, check: bool, quiet: &BTreeSet<String>) -> Vec<Breach> {
    let stepped = catch_unwind(AssertUnwindSafe(|| { sim.step(); if let Some(c) = copy { c.step(); } }));
    if stepped.is_err() { return vec![("panic", SAID.with_borrow(Clone::clone))] }
    let mut out = vec![]; let now = sim.get_snapshot().unwrap().clone(); let right = now.compute_hash();
    if let Some(c) = copy { if hash(c) != right { out.push(("a copy differs", differ(&now, c.get_snapshot().unwrap()))); } }
    let sent = protocol::encode(&delta::diff(before, &now));
    match protocol::decode(&sent) { Ok(change) => delta::apply(client, change), Err(e) => out.push(("online", format!("the changes don't arrive: {e}"))) }
    if client.compute_hash() != right { out.push(("online", differ(&now, client))); }
    if check {
        if *client != now { out.push(("online", differ(&now, client))); }
        let looked = catch_unwind(AssertUnwindSafe(|| {
            let saved = sim.save().unwrap(); let mut out = look(&saved, &now, sim, data, m);
            let text = ron::to_string(&saved).unwrap(); if let Some(odd) = odd_float(&text) { out.push(("not a number", odd)); }
            out
        }));
        match looked { Ok(found) => out.extend(found), Err(_) => out.push(("panic", format!("while looking: {}", SAID.with_borrow(Clone::clone)))) }
    }
    *before = now; out.retain(|(rule, _)| !quiet.contains(*rule)); out
}

fn play(seed: u64, ticks: u64, quiet: &BTreeSet<String>, data: &GameData, tally: &mut Tally) -> (Vec<Case>, String) {
    let (mut plan, mut d) = plan(seed, ticks, data); let mut cases: Vec<Case> = vec![]; let mut quiet = quiet.clone();
    let about = format!("{:?} players {} of them people {} {:?} {:?} age {} hurry {} war {} ticks {} every {}", plan.setup.map, plan.setup.player_count(), plan.setup.human_count(), plan.setup.victory, plan.setup.difficulty, plan.age, plan.hurry, plan.war, plan.ticks, plan.every);
    let (mut sim, _) = SimRuntime::start_match(20, seed, &plan.setup); sim.capture_snapshot(); let ground = Ground::of(&sim);
    let half = plan.setup.player_count();
    macro_rules! anew { ($edit:expr) => {{ let mut s = reread(&mut sim).expect("a save"); $edit(&mut s); sim = SimRuntime::restore(&s).expect("restored"); s }} }
    let mut from = anew!(|s: &mut SavedMatch| if plan.age > 0 { later(s, data, plan.age) });
    let mut copy = Some(SimRuntime::restore(&from).expect("restored")); let mut copied = None;
    let mut before = sim.get_snapshot().unwrap().clone(); let mut client = before.clone(); let mut m = Memory::default(); let mut past = Past::default();
    let mut orders: Vec<StampedCommand> = vec![]; let mut sequence = 0u64; let mut held: BTreeMap<u8, usize> = BTreeMap::new(); let mut won: Option<u64> = None;
    while sim.current_tick() < plan.ticks {
        let now = sim.current_tick();
        // Now and then the world is given a push, and the match goes on from there.
        if now > 0 && now % 700 == 0 && (plan.hurry || plan.war) {
            let map = sim.map().clone(); let war = plan.war && d.one_in(3) && before.entities.len() < 1200;
            from = anew!(|s: &mut SavedMatch| { if plan.hurry { hurry(s) } if war { arm(s, data, &map, &mut d) } });
            copy = Some(SimRuntime::restore(&from).expect("restored")); copied = None; orders.clear(); before = sim.get_snapshot().unwrap().clone(); client = before.clone(); m.stock.clear(); m.was.clear(); m.at = now; m.paid = true;
        } else if now % 700 == 350 { from = reread(&mut sim).expect("a save"); orders.retain(|o| o.tick > now); from.commands.clear(); }
        // The copy is saved and carried on from there.
        if d.one_in(400) {
            match catch_unwind(AssertUnwindSafe(|| reread(copy.as_mut().unwrap()).and_then(|s| SimRuntime::restore(&s).map_err(|e| e.to_string())))) {
                Ok(Ok(back)) => { copy = Some(back); copied = Some(now); tally.saves += 1 }
                other => { cases.push(Case { rule: "save", what: match other { Ok(Err(e)) => e, _ => SAID.with_borrow(Clone::clone) }, tick: now, from: from.clone(), orders: orders.clone(), copied: Some(now) }); break }
            }
        }
        let mut given: Vec<(u8, GameCommand)> = vec![];
        let busy = plan.hands.iter().any(|h| now >= h.from && now < h.leaves && !matches!(h.mood, Mood::Quiet) || now >= h.until);
        if busy {
            let standing = before.entities.iter().filter_map(|e| match e.entity_type { EntityType::Building(kind) => Some(Occupant { x: e.position[0], z: e.position[2], size: sim.building_def(kind)?.footprint, kind: OccupantKind::Building(kind), owner: e.owner, claimed: false }), _ => None });
            let mut view = View { occupants: standing.chain(ground.occupants.iter().copied()).collect(), sim: &sim, world: &before, ground: &ground, past: &past, players: half, folly: 10 };
            for h in &mut plan.hands {
                if now < h.from { continue }
                if now == h.resigns { given.push((h.me, GameCommand::Resign)); }
                if now >= h.leaves { continue }
                if now >= h.until { h.mood = match d.below(8) { 0 => Mood::Flood(5 + d.below(40)), 1..=5 => Mood::Steady(1 + d.below(30)), _ => Mood::Quiet }; h.until = now + 1 + d.below(match h.mood { Mood::Flood(_) => 30, Mood::Steady(_) => 1200, Mood::Quiet => 1500 }) as u64; }
                let n = match h.mood { Mood::Flood(n) => n, Mood::Steady(k) => if d.one_in(k) { 1 + d.below(3) } else { 0 }, Mood::Quiet => 0 };
                view.folly = h.folly;
                for _ in 0..n { let c = view.order(&mut d, h); if let Some(ids) = c.redirects() { if ids.len() < 60 { h.crowd = ids.to_vec(); } } given.push((h.me, c)); }
            }
        }
        for (me, command) in given {
            *tally.orders.entry(name(&command)).or_default() += 1;
            if matches!(command, GameCommand::GrantResources { .. } | GameCommand::ReachAge { .. } | GameCommand::CancelProduction { .. }) { m.paid = true; }
            if past.said.len() < 400 { past.said.push(command.clone()); } else { let i = d.below(400); past.said[i] = command.clone(); }
            sequence += 1;
            let tick = match d.below(60) { 0 => now + 1 + d.below(60) as u64, 1 => now.saturating_sub(d.below(4) as u64), _ => now + 1 };
            // Over the wire and back, as online.
            let command = match protocol::decode::<GameCommand>(&protocol::encode(&command)) { Ok(c) => c, Err(e) => { cases.push(Case { rule: "online", what: format!("{command:?} doesn't arrive: {e}"), tick: now, from: from.clone(), orders: vec![], copied: None }); continue } };
            let stamped = StampedCommand::new(tick, PlayerId(me), if d.one_in(60) { 7 } else { sequence }, command);
            orders.push(stamped.clone()); sim.enqueue_commands(vec![stamped.clone()]); copy.as_mut().unwrap().enqueue_commands(vec![stamped]);
        }
        let check = (now + 1) % plan.every == 0;
        let old = check.then(|| before.entities.iter().map(|e| (e.id, (e.position[0], e.position[2]))).collect::<Vec<_>>());
        let found = tick(&mut sim, &mut copy, &mut client, &mut before, data, &mut m, check, &quiet); let now = now + 1;
        if let Some(old) = old { let there: BTreeSet<EntityId> = before.entities.iter().map(|e| e.id).collect(); for (id, at) in old { if !there.contains(&id) { past.dead.push(id); past.places.push(at); } } let extra = past.dead.len().saturating_sub(300); past.dead.drain(..extra); let extra = past.places.len().saturating_sub(300); past.places.drain(..extra); }
        let over = found.iter().any(|(rule, _)| matches!(*rule, "panic" | "a copy differs" | "online"));
        for (rule, what) in found { if quiet.insert(rule.to_string()) { cases.push(Case { rule, what, tick: now, from: from.clone(), orders: orders.clone(), copied }); } }
        if over { break }
        if check {
            tally.most = tally.most.max(before.entities.len());
            for p in &before.players { let n = before.entities.iter().filter(|e| e.owner == Some(p.id) && e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.assimilating.is_some()).count(); let had = held.insert(p.id.0, n).unwrap_or(0); if n > had { tally.taken += (n - had) as u64; } }
        }
        if won.is_none() && before.players.iter().any(|p| p.status == PlayerStatus::Won) { won = Some(now); *tally.wins.entry(format!("{:?}", plan.setup.victory)).or_default() += 1; }
        if won.is_some_and(|t| now > t + 1200) { break } // it goes on for a minute
    }
    for e in &before.entities { *tally.kinds.entry(format!("{:?}", e.entity_type)).or_default() += 1; }
    tally.out += before.players.iter().filter(|p| p.status == PlayerStatus::Defeated).count() as u64;
    tally.ticks += sim.current_tick(); tally.matches += 1; tally.broken += cases.len() as u64;
    (cases, format!("{about} | ended at {} with {} things, {}", sim.current_tick(), before.entities.len(), before.players.iter().map(|p| format!("p{} {:?} {:?} pop {}", p.id.0, p.status, p.current_age.0, p.population)).collect::<Vec<_>>().join(", ")))
}

/// Whether the same rule is broken when only `orders` are given from the state before.
fn again(case: &Case, orders: &[StampedCommand], data: &GameData) -> Option<(u64, String)> {
    let mut from = case.from.clone(); from.commands.clear();
    let mut sim = SimRuntime::restore(&from).ok()?; sim.enqueue_commands(orders.to_vec());
    let mut copy = None; let (mut before, mut m) = (sim.get_snapshot()?.clone(), Memory::default()); let mut client = before.clone(); m.at = from.tick; m.paid = true;
    let quiet = BTreeSet::new(); let copied = case.copied.filter(|t| *t > from.tick);
    if matches!(case.rule, "a copy differs") { let mut c = SimRuntime::restore(&from).ok()?; c.enqueue_commands(orders.to_vec()); copy = Some(c); }
    while sim.current_tick() < case.tick + 3 {
        let now = sim.current_tick();
        if copied == Some(now) && copy.is_some() { let s = reread(copy.as_mut()?).ok()?; copy = Some(SimRuntime::restore(&s).ok()?); }
        let near = !matches!(case.rule, "panic" | "a copy differs") && (now + 1) % 5 == 0 || now + 4 >= case.tick;
        if let Some((_, what)) = tick(&mut sim, &mut copy, &mut client, &mut before, data, &mut m, near, &quiet).into_iter().find(|(rule, _)| *rule == case.rule) { return Some((now + 1, what)) }
    }
    None
}

/// Take away orders, and names from their lists, as long as the rule is still broken.
fn smallest(case: &Case, data: &GameData, seconds: u64) -> Option<(Vec<StampedCommand>, u64, String)> {
    let began = std::time::Instant::now(); let late = || began.elapsed().as_secs() > seconds;
    let mut left: Vec<StampedCommand> = case.orders.iter().filter(|o| o.tick > case.from.tick && o.tick <= case.tick).cloned().collect();
    let mut last = again(case, &left, data)?;
    if let Some(got) = again(case, &[], data) { return Some((vec![], got.0, got.1)) }
    let mut size = left.len().div_ceil(2);
    while size >= 1 && !left.is_empty() && !late() {
        let mut i = 0; let mut less = false;
        while i < left.len() && !late() {
            let mut fewer = left.clone(); fewer.drain(i..(i + size).min(left.len()));
            if let Some(got) = again(case, &fewer, data) { left = fewer; last = got; less = true } else { i += size }
        }
        if size == 1 && !less { break }
        size = if size == 1 { 1 } else { size.div_ceil(2) };
    }
    for i in 0..left.len() { loop {
        let ids = match &left[i].command { GameCommand::Queue { units, .. } => units.clone(), GameCommand::Delete { entities } | GameCommand::SetStance { entities, .. } => entities.clone(), GameCommand::CancelFoundation { sites } => sites.clone(), GameCommand::Raid { bases, .. } | GameCommand::Cover { bases, .. } => bases.clone(), c => c.redirects().map(<[EntityId]>::to_vec).unwrap_or_default() };
        if ids.len() < 2 || late() { break }
        let mid = ids.len() / 2;
        let Some((fewer, got)) = [&ids[..mid], &ids[mid..]].into_iter().find_map(|half| { let mut f = left.clone(); with(&mut f[i].command, half.to_vec()); again(case, &f, data).map(|got| (f, got)) }) else { break };
        left = fewer; last = got;
    } }
    Some((left, last.0, last.1))
}

fn with(c: &mut GameCommand, ids: Vec<EntityId>) {
    use GameCommand::*;
    match c {
        Move { entities, .. } | Work { entities, .. } | Stop { entities } | Attack { entities, .. } | AttackMove { entities, .. } | Garrison { entities, .. } | Delete { entities } | SetStance { entities, .. } | Patrol { entities, .. } => *entities = ids,
        Build { builders, .. } | BuildWall { builders, .. } => *builders = ids, Fish { boats, .. } => *boats = ids, Explore { scouts } => *scouts = ids, Trade { caravans, .. } => *caravans = ids, Exploit { merchants, .. } => *merchants = ids,
        Queue { units, .. } => *units = ids, CancelFoundation { sites } => *sites = ids, Raid { bases, .. } | Cover { bases, .. } => *bases = ids,
        _ => {}
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let quiet: BTreeSet<String> = opt("quiet", "").split(',').filter(|s| !s.is_empty()).map(|s| s.replace('_', " ")).collect();
    std::panic::set_hook(Box::new(|p| {
        let trace = std::backtrace::Backtrace::force_capture().to_string(); let lines: Vec<&str> = trace.lines().map(str::trim).collect();
        let ours: Vec<String> = lines.windows(2).filter(|w| w[0].contains("sim::") || w[0].contains("shared::") || w[0].contains("protocol::")).take(10).map(|w| format!("{} {}", w[0].split_once(": ").map_or(w[0], |x| x.1), w[1].rsplit("-src/").next().unwrap_or(""))).collect();
        let said = p.payload().downcast_ref::<&str>().map(|s| s.to_string()).or(p.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        // The first panic counts: the schedule adds one of its own on the way out.
        let place = p.location().map_or(String::new(), |l| format!("{}:{}", l.file().rsplit("-src/").next().unwrap_or(""), l.line()));
        SAID.set(format!("{said} at {place} | {}", ours.join(" < ")));
    }));
    let data = GameData::default(); let mut tally = Tally::default(); let began = std::time::Instant::now(); let mut shrunk: BTreeMap<&'static str, u32> = BTreeMap::new();
    let (first, count, ticks, seconds) = (num("seed", "1"), num("count", "40"), num("ticks", "0"), num("seconds", "60"));
    for seed in first..first + count {
        if began.elapsed().as_secs() > seconds { break }
        let (cases, about) = match catch_unwind(AssertUnwindSafe(|| play(seed, ticks, &quiet, &data, &mut tally))) { Ok(x) => x, Err(_) => { println!("BROKEN outside | seed {seed} | {}", SAID.with_borrow(Clone::clone)); continue } };
        if opt("say", "1") == "1" { println!("MATCH {seed} {about}"); }
        for case in &cases {
            println!("BROKEN {} | seed {seed} tick {} | {}", case.rule, case.tick, case.what.chars().take(1500).collect::<String>());
            let n = shrunk.entry(case.rule).or_default(); if num("shrink", "1") == 0 || *n >= 1 || began.elapsed().as_secs() > seconds + 60 { continue } *n += 1;
            match catch_unwind(AssertUnwindSafe(|| smallest(case, &data, 25))) {
                Ok(Some((orders, tick, what))) => { println!("SMALLEST {} | seed {seed} from tick {} to {tick}, {} orders of {} | {}", case.rule, case.from.tick, orders.len(), case.orders.len(), what.chars().take(1500).collect::<String>()); for o in orders.iter().take(12) { println!("   tick {} player {} {:?}", o.tick, o.player_id.0, o.command); } }
                Ok(None) => println!("SMALLEST {} | seed {seed}: not from tick {} alone", case.rule, case.from.tick), Err(_) => println!("SMALLEST {} | seed {seed}: broke while looking: {}", case.rule, SAID.with_borrow(Clone::clone)),
            }
        }
    }
    println!("PLAYED {} ticks in {} matches, {} saves, {} breaches, most things {}, cities taken {}, players out {}, won {:?}, {} s", tally.ticks, tally.matches, tally.saves, tally.broken, tally.most, tally.taken, tally.out, tally.wins, began.elapsed().as_secs());
    println!("ORDERS {}", tally.orders.iter().map(|(k, n)| format!("{k}:{n}")).collect::<Vec<_>>().join(" "));
    println!("KINDS {}", tally.kinds.iter().map(|(k, n)| format!("{k}:{n}")).collect::<Vec<_>>().join(" "));
    println!("END fuzz {first} {count}");
}
