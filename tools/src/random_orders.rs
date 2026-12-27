//! Random orders for every player of a match, sensible and senseless, to find
//! what breaks. After every tick, [`play`] makes sure that
//!
//! - two copies of the match hold the same world, though one of them is saved
//!   and loaded again every little while: a save has everything in it;
//! - a client that was sent only the changes holds the world itself;
//! - nobody is off the map, healthier than they can be, or inside something
//!   that isn't there, and no two buildings stand in one place.
//!
//! Computer opponents play every seat but the first, and the random orders go
//! to all of them. Now and then one names something it isn't meant for: a
//! rival's units, a tree, the dead, a place that is no place.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use protocol::delta;
use shared::{
    AgeId, AiDifficulty, BuildingType, Deal, EntityId, EntitySnapshot, EntityType, GameCommand,
    GateUpgrade, MapKind, Occupant, OccupantKind, PlayerId, RallyPoint, ResourceBundle,
    ResourceType, SkirmishSetup, StampedCommand, Stance, TechId, UnitOrder, UnitType,
    VictoryCondition, WorldSnapshot, SITE_SIZE,
};
use sim::{SavedMatch, SimRng, SimRuntime};

/// What came up in a match, to see that a run covered enough.
#[derive(Default)]
pub struct Tally {
    pub ticks: u64,
    /// How often the match was saved and loaded.
    pub saves: u64,
    /// The most units and buildings there were at a time.
    pub most: usize,
    /// How often each order was given.
    pub orders: BTreeMap<&'static str, u64>,
    /// Every sort of unit and building there was.
    pub kinds: BTreeSet<String>,
}

impl Tally {
    pub fn add(&mut self, other: Self) {
        self.ticks += other.ticks;
        self.saves += other.saves;
        self.most = self.most.max(other.most);
        for (order, times) in other.orders {
            *self.orders.entry(order).or_default() += times;
        }
        self.kinds.extend(other.kinds);
    }
}

thread_local! {
    static LAST: RefCell<String> = RefCell::default();
}

/// The match this thread plays and the last order given in it, for whoever
/// reports a panic.
pub fn last_order() -> String {
    LAST.with_borrow(Clone::clone)
}

/// An order's name. A new sort of order doesn't compile until it is here:
/// have [`View::order`] give it too, and [`ORDERS`] name it.
fn name(command: &GameCommand) -> &'static str {
    match command {
        GameCommand::Move { .. } => "Move",
        GameCommand::Work { .. } => "Work",
        GameCommand::Build { .. } => "Build",
        GameCommand::QueueUnit { .. } => "QueueUnit",
        GameCommand::ResearchTech { .. } => "ResearchTech",
        GameCommand::CancelProduction { .. } => "CancelProduction",
        GameCommand::SetRally { .. } => "SetRally",
        GameCommand::Stop { .. } => "Stop",
        GameCommand::Fish { .. } => "Fish",
        GameCommand::GrantResources { .. } => "GrantResources",
        GameCommand::Explore { .. } => "Explore",
        GameCommand::Attack { .. } => "Attack",
        GameCommand::AttackMove { .. } => "AttackMove",
        GameCommand::Garrison { .. } => "Garrison",
        GameCommand::Ungarrison { .. } => "Ungarrison",
        GameCommand::TownBell { .. } => "TownBell",
        GameCommand::AllClear { .. } => "AllClear",
        GameCommand::Trade { .. } => "Trade",
        GameCommand::ReachAge { .. } => "ReachAge",
        GameCommand::Delete { .. } => "Delete",
        GameCommand::Exchange { .. } => "Exchange",
        GameCommand::SetStance { .. } => "SetStance",
        GameCommand::Patrol { .. } => "Patrol",
        GameCommand::Exploit { .. } => "Exploit",
        GameCommand::BuildWall { .. } => "BuildWall",
        GameCommand::Resign => "Resign",
        GameCommand::UpgradeGate { .. } => "UpgradeGate",
        GameCommand::CancelFoundation { .. } => "CancelFoundation",
        GameCommand::Queue { .. } => "Queue",
        GameCommand::PrepareMissile { .. } => "PrepareMissile",
        GameCommand::LaunchMissile { .. } => "LaunchMissile",
        GameCommand::Raid { .. } => "Raid",
        GameCommand::Cover { .. } => "Cover",
    }
}

/// Every order's [`name`].
pub const ORDERS: [&str; 31] = [
    "Move",
    "Work",
    "Build",
    "QueueUnit",
    "ResearchTech",
    "CancelProduction",
    "SetRally",
    "Stop",
    "Fish",
    "GrantResources",
    "Explore",
    "Attack",
    "AttackMove",
    "Garrison",
    "Ungarrison",
    "TownBell",
    "AllClear",
    "Trade",
    "ReachAge",
    "Delete",
    "Exchange",
    "SetStance",
    "Patrol",
    "Exploit",
    "BuildWall",
    "Resign",
    "UpgradeGate",
    "CancelFoundation",
    "Queue",
    "Raid",
    "Cover",
];

/// Random numbers, as the choices here need them.
struct Dice(SimRng);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n.max(1) as u64) as usize
    }

    /// True once in `n`.
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn within(&mut self, reach: f32) -> f32 {
        self.0.range_f32(-reach, reach)
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> Option<T> {
        (!all.is_empty()).then(|| all[self.below(all.len())])
    }

    fn direction(&mut self) -> Option<[f32; 2]> {
        self.one_in(3).then(|| [self.within(1.0), self.within(1.0)])
    }
}

/// What never changes in a match.
struct Ground {
    nodes: Vec<EntityId>,
    rares: Vec<EntityId>,
    /// The nodes and rare sites, as things to build around.
    occupants: Vec<Occupant>,
    techs: Vec<String>,
    ages: Vec<String>,
}

impl Ground {
    fn of(sim: &SimRuntime) -> Self {
        let natural = |at: [f32; 3], size, kind| Occupant {
            x: at[0],
            z: at[2],
            size,
            kind,
            owner: None,
            claimed: false,
        };
        let nodes = sim.nodes().iter().map(|node| {
            let kind = OccupantKind::Resource(node.resource);
            natural(node.position, node.resource.footprint(), kind)
        });
        let rares = sim.rares().iter();
        let rares = rares.map(|site| natural(site.position, SITE_SIZE, OccupantKind::Rare));
        Self {
            occupants: nodes.chain(rares).collect(),
            nodes: sim.nodes().iter().map(|node| node.id).collect(),
            rares: sim.rares().iter().map(|site| site.id).collect(),
            techs: sim.tech_tree().techs.iter().map(|t| t.id.clone()).collect(),
            ages: sim.tech_tree().ages.iter().map(|a| a.id.clone()).collect(),
        }
    }
}

/// The world as whoever makes up the orders sees it.
struct View<'a> {
    sim: &'a SimRuntime,
    world: &'a WorldSnapshot,
    ground: &'a Ground,
    players: u8,
    /// Everything that stands on the map.
    occupants: Vec<Occupant>,
}

impl View<'_> {
    fn owned(&self, by: u8) -> impl Iterator<Item = &EntitySnapshot> {
        let owned = move |e: &&EntitySnapshot| e.owner == Some(PlayerId(by));
        self.world.entities.iter().filter(owned)
    }

    fn units(&self, by: u8, wanted: impl Fn(UnitType) -> bool) -> Vec<&EntitySnapshot> {
        let is = |e: &&EntitySnapshot| matches!(e.entity_type, EntityType::Unit(u) if wanted(u));
        self.owned(by).filter(is).collect()
    }

    fn buildings(&self, by: u8, wanted: impl Fn(BuildingType) -> bool) -> Vec<&EntitySnapshot> {
        let is =
            |e: &&EntitySnapshot| matches!(e.entity_type, EntityType::Building(b) if wanted(b));
        self.owned(by).filter(is).collect()
    }

    fn anyone(&self, dice: &mut Dice) -> u8 {
        1 + dice.below(usize::from(self.players)) as u8
    }

    /// Mostly about one's own town, or a rival's.
    fn place(&self, dice: &mut Dice, me: u8) -> (f32, f32) {
        let (near, reach) = match dice.below(40) {
            0 => return (f32::NAN, dice.within(100.0)),
            1 => return (f32::INFINITY, f32::NEG_INFINITY),
            2 => return (dice.within(1.0e9), dice.within(1.0e9)),
            3..=8 => return (dice.within(256.0), dice.within(256.0)),
            9..=16 => (self.buildings(self.anyone(dice), |_| true), 14.0),
            17..=26 => (self.units(me, |_| true), 9.0),
            _ => (self.buildings(me, |_| true), 16.0),
        };
        let at = dice.pick(&near).map_or([0.0; 3], |e| e.position);
        (at[0] + dice.within(reach), at[2] + dice.within(reach))
    }

    /// Anything at all: something of one's own, a rival's, a tree, or
    /// nothing there is.
    fn thing(&self, dice: &mut Dice, me: u8) -> EntityId {
        let among = match dice.below(20) {
            0 => return EntityId(dice.0.next_u64() % 5000),
            1 => return EntityId(u64::MAX),
            2 => return dice.pick(&self.ground.nodes).unwrap_or(EntityId(1)),
            3 => return dice.pick(&self.ground.rares).unwrap_or(EntityId(1)),
            4..=8 => self.units(self.anyone(dice), |_| true),
            9..=11 => self.buildings(self.anyone(dice), |_| true),
            12..=14 => self.units(me, |_| true),
            _ => self.buildings(me, |_| true),
        };
        dice.pick(&among).map_or(EntityId(0), |e| e.id)
    }

    /// Some of one's units, mostly of the sort `wanted`. Now and then there
    /// is a stranger among them, somebody twice, or nobody at all.
    fn crowd(&self, dice: &mut Dice, me: u8, wanted: impl Fn(UnitType) -> bool) -> Vec<EntityId> {
        let mut among = self.units(me, wanted);
        if among.is_empty() || dice.one_in(6) {
            among = self.units(me, |_| true);
        }
        let most = if dice.one_in(4) { 40 } else { 6 };
        let mut ids: Vec<EntityId> = (0..1 + dice.below(most))
            .filter_map(|_| dice.pick(&among))
            .map(|unit| unit.id)
            .collect();
        ids.sort();
        ids.dedup();
        match dice.below(60) {
            0..=4 => ids.push(self.thing(dice, me)),
            5..=7 => ids.extend(ids.first().copied()),
            8 => ids.clear(),
            _ => {}
        }
        ids
    }

    /// One of one's buildings of the sort `wanted`, nearly always.
    fn building(&self, dice: &mut Dice, me: u8, wanted: impl Fn(BuildingType) -> bool) -> EntityId {
        match dice.pick(&self.buildings(me, wanted)) {
            Some(building) if !dice.one_in(15) => building.id,
            _ => self.thing(dice, me),
        }
    }

    /// A few of one's airfields, or none.
    fn airfields(&self, dice: &mut Dice, me: u8) -> Vec<EntityId> {
        let airfield = |b| b == BuildingType::Airfield;
        (0..dice.below(4))
            .map(|_| self.building(dice, me, airfield))
            .collect()
    }

    fn trains(&self, building: BuildingType) -> &[UnitType] {
        let def = self.sim.building_def(building);
        def.map_or(&[], |def| &def.trains)
    }

    /// Where `kind` can stand, if a place is soon found, or else anywhere.
    fn site(&self, dice: &mut Dice, me: u8, kind: BuildingType) -> (i32, i32) {
        let steps = |(x, z): (f32, f32)| ((x * 2.0) as i32, (z * 2.0) as i32);
        let anywhere = steps(self.place(dice, me));
        let Some(def) = self.sim.building_def(kind).filter(|_| !dice.one_in(4)) else {
            return anywhere;
        };
        let town = self.buildings(me, |_| true);
        let fits = |(x, z)| {
            let (map, land) = (self.sim.map(), self.sim.territory());
            shared::check_site(map, land, PlayerId(me), def, x, z, &self.occupants).is_ok()
        };
        (0..60)
            .filter_map(|_| dice.pick(&town).map(|b| b.position))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|at| steps((at[0] + dice.within(18.0), at[2] + dice.within(18.0))))
            .find(|&at| fits(at))
            .unwrap_or(anywhere)
    }

    fn tile(&self, dice: &mut Dice, me: u8) -> [i32; 2] {
        let (x, z) = self.place(dice, me);
        [x as i32, z as i32]
    }

    /// An order for later.
    fn waiting(&self, dice: &mut Dice, me: u8) -> UnitOrder {
        let (x, z) = self.place(dice, me);
        let id = self.thing(dice, me);
        match dice.below(13) {
            0..=1 => UnitOrder::Move {
                x,
                z,
                facing: dice.direction(),
            },
            2 => UnitOrder::AttackMove { x, z },
            3 => UnitOrder::Patrol { x, z },
            4 => UnitOrder::Attack(id),
            5 => UnitOrder::Work(self.building(dice, me, |_| true)),
            6 => UnitOrder::Garrison(id),
            7 => UnitOrder::Fish(id),
            8 => UnitOrder::Trade(id),
            9 => UnitOrder::Exploit(id),
            10 => UnitOrder::Explore,
            11 => {
                let building_type = dice.pick(&BuildingType::ALL).expect("a building");
                let (grid_x, grid_z) = self.site(dice, me, building_type);
                UnitOrder::Build {
                    building_type,
                    grid_x,
                    grid_z,
                }
            }
            _ => UnitOrder::BuildWall {
                from: self.tile(dice, me),
                to: self.tile(dice, me),
            },
        }
    }

    /// The next order `me` gives.
    fn order(&self, dice: &mut Dice, me: u8) -> GameCommand {
        let (target_x, target_z) = self.place(dice, me);
        let citizens = |u| u == UnitType::Citizen;
        let any = |_: UnitType| true;
        let trainers = |b| !self.trains(b).is_empty();
        match dice.below(220) {
            0..=9 => GameCommand::Move {
                entities: self.crowd(dice, me, any),
                target_x,
                target_z,
                facing: dice.direction(),
            },
            10..=24 => GameCommand::Work {
                entities: self.crowd(dice, me, citizens),
                building: self.building(dice, me, |_| true),
            },
            25..=64 => {
                let building_type = dice.pick(&BuildingType::ALL).expect("a building");
                let (grid_x, grid_z) = self.site(dice, me, building_type);
                GameCommand::Build {
                    builders: self.crowd(dice, me, citizens),
                    building_type,
                    grid_x,
                    grid_z,
                }
            }
            65..=94 => {
                let building = self.building(dice, me, trainers);
                let there = self.world.entities.iter().find(|e| e.id == building);
                let trained = match there.map(|e| e.entity_type) {
                    Some(EntityType::Building(kind)) => dice.pick(self.trains(kind)),
                    _ => None,
                };
                let anything = dice.pick(&UnitType::ALL).expect("a unit");
                GameCommand::QueueUnit {
                    building,
                    unit_type: trained.filter(|_| !dice.one_in(10)).unwrap_or(anything),
                }
            }
            95..=104 => {
                let among = if dice.one_in(5) {
                    &self.ground.ages
                } else {
                    &self.ground.techs
                };
                GameCommand::ResearchTech {
                    building: self.building(dice, me, |_| true),
                    tech_id: match dice.below(12) {
                        0 => TechId::new("no such thing"),
                        _ => TechId::new(among[dice.below(among.len())].clone()),
                    },
                }
            }
            105..=107 => GameCommand::CancelProduction {
                building: self.building(dice, me, trainers),
                queue_index: dice.pick(&[0, 1, 2, 5, usize::MAX]).unwrap_or(0),
            },
            108..=111 => GameCommand::SetRally {
                building: self.building(dice, me, trainers),
                rally: match dice.below(4) {
                    0 => None,
                    1 => Some(RallyPoint::Building(self.thing(dice, me))),
                    _ => Some(RallyPoint::Ground {
                        x: target_x,
                        z: target_z,
                    }),
                },
            },
            112..=113 => GameCommand::Stop {
                entities: self.crowd(dice, me, any),
            },
            114..=115 => GameCommand::Fish {
                boats: self.crowd(dice, me, |u| u == UnitType::FishingBoat),
                node: dice.pick(&self.ground.nodes).unwrap_or(EntityId(1)),
            },
            116..=121 => GameCommand::GrantResources {
                resources: ResourceBundle::splat(1500),
            },
            122 => GameCommand::Explore {
                scouts: self.crowd(dice, me, |u| u == UnitType::Scout),
            },
            123..=130 => GameCommand::Attack {
                entities: self.crowd(dice, me, UnitType::is_military),
                target: self.thing(dice, me),
            },
            131..=142 => GameCommand::AttackMove {
                entities: self.crowd(dice, me, UnitType::is_military),
                target_x,
                target_z,
            },
            143..=147 => GameCommand::Garrison {
                entities: self.crowd(dice, me, any),
                building: self.building(dice, me, |_| true),
            },
            148 => GameCommand::Ungarrison {
                building: self.building(dice, me, |_| true),
            },
            149..=151 => GameCommand::Trade {
                caravans: self.crowd(dice, me, |u| u == UnitType::Caravan),
                to: self.building(dice, me, |b| {
                    matches!(b, BuildingType::Market | BuildingType::TownCenter)
                }),
            },
            152..=153 => {
                // Everyone is through the ages in good time to use them.
                let ages = &self.ground.ages;
                let age = (1 + self.world.tick as usize / 350).min(ages.len() - 1);
                GameCommand::ReachAge {
                    age: AgeId::new(ages[age].clone()),
                }
            }
            154 => GameCommand::Delete {
                entities: self.crowd(dice, me, any),
            },
            155..=158 => GameCommand::Exchange {
                market: self.building(dice, me, |b| b == BuildingType::Market),
                resource: dice.pick(&ResourceType::ALL).expect("a resource"),
                deal: dice.pick(&[Deal::Buy, Deal::Sell]).expect("a deal"),
            },
            159..=162 => GameCommand::SetStance {
                entities: self.crowd(dice, me, UnitType::is_military),
                stance: dice.pick(&Stance::ALL).expect("a stance"),
            },
            163..=166 => GameCommand::Patrol {
                entities: self.crowd(dice, me, UnitType::is_military),
                target_x,
                target_z,
            },
            167..=169 => GameCommand::Exploit {
                merchants: self.crowd(dice, me, |u| u == UnitType::Merchant),
                site: dice.pick(&self.ground.rares).unwrap_or(EntityId(1)),
            },
            170..=174 => GameCommand::BuildWall {
                builders: self.crowd(dice, me, citizens),
                from: self.tile(dice, me),
                to: self.tile(dice, me),
            },
            175 => GameCommand::TownBell {
                city: self.building(dice, me, |b| b == BuildingType::TownCenter),
            },
            176 => GameCommand::AllClear {
                city: self.building(dice, me, |b| b == BuildingType::TownCenter),
            },
            180..=184 => {
                let sites = self.owned(me).filter(|e| e.construction.is_some());
                let sites: Vec<EntityId> = sites.map(|site| site.id).collect();
                let one = dice.pick(&sites).filter(|_| !dice.one_in(8));
                GameCommand::CancelFoundation {
                    sites: vec![one.unwrap_or_else(|| self.thing(dice, me))],
                }
            }
            185..=204 => GameCommand::Queue {
                units: self.crowd(dice, me, any),
                order: self.waiting(dice, me),
            },
            205..=207 => GameCommand::PrepareMissile {
                silo: self.building(dice, me, |b| b == BuildingType::MissileSilo),
            },
            208..=210 => GameCommand::LaunchMissile {
                silo: self.building(dice, me, |b| b == BuildingType::MissileSilo),
                target: self.tile(dice, me).into(),
                confirm_final: dice.one_in(2),
            },
            211..=215 => GameCommand::Raid {
                bases: self.airfields(dice, me),
                target_x,
                target_z,
                squadrons: dice.pick(&[0, 1, 3, u32::MAX]).filter(|_| dice.one_in(2)),
            },
            216..=219 => GameCommand::Cover {
                bases: self.airfields(dice, me),
                target_x,
                target_z,
            },
            _ => GameCommand::UpgradeGate {
                gate: self.building(dice, me, |b| b == BuildingType::Gate),
                upgrade: dice.pick(&GateUpgrade::ALL).expect("an upgrade"),
            },
        }
    }
}

fn written<T: serde::Serialize>(what: &T) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(what).map_err(|err| format!("could not be written: {err}"))
}

/// The first thing two worlds that should be the same differ in.
fn difference(a: &WorldSnapshot, b: &WorldSnapshot) -> String {
    let lines = |world: &WorldSnapshot| -> Vec<String> {
        let players = world.players.iter().map(|player| format!("{player:?}"));
        let entities = world.entities.iter().map(|entity| format!("{entity:?}"));
        let rest = format!("digest {}, market {:?}", world.sim_digest, world.market);
        players.chain(entities).chain([rest]).collect()
    };
    let (a, b) = (lines(a), lines(b));
    let apart = a.iter().zip(&b).find(|(a, b)| a != b);
    apart.map_or_else(
        || format!("{} things and {}", a.len(), b.len()),
        |(a, b)| format!("\n  {a}\n  {b}"),
    )
}

/// What can't be, whoever ordered what.
fn impossible(sim: &SimRuntime, world: &WorldSnapshot) -> Option<String> {
    let half = sim.map().half() as f32;
    let mut buildings: Vec<(&EntitySnapshot, u32)> = Vec::new();
    for entity in &world.entities {
        let on_the_map = |at: f32| at.is_finite() && at.abs() <= half;
        if !(on_the_map(entity.position[0]) && on_the_map(entity.position[2])) {
            return Some(format!("off the map: {entity:?}"));
        }
        if entity.health.is_some_and(|(has, most)| has > most) {
            return Some(format!("healthier than it can be: {entity:?}"));
        }
        if let Some(within) = entity.inside {
            let around = world.entities.iter().find(|e| e.id == within);
            if !around.is_some_and(|e| matches!(e.entity_type, EntityType::Building(_))) {
                return Some(format!("inside no building: {entity:?}"));
            }
        }
        if let EntityType::Building(kind) = entity.entity_type {
            let size = sim.building_def(kind)?.footprint;
            let (x, z) = (entity.position[0], entity.position[2]);
            let over = buildings.iter().find(|(other, side)| {
                let (ox, oz) = (other.position[0], other.position[2]);
                shared::squares_overlap(x, z, size, ox, oz, *side)
            });
            if let Some((other, _)) = over {
                return Some(format!("in one place: {entity:?}\n  {other:?}"));
            }
            buildings.push((entity, size));
        }
    }
    None
}

/// Play the match of `seed` for `ticks`, and say what went wrong first.
pub fn play(seed: u64, ticks: u64) -> Result<Tally, String> {
    let mut dice = Dice(SimRng::new(seed));
    const MAPS: [MapKind; 7] = [
        MapKind::Islands,
        MapKind::EastWest,
        MapKind::Open,
        MapKind::Riverlands,
        MapKind::NorthSouth,
        MapKind::InlandSea,
        MapKind::TwinBays,
    ];
    let setup = SkirmishSetup {
        map: MAPS[seed as usize % MAPS.len()],
        ai_opponents: 1 + dice.below(4) as u8,
        difficulty: dice.pick(&AiDifficulty::ALL).expect("a difficulty"),
        victory: dice.pick(&VictoryCondition::ALL).expect("a way to win"),
        requirements: dice.one_in(2),
        ..SkirmishSetup::default()
    };
    let start = || {
        let (mut sim, _) = SimRuntime::start_match(20, seed, &setup);
        sim.capture_snapshot();
        sim
    };
    let (mut sim, mut copy) = (start(), start());
    let world = |sim: &SimRuntime| sim.get_snapshot().cloned().ok_or("no world".to_owned());
    let mut before = world(&sim)?;
    // What a client was sent: the first world, and then only the changes.
    let mut client = before.clone();
    let ground = Ground::of(&sim);
    let mut tally = Tally::default();
    // From a word now and then to a flood.
    let pace = dice.pick(&[2, 5, 15]).expect("a pace");

    for tick in 1..=ticks {
        let wrong = |what: String| format!("seed {seed}, tick {tick}: {what}");
        let mut given: Vec<(u8, GameCommand)> = Vec::new();
        {
            let standing = before.entities.iter().filter_map(|e| match e.entity_type {
                EntityType::Building(kind) => Some(Occupant {
                    x: e.position[0],
                    z: e.position[2],
                    size: sim.building_def(kind)?.footprint,
                    kind: OccupantKind::Building(kind),
                    owner: e.owner,
                    claimed: false,
                }),
                _ => None,
            });
            let view = View {
                occupants: standing.chain(ground.occupants.iter().copied()).collect(),
                sim: &sim,
                world: &before,
                ground: &ground,
                players: setup.player_count(),
            };
            for me in 1..=view.players {
                if tick == 1 {
                    let resources = ResourceBundle::splat(5000);
                    given.push((me, GameCommand::GrantResources { resources }));
                }
                if dice.one_in(pace) {
                    for _ in 0..=dice.below(3) {
                        given.push((me, view.order(&mut dice, me)));
                    }
                }
            }
            // One of them gives up near the end.
            if tick == ticks * 9 / 10 {
                given.push((view.anyone(&mut dice), GameCommand::Resign));
            }
        }
        for (at, (me, command)) in given.into_iter().enumerate() {
            LAST.set(format!(
                "seed {seed}, tick {tick}, player {me}: {command:?}"
            ));
            *tally.orders.entry(name(&command)).or_default() += 1;
            // Over the wire and back.
            let command: GameCommand = postcard::from_bytes(&written(&command)?)
                .map_err(|err| wrong(format!("{command:?} didn't arrive: {err}")))?;
            let stamped = StampedCommand::new(tick, PlayerId(me), at as u64, command);
            sim.enqueue_commands(vec![stamped.clone()]);
            copy.enqueue_commands(vec![stamped]);
        }

        sim.step();
        copy.step();
        let now = world(&sim)?;
        let truth = written(&now)?;
        if written(&world(&copy)?)? != truth {
            let how = difference(&now, &world(&copy)?);
            return Err(wrong(format!(
                "the match loaded from a save differs: {how}"
            )));
        }
        let changes = written(&delta::diff(&before, &now))?;
        let changes = postcard::from_bytes(&changes)
            .map_err(|err| wrong(format!("the changes didn't arrive: {err}")))?;
        delta::apply(&mut client, changes);
        if written(&client)? != truth {
            let how = difference(&now, &client);
            return Err(wrong(format!("the changes don't add up: {how}")));
        }
        if let Some(what) = impossible(&sim, &now) {
            return Err(wrong(what));
        }

        if dice.one_in(150) {
            let text = ron::to_string(&copy.save().ok_or("nothing to save")?)
                .map_err(|err| wrong(format!("the save can't be written: {err}")))?;
            let saved: SavedMatch = ron::from_str(&text)
                .map_err(|err| wrong(format!("the save can't be read: {err}")))?;
            copy = SimRuntime::restore(&saved)
                .map_err(|err| wrong(format!("the save can't be loaded: {err}")))?;
            // Bonuses, borders and roads aren't in a save. They are worked
            // out again, as the next tick will have them and not as the last
            // one did, so the digest may differ until then.
            let mut loaded = world(&copy)?;
            loaded.sim_digest = now.sim_digest;
            if written(&loaded)? != truth {
                let how = difference(&now, &loaded);
                return Err(wrong(format!("a save brings back another world: {how}")));
            }
            tally.saves += 1;
        }

        let kinds = now.entities.iter().map(|e| format!("{:?}", e.entity_type));
        tally.kinds.extend(kinds);
        tally.most = tally.most.max(now.entities.len());
        tally.ticks = tick;
        before = now;
    }
    Ok(tally)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_orders_break_nothing_and_every_order_comes_up() {
        let mut all = Tally::default();
        std::thread::scope(|threads| {
            let matches = [1, 2, 3, 4].map(|seed| threads.spawn(move || play(seed, 2500)));
            for played in matches {
                all.add(played.join().unwrap().unwrap());
            }
        });
        for order in ORDERS {
            assert!(all.orders.contains_key(order), "{order} was never given");
        }
        assert!(all.saves > 30, "{} saves", all.saves);
        assert!(all.kinds.len() > 25, "{:?}", all.kinds);
    }
}
