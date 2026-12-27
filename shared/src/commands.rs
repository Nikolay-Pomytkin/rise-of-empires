//! Game commands with tick stamps
//!
//! Commands represent player actions that affect the simulation.
//! Each command is stamped with a tick number and player ID for
//! deterministic replay and lockstep networking.

use crate::{AgeId, EntityId, GateUpgrade, PlayerId, ResourceBundle, ResourceType, TechId};
use serde::{Deserialize, Serialize};

/// Types of units that can be produced
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UnitType {
    Citizen,
    /// Trained at a barracks; spear and shield.
    Infantry,
    /// Trained at a dockyard; nets food and gold at a fish site.
    FishingBoat,
    /// Trained at a dockyard; a standard warship.
    Warship,
    /// Trained at a university, and works inside it for knowledge.
    Scholar,
    /// Trained at a barracks; quick and far-sighted. It can explore by
    /// itself (`GameCommand::Explore`).
    Scout,
    /// Trained at a barracks; shoots from a distance.
    Archer,
    /// Trained at a stable; fast, and strong against archers.
    Cavalry,
    /// Trained at a stable; shoots from the saddle.
    MountedArcher,
    /// Built at a siege factory; flings stones from afar, heavy against
    /// buildings.
    Catapult,
    /// Built at a siege factory; the longest reach of all, and the heaviest
    /// stones, for knocking down buildings.
    Trebuchet,
    /// Trained at a market; walks goods between two of its owner's cities
    /// and is paid in gold at each end (`GameCommand::Trade`). Never fights.
    Caravan,
    /// Trained at a market; camps at a rare resource site
    /// (`GameCommand::Exploit`), bringing its owner the rare's bonus and a
    /// little of its resource. Never fights.
    Merchant,
    /// Trained at a dockyard to attack coastal buildings.
    HeavyWarship,
    /// Trained at an airfield, where it lives: aircraft that raid and cover
    /// places by their base's orders (`GameCommand::Raid`,
    /// `GameCommand::Cover`; see [`crate::air`]). One unit, drawn as three
    /// planes.
    Squadron,
}

impl UnitType {
    /// Every unit type. Unit data must define each of these exactly once.
    pub const ALL: [UnitType; 15] = [
        UnitType::Citizen,
        UnitType::Infantry,
        UnitType::FishingBoat,
        UnitType::Warship,
        UnitType::Scholar,
        UnitType::Scout,
        UnitType::Archer,
        UnitType::Cavalry,
        UnitType::MountedArcher,
        UnitType::Catapult,
        UnitType::Trebuchet,
        UnitType::Caravan,
        UnitType::Merchant,
        UnitType::HeavyWarship,
        UnitType::Squadron,
    ];

    /// The units that make up an army: those trained to fight. Citizens
    /// fight back too, but are not soldiers.
    pub const MILITARY: [UnitType; 9] = [
        UnitType::Infantry,
        UnitType::Archer,
        UnitType::Cavalry,
        UnitType::MountedArcher,
        UnitType::Warship,
        UnitType::Catapult,
        UnitType::Trebuchet,
        UnitType::HeavyWarship,
        UnitType::Squadron,
    ];

    /// Every tier of the unit, as a bonus names them: "infantry",
    /// "archers", "warships".
    pub fn line(self) -> &'static str {
        match self {
            UnitType::Citizen => "citizens",
            UnitType::Infantry => "infantry",
            UnitType::FishingBoat => "fishing boats",
            UnitType::Warship => "warships",
            UnitType::HeavyWarship => "heavy warships",
            UnitType::Scholar => "scholars",
            UnitType::Scout => "scouts",
            UnitType::Archer => "archers",
            UnitType::Cavalry => "cavalry",
            UnitType::MountedArcher => "horse archers",
            UnitType::Catapult => "catapults",
            UnitType::Trebuchet => "trebuchets",
            UnitType::Caravan => "caravans",
            UnitType::Merchant => "merchants",
            UnitType::Squadron => "squadrons",
        }
    }

    pub fn is_military(self) -> bool {
        Self::MILITARY.contains(&self)
    }

    /// Soldiers that can muster and fight on land, even if currently rowing.
    pub fn is_land_military(self) -> bool {
        self.is_military() && !matches!(self, Self::Warship | Self::HeavyWarship | Self::Squadron)
    }

    /// A soldier or a scout: the army, which the idle military button and a
    /// box drag keep apart from citizens, boats and caravans.
    pub fn is_military_or_scout(self) -> bool {
        self.is_military() || self == UnitType::Scout
    }
}

/// Types of buildings that can be constructed. Their stats live in
/// `assets/data/buildings.roe`, one definition per variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BuildingType {
    TownCenter,
    Barracks,
    Farm,
    LumberCamp,
    Mine,
    Library,
    Granary,
    LumberMill,
    Smelter,
    /// On the coast: trains boats, and once finished lets its owner's
    /// land units cross water by themselves.
    Dockyard,
    /// Trains scholars, who work inside it for knowledge.
    University,
    /// Trains cavalry and mounted archers.
    Stable,
    /// Builds catapults and trebuchets.
    SiegeFactory,
    // Wonders: one of each in the world (see `BuildingCategory::Wonder`).
    // Appended, so the hash keeps every earlier variant's number.
    HangingGardens,
    GreatLibrary,
    Colossus,
    GreatPyramid,
    TerracottaArmy,
    GreatWall,
    HagiaSophia,
    /// Right on an oil seep, covering it, from the Industrial Age: citizens
    /// pump oil.
    OilWell,
    /// From the Medieval Age, one per city: shoots arrows at enemies in
    /// reach, more with soldiers garrisoned inside, and pushes its city's
    /// border out.
    Castle,
    /// From the Classical Age, one per city: trains caravans, and is a trade
    /// post they walk between (as is a town center).
    Market,
    /// From the Classical Age, one per city: pushes its city's border out,
    /// and while it stands its city's town center shoots. Religion and
    /// taxation are researched here.
    Temple,
    /// From the Industrial Age, one per city: oil wells on its city's lands
    /// pump more. Oil upgrades are researched here.
    Refinery,
    // The later ages' wonders, two to each age from the Gunpowder Age on.
    TajMahal,
    GrandBazaar,
    RoyalObservatory,
    Versailles,
    EiffelTower,
    StatueOfLiberty,
    HooverDam,
    Kremlin,
    HadronCollider,
    Cosmodrome,
    /// A tile of wall, laid along its owner's border with others
    /// (`GameCommand::BuildWall`).
    Wall,
    /// A tile of wall its owner's units walk through and nobody else's: laid
    /// by itself in a wall, where a road crosses it and every few tiles.
    Gate,
    /// From the Industrial Age, one per city: trains squadrons of aircraft
    /// and is their base. They fly by its orders (`GameCommand::Raid`,
    /// `GameCommand::Cover`).
    Airfield,
    /// From the Industrial Age: shoots at aircraft in reach, and at nothing
    /// else.
    AntiAirGun,
    /// A single missile, prepared and fired by separate orders.
    MissileSilo,
}

/// Where a building sends the units it trains.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum RallyPoint {
    /// Walk to this spot on the map.
    Ground { x: f32, z: f32 },
    /// One of the player's buildings: citizens work in it (or help build it)
    /// if they can; other units walk to it.
    Building(EntityId),
}

/// A game command representing a player action
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GameCommand {
    /// Move selected entities to a target position
    Move {
        entities: Vec<EntityId>,
        target_x: f32,
        target_z: f32,
        /// Line up in a formation centred on the target, facing this way
        /// (a right-button drag; `shared::formation`), rather than spread
        /// around it.
        #[serde(default)]
        facing: Option<[f32; 2]>,
    },

    /// Send citizens to a building: they help build it while it is under
    /// construction, and work in it (if it has free work slots) once done.
    Work {
        entities: Vec<EntityId>,
        building: EntityId,
    },

    /// Lay a building's foundation and send citizens to construct it. The
    /// cost is paid when the foundation is laid.
    Build {
        builders: Vec<EntityId>,
        building_type: BuildingType,
        /// Centre of the building, in placement grid steps (half tiles; see
        /// `placement::GRID_STEPS`).
        grid_x: i32,
        grid_z: i32,
    },

    /// Queue a unit for production at a building
    QueueUnit {
        building: EntityId,
        unit_type: UnitType,
    },

    /// Research a technology, or advance to the next age, at a library.
    /// `tech_id` names a tech or an age from `assets/data/techs.roe`.
    ResearchTech { building: EntityId, tech_id: TechId },

    /// Cancel a production queue item
    CancelProduction {
        building: EntityId,
        queue_index: usize,
    },

    /// Set (or, with `None`, clear) where a building sends the units it
    /// trains.
    SetRally {
        building: EntityId,
        rally: Option<RallyPoint>,
    },

    /// Stop current action for entities. An air base stands down: its
    /// squadrons come home, and it no longer covers anywhere.
    Stop { entities: Vec<EntityId> },

    /// Send fishing boats to a fish site (a food node in the water), where
    /// one of them casts its nets and stays. Boats beyond the first wait
    /// nearby.
    Fish {
        boats: Vec<EntityId>,
        node: EntityId,
    },

    /// A developer cheat: add `resources` to the issuing player's stock,
    /// past the storage limit. The client's developer console sends it;
    /// computer opponents never do. The sim ignores it in a match with
    /// more than one human (see `SkirmishSetup::allows_cheats`).
    GrantResources { resources: ResourceBundle },

    /// Send scouts off to explore by themselves. Each keeps heading for the
    /// nearest place it can reach from which it would see something its
    /// owner has not, until it gets another order or there is nothing left
    /// to find. Units that can't explore (`explores` in units.roe) ignore
    /// it.
    Explore { scouts: Vec<EntityId> },

    /// Attack one enemy unit or building: chase it, and strike it until it
    /// falls or is captured. Units that can't fight ignore it.
    Attack {
        entities: Vec<EntityId>,
        target: EntityId,
    },

    /// Walk to a place, fighting any enemy met on the way, then hold there.
    AttackMove {
        entities: Vec<EntityId>,
        target_x: f32,
        target_z: f32,
    },

    /// Send soldiers into one of the player's finished buildings that holds
    /// a garrison (a castle; `garrison` in buildings.roe). Each walks to it
    /// and goes in while there is room; inside, it is out of sight and
    /// adds to the building's arrows. Units it doesn't admit ignore it.
    ///
    /// It also sends citizens who were let out of a building they worked
    /// inside (scholars, out of a university) back into one: each goes in
    /// while there is a place nobody is being trained for, and is a scholar
    /// again. Other citizens ignore it.
    Garrison {
        entities: Vec<EntityId>,
        building: EntityId,
    },

    /// Let every unit inside one of the player's buildings out, in front of
    /// it: a castle's garrison, or a university's scholars, who come out as
    /// citizens (and work, build and fight back like any other) that
    /// `Garrison` can send back in.
    Ungarrison { building: EntityId },

    /// Send caravans trading between `to`, one of the player's finished
    /// trade posts (a market or town center), and the trade post of theirs
    /// nearest each caravan in another city. They go to `to` first, and are
    /// paid in gold at each end. Any other order to a caravan ends its
    /// trading; units that don't trade ignore it.
    Trade {
        caravans: Vec<EntityId>,
        to: EntityId,
    },

    /// A developer cheat: take the issuing player straight to `age`,
    /// through every age before it, with all Library levels through that
    /// age researched, free. Projects stay separate. Research queued for any of
    /// them is refunded. An age before the player's own changes nothing.
    /// Like [`GameCommand::GrantResources`], the client's developer console
    /// sends it, and the sim ignores it in a match with more than one human.
    ReachAge { age: AgeId },

    /// Kill some of the player's own units, at once and for nothing back:
    /// to make room under the population limit for others. Units inside a
    /// building are left alone.
    Delete { entities: Vec<EntityId> },

    /// Buy or sell a lot ([`crate::market::LOT`]) of `resource` for gold at
    /// `market`, one of the player's finished markets, at the price every
    /// player shares; the trade moves that price. Refused if the player
    /// can't pay, or has no room to keep what they buy.
    Exchange {
        market: EntityId,
        resource: ResourceType,
        deal: crate::market::Deal,
    },

    /// Set soldiers' [`Stance`]: how far each goes after an enemy it takes
    /// on by itself. It lasts until it is set again, whatever else they are
    /// ordered. Units that aren't soldiers ignore it.
    SetStance {
        entities: Vec<EntityId>,
        stance: Stance,
    },

    /// Send soldiers on patrol: each walks back and forth between where it
    /// stands and a place, fighting any enemy met on the way as its
    /// [`Stance`] allows, until it is given another order. Units that
    /// aren't soldiers ignore it.
    Patrol {
        entities: Vec<EntityId>,
        target_x: f32,
        target_z: f32,
    },

    /// Send the first eligible merchant to a revealed rare resource site.
    /// Up to [`crate::rares::MERCHANT_SPOTS`] empires can share the site,
    /// one merchant each. The trip reserves a place. The camp earns the
    /// rare once set up. Other merchants keep their orders.
    Exploit {
        merchants: Vec<EntityId>,
        site: EntityId,
    },

    /// Lay a wall along the player's border from tile `from` to tile `to`
    /// (each moved to the nearest tile of the border, as
    /// [`crate::walls::wall_plan`] plans it), gates and all, and send
    /// `builders` to build it. Each piece is paid for as it is laid, in
    /// order from `from`, while the player can pay.
    BuildWall {
        builders: Vec<EntityId>,
        from: [i32; 2],
        to: [i32; 2],
    },

    /// Give up the match. The player is defeated as if conquered, but with
    /// no conqueror nobody inherits their empire: everything of theirs is
    /// removed and their land is free again, except a finished wonder,
    /// which goes to the rival whose town center is nearest. They go on
    /// watching. Computer opponents never resign.
    Resign,

    /// Buy a tier for all of the player's current and future gates. The
    /// selected gate must be theirs, finished and settled. Each tier costs
    /// its price in `buildings.roe` once, no matter which gate orders it.
    UpgradeGate {
        gate: EntityId,
        upgrade: GateUpgrade,
    },

    /// Take back some of the player's own foundations: buildings laid and
    /// not finished yet. Each is gone at once, and what has not been built
    /// of it is paid back ([`crate::foundation_refund`]), as far as there is
    /// room in store. Its builders stop, or go on to the next piece of a
    /// wall. A finished building is left alone, however damaged, and so is
    /// a foundation in a city that has not settled in under its new owner.
    CancelFoundation { sites: Vec<EntityId> },

    /// Add an order to the end of what `units` are doing. Each carries out
    /// its orders one after another, and there may be
    /// [`crate::MOST_WAITING`] waiting. Work that never ends by itself
    /// (farming, fishing, trading, a patrol) makes way for it at once.
    /// Units the order doesn't suit ignore it, and any order given without
    /// waiting replaces the lot.
    Queue {
        units: Vec<EntityId>,
        order: crate::UnitOrder,
    },

    /// Send the squadrons at some of the player's air bases to bomb a place:
    /// what [`crate::air::raid_target`] finds near it. Only those armed and
    /// ready go, from bases with the place in reach, the nearest base's
    /// first; each burns oil as it takes off. They bomb, fly home and rearm;
    /// where they find nothing, they bring their bombs home. Refused where
    /// the player has never been.
    Raid {
        bases: Vec<EntityId>,
        target_x: f32,
        target_z: f32,
        /// At most this many squadrons, over all the bases; `None` sends
        /// every one that is ready.
        #[serde(default)]
        squadrons: Option<u32>,
    },

    /// Have some of the player's air bases keep a place covered: their
    /// squadrons fly there, circle for a while and fight any enemy aircraft
    /// that comes near, then fly home, rearm and go again, burning oil each
    /// time. It stands until the base is given another place, or told to
    /// [`GameCommand::Stop`], which also calls home whoever is in the air.
    Cover {
        bases: Vec<EntityId>,
        target_x: f32,
        target_z: f32,
    },

    /// Pay for one missile. A silo holds just one.
    PrepareMissile { silo: EntityId },
    /// The last shot needs explicit consent, even when another player
    /// launched between the click and this order reaching the server.
    LaunchMissile {
        silo: EntityId,
        target: (i32, i32),
        confirm_final: bool,
    },

    /// Call nearby citizens to shelter in this finished, settled city.
    TownBell { city: EntityId },

    /// Release the citizens in this city and call off those on the way.
    AllClear { city: EntityId },
}

/// How far a soldier goes after an enemy it takes on by itself: one that
/// came near while it stood idle or walked its patrol, or one that struck
/// it. An order to attack something is carried out whatever the stance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Stance {
    /// As far as it takes; it stays where the fight ends.
    Aggressive,
    /// A little way, then back to where it stood. What every soldier does
    /// until told otherwise.
    #[default]
    Defensive,
    /// Not a step: it strikes only what comes within its reach.
    HoldGround,
}

impl Stance {
    pub const ALL: [Stance; 3] = [Stance::Aggressive, Stance::Defensive, Stance::HoldGround];

    pub fn label(self) -> &'static str {
        match self {
            Stance::Aggressive => "Aggressive",
            Stance::Defensive => "Defensive",
            Stance::HoldGround => "Hold ground",
        }
    }
}

/// A command stamped with tick and player information for determinism
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StampedCommand {
    /// The simulation tick this command should execute on
    pub tick: u64,
    /// The player who issued this command
    pub player_id: PlayerId,
    /// Sequence number for stable ordering within same tick/player
    pub sequence: u64,
    /// The actual command
    pub command: GameCommand,
}

impl StampedCommand {
    pub fn new(tick: u64, player_id: PlayerId, sequence: u64, command: GameCommand) -> Self {
        Self {
            tick,
            player_id,
            sequence,
            command,
        }
    }
}

impl PartialEq for StampedCommand {
    fn eq(&self, other: &Self) -> bool {
        self.tick == other.tick
            && self.player_id == other.player_id
            && self.sequence == other.sequence
    }
}

impl Eq for StampedCommand {}

impl PartialOrd for StampedCommand {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for StampedCommand {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Order by tick first, then player_id, then sequence
        self.tick
            .cmp(&other.tick)
            .then_with(|| self.player_id.0.cmp(&other.player_id.0))
            .then_with(|| self.sequence.cmp(&other.sequence))
    }
}
