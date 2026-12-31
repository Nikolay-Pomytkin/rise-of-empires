//! The match the client is showing, and where its snapshots come from.
//!
//! In a single-player match the session owns a `SimRuntime` and steps it on
//! the fixed tick, independent of render FPS. In a multiplayer match the
//! server runs the sim: the session only holds the snapshots it is sent
//! (see `crate::net`) and the orders waiting to go back.

pub(crate) mod naval;
mod playout;
pub(crate) mod streets;

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use shared::{
    footprint_tiles, AiDifficulty, BuildingType, Claim, EntityId, EntityType, GameCommand, GameMap,
    MapNode, PlayerId, PlayerSnapshot, RoadFingerprint, RoadInputs, RoadNetwork, RoadSite,
    SkirmishSetup, StampedCommand, StateHasher, Territory, UnitType, WorldSnapshot,
};
use sim::EmpireData;

use crate::chronicle::Chronicle;
use crate::cities::CitySize;
use crate::game_state::{GameSetupData, GameState};

pub const DEFAULT_TICK_RATE: u32 = 20;
/// How often the borders are noted while many ticks of a server's match are
/// made up at once: every ten seconds of it.
const CHRONICLE_TICKS: u64 = 200;
/// A fixed seed, for tests that need the same match every time. A match the
/// player starts gets a seed of its own (see `GameSetupData::seed`).
#[cfg(test)]
pub const DEFAULT_SEED: u64 = 12345;

/// A building's square footprint as the roads round it see it: its centre
/// and half its side in tiles, construction status and alley treatment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BuildingWalls {
    pub x: f32,
    pub z: f32,
    pub half: f32,
    pub finished: bool,
    pub is_wall: bool,
    pub paved: bool,
}

/// What the client knows about a match besides its snapshots: the map and
/// the trees, peaks, fish and oil seeps on it, the unit, building and
/// technology definitions, every player's borders and the roads.
///
/// A local skirmish takes its map from the sim. For a match on a server,
/// the client works it out from the same setup and seed.
pub struct MatchInfo {
    map: GameMap,
    /// The map's resource nodes, in id order. They never move or change, so
    /// no snapshot carries them.
    nodes: Vec<MapNode>,
    /// The map's rare resource sites, in id order: like the nodes, fixed
    /// for the match and in no snapshot.
    rares: Vec<shared::MapRare>,
    data: sim::GameData,
    territory: Territory,
    /// How the borders have moved so far.
    chronicle: Chronicle,
    /// Local building types, counted once per snapshot for all cities.
    city_types: BTreeMap<EntityId, BTreeSet<BuildingType>>,
    roads: RoadNetwork,
    pub(crate) streets: streets::Streets,
    /// Every tile a building stands on (even in part), finished or not, as
    /// of the same snapshot as `roads`, with that building's walls. And a
    /// digest of them.
    buildings: BTreeMap<(i32, i32), BuildingWalls>,
    buildings_digest: u64,
    /// The tiles solid resource nodes stand on, as of the same snapshot:
    /// ground between buildings is not paved over them.
    node_tiles: BTreeSet<(i32, i32)>,
    /// What `roads` were worked out from.
    road_print: Option<(RoadFingerprint, u64)>,
    /// How the match is won.
    victory: shared::VictoryCondition,
    /// Whether it is played with buildings' requirements.
    requirements: bool,
    /// Whether it is played with goals.
    goals: bool,
    /// The setup it was started from.
    setup: SkirmishSetup,
    /// Each player's era and unit tiers, as of the last snapshot.
    looks: BTreeMap<PlayerId, Looks>,
}

/// One line of a building's checklist of requirements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// What is asked, "A granary", with how far along the player is while
    /// they lack some of several: "6 farms (4 of 6)".
    pub text: String,
    pub met: bool,
}

/// `requirements`, line by line, each with whether a player with
/// `holdings` has it, and how far along they are while they lack some of
/// several: "6 farms (4 of 6)".
fn checked(requirements: &[shared::Requirement], holdings: &shared::Holdings) -> Vec<Checked> {
    requirements
        .iter()
        .map(|requirement| {
            let (have, need) = requirement.progress(holdings);
            let met = have >= need;
            let text = if met || need == 1 {
                requirement.describe()
            } else {
                format!("{} ({have} of {need})", requirement.describe())
            };
            Checked { text, met }
        })
        .collect()
}

/// A signature replaces exactly one tier. Keep its art key separate from
/// the era used for sound, terrain, buildings and other units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitLook {
    Era(u8),
    Signature(shared::SignatureArt),
}

impl From<u8> for UnitLook {
    fn from(era: u8) -> Self {
        Self::Era(era)
    }
}

/// How a player's things look and what their units are: the era of their
/// age, and the tier research has brought each unit type to.
#[derive(Debug, Clone, Default)]
struct Looks {
    era: u8,
    largest_city: CitySize,
    tiers: BTreeMap<UnitType, u8>,
    /// The era each unit type is drawn in ([`MatchInfo::look_era`]), which
    /// is asked for several times a frame.
    drawn_in: [u8; UnitType::ALL.len()],
    /// Resolved once per snapshot. Different lines can both have a signature.
    signatures: [Option<shared::SignatureArt>; UnitType::ALL.len()],
}

impl Looks {
    fn new(data: &sim::GameData, age: &str, tiers: BTreeMap<UnitType, u8>) -> Self {
        let era = data.tech_tree.era_of(age);
        let mut looks = [1; UnitType::ALL.len()];
        for unit in UnitType::ALL {
            let tier = tiers.get(&unit).copied().unwrap_or(1);
            looks[unit as usize] = drawn_in(data, unit, tier, era.max(1));
        }
        Self {
            era,
            largest_city: CitySize::unlocked(&data.tech_tree, age),
            tiers,
            drawn_in: looks,
            signatures: [None; UnitType::ALL.len()],
        }
    }
}

/// The era a unit at `tier` is drawn in, whose owner is in `era`.
fn drawn_in(data: &sim::GameData, unit: UnitType, tier: u8, era: u8) -> u8 {
    if data.unit_defs.tiers(unit) > 1 {
        let def = data.unit_defs.for_tier(unit, tier);
        def.map_or(1, sim::UnitDef::era)
    } else {
        era
    }
}

impl MatchInfo {
    /// The match `setup` describes, on the map generated from `seed`, with
    /// the resource `nodes` and rare sites the sim put on it
    /// (`SimRuntime::nodes` and `rares`, or [`Self::placed`] when a server
    /// runs the sim).
    pub fn new(
        seed: u64,
        setup: &SkirmishSetup,
        placed: (Vec<MapNode>, Vec<shared::MapRare>),
    ) -> Self {
        #[cfg(test)]
        tests::MAPS_GENERATED.with(|count| count.set(count.get() + 1));
        let map = GameMap::for_match(setup, seed, sim::WORLD_HALF_EXTENT as i32);
        Self::on_map(map, setup, placed)
    }

    fn on_map(
        map: GameMap,
        setup: &SkirmishSetup,
        (mut nodes, mut rares): (Vec<MapNode>, Vec<shared::MapRare>),
    ) -> Self {
        nodes.sort_unstable_by_key(|node| node.id);
        rares.sort_unstable_by_key(|site| site.id);
        Self {
            territory: Territory::compute(map.half(), &[]),
            chronicle: Chronicle::default(),
            city_types: BTreeMap::new(),
            roads: RoadNetwork::default(),
            streets: streets::Streets::new(),
            buildings: BTreeMap::new(),
            buildings_digest: 0,
            node_tiles: BTreeSet::new(),
            road_print: None,
            map,
            nodes,
            rares,
            data: sim::GameData::embedded(),
            victory: setup.victory,
            requirements: setup.requirements,
            goals: setup.goals,
            setup: setup.clone(),
            looks: BTreeMap::new(),
        }
    }

    /// The setup the match was started from: its map, its opponents, its
    /// rules.
    pub fn setup(&self) -> &SkirmishSetup {
        &self.setup
    }

    /// Where the sim puts the resource nodes and rare sites of the match
    /// `setup` describes on the map from `seed`: what a client works out for
    /// itself when a server runs the match, as it works out the map. A sim
    /// that is set up and never stepped does it, so the two can't disagree.
    pub fn placed(seed: u64, setup: &SkirmishSetup) -> (Vec<MapNode>, Vec<shared::MapRare>) {
        let (runtime, _) = sim::SimRuntime::start_match(DEFAULT_TICK_RATE, seed, setup);
        (runtime.nodes().to_vec(), runtime.rares().to_vec())
    }

    /// How the borders have moved since the match began.
    pub fn chronicle(&self) -> &Chronicle {
        &self.chronicle
    }

    /// How the match is won.
    pub fn victory(&self) -> shared::VictoryCondition {
        self.victory
    }

    /// The map's trees, peaks, fish sites and oil seeps, in id order. They
    /// are there for the whole match and never move, so they are not in
    /// snapshots.
    pub fn nodes(&self) -> &[MapNode] {
        &self.nodes
    }

    /// The resource node with this id, if it is one.
    pub fn node(&self, id: EntityId) -> Option<&MapNode> {
        self.nodes
            .binary_search_by_key(&id, |node| node.id)
            .ok()
            .map(|index| &self.nodes[index])
    }

    /// The map's rare resource sites, in id order. Like the nodes, they are
    /// there for the whole match and in no snapshot.
    pub fn rares(&self) -> &[shared::MapRare] {
        &self.rares
    }

    /// The rare site with this id, if it is one.
    pub fn rare_site(&self, id: EntityId) -> Option<&shared::MapRare> {
        self.rares
            .binary_search_by_key(&id, |site| site.id)
            .ok()
            .map(|index| &self.rares[index])
    }

    /// A rare's definition (`assets/data/rares.roe`).
    pub fn rare_def(&self, rare: shared::Rare) -> Option<&shared::RareDef> {
        self.data.rares.get(rare)
    }

    /// Whether a player in `age` sees which rare a site is, and may send
    /// merchants to it.
    pub fn rare_revealed(&self, age: &str, rare: shared::Rare) -> bool {
        self.rare_def(rare)
            .is_some_and(|def| self.data.tech_tree.age_reached(age, &def.revealed_in))
    }

    /// The match's terrain. It is fixed for the whole match.
    pub fn map(&self) -> &GameMap {
        &self.map
    }

    /// The definition for a building type (from `buildings.roe`).
    pub fn building_def(&self, building: BuildingType) -> Option<&shared::BuildingDef> {
        self.data.building_defs.for_type(building)
    }

    /// The definition for a unit type (stats from `units.roe`): its first
    /// tier for shared traits (population, domain). For a unit's range,
    /// other stats and name, use [`Self::unit_def_of`].
    pub fn unit_def(&self, unit: UnitType) -> Option<&sim::UnitDef> {
        self.data.unit_defs.for_type(unit)
    }

    /// A unit type as `owner` has it: at the tier their research has
    /// brought it to, as of the last snapshot.
    pub fn unit_def_of(&self, owner: Option<PlayerId>, unit: UnitType) -> Option<&sim::UnitDef> {
        self.unit_at(owner, unit, self.tier_of(owner, unit))
    }

    /// Also used to preview the tiers on either side of an upgrade.
    pub fn unit_at(
        &self,
        owner: Option<PlayerId>,
        unit: UnitType,
        tier: u8,
    ) -> Option<&sim::UnitDef> {
        match owner {
            Some(owner) => self.data.unit_defs.for_player(owner, unit, tier),
            None => self.data.unit_defs.for_tier(unit, tier),
        }
    }

    /// The tier `owner` has `unit` at (1 for nobody's).
    pub fn tier_of(&self, owner: Option<PlayerId>, unit: UnitType) -> u8 {
        owner
            .and_then(|owner| self.looks.get(&owner))
            .and_then(|looks| looks.tiers.get(&unit).copied())
            .unwrap_or(1)
    }

    /// The era a unit of `owner`'s is drawn in: its tier's, for a unit type
    /// with tiers (one per era), else its owner's era, so a citizen, a
    /// fishing boat or a caravan dresses for the times.
    pub fn look_era(&self, owner: Option<PlayerId>, unit: UnitType) -> u8 {
        let looks = owner.and_then(|owner| self.looks.get(&owner));
        looks.map_or_else(
            || drawn_in(&self.data, unit, 1, 1),
            |looks| looks.drawn_in[unit as usize],
        )
    }

    pub fn signature_art(
        &self,
        owner: Option<PlayerId>,
        unit: UnitType,
        tier: u8,
    ) -> Option<shared::SignatureArt> {
        // Research can preview a tier the player has not reached yet.
        let def = self.data.unit_defs.player_signature(owner?, unit, tier)?;
        Some(def.signature.as_ref()?.art)
    }

    pub fn unit_look(&self, owner: Option<PlayerId>, unit: UnitType) -> UnitLook {
        let Some(looks) = owner.and_then(|id| self.looks.get(&id)) else {
            return UnitLook::Era(self.look_era(owner, unit));
        };
        looks.signatures[unit as usize].map_or(
            UnitLook::Era(looks.drawn_in[unit as usize]),
            UnitLook::Signature,
        )
    }

    /// Every era a player's units are drawn in ([`Self::look_era`]): their
    /// tiers, which can lag their owners' era (Fusiliers in the Modern era,
    /// until their upgrade). Not a unit's whose first tier is still to come
    /// (squadrons).
    pub fn unit_eras(&self) -> BTreeSet<u8> {
        self.looks
            .keys()
            .flat_map(|&player| {
                let now = self.era_of(Some(player));
                UnitType::ALL
                    .into_iter()
                    .filter(move |&unit| self.unit_def(unit).is_none_or(|d| d.first_era <= now))
                    .map(move |unit| self.look_era(Some(player), unit))
            })
            .collect()
    }

    /// The era `owner` is in (from 1; 1 for nobody's), as of the last
    /// snapshot: what their buildings and roads look like.
    pub fn era_of(&self, owner: Option<PlayerId>) -> u8 {
        owner
            .and_then(|owner| self.looks.get(&owner))
            .map_or(1, |looks| looks.era.max(1))
    }

    /// Every player's era, as of the last snapshot, in player order.
    pub fn eras(&self) -> impl Iterator<Item = (PlayerId, u8)> + '_ {
        self.looks
            .iter()
            .map(|(player, looks)| (*player, looks.era.max(1)))
    }

    pub fn city_types(&self, id: EntityId) -> usize {
        self.city_types.get(&id).map_or(0, BTreeSet::len)
    }

    pub(crate) fn city_has(&self, city: EntityId, kind: BuildingType) -> bool {
        self.city_types
            .get(&city)
            .is_some_and(|types| types.contains(&kind))
    }

    pub fn city_size(&self, id: EntityId, owner: Option<PlayerId>) -> CitySize {
        owner
            .and_then(|id| self.looks.get(&id))
            .map_or(CitySize::Small, |looks| {
                looks.largest_city.with_types(self.city_types(id))
            })
    }

    /// What a unit or building of `owner`'s is called: a unit by its tier
    /// ("Pikeman"), a building by its definition. `None` for resources.
    pub fn name_of(&self, kind: EntityType, owner: Option<PlayerId>) -> Option<String> {
        match kind {
            EntityType::Unit(unit) => self.unit_def_of(owner, unit).map(|def| def.name.clone()),
            EntityType::Building(building) => {
                self.building_def(building).map(|def| def.name.clone())
            }
            EntityType::ResourceNode(_) => None,
        }
    }

    /// Ages and technologies (from `techs.roe`).
    pub fn tech_tree(&self) -> &sim::TechTree {
        &self.data.tech_tree
    }

    /// Whether a player in `age` may buy and sell `resource` at a market.
    pub fn market_trades(&self, age: &shared::AgeId, resource: shared::ResourceType) -> bool {
        self.data.market_trades(age, resource)
    }

    /// `player`'s modifiers as `snapshot` shows them: their research, and
    /// the wonders they hold finished and settled, as the sim works them
    /// out.
    pub fn modifiers(&self, player: &PlayerSnapshot, snapshot: &WorldSnapshot) -> sim::Modifiers {
        sim::Modifiers::of_snapshot(player, &snapshot.entities, &self.data)
    }

    /// How many wonders `player` holds as `snapshot` shows them, finished
    /// and settled: the ones whose bonuses count, and that count towards
    /// winning a match won by wonders.
    pub fn wonders_held(&self, player: PlayerId, snapshot: &WorldSnapshot) -> u32 {
        sim::wonders_held(&snapshot.entities, player, &self.data).len() as u32
    }

    /// The buildings researching `tech` unlocks (`unlocked_by` in
    /// `buildings.roe`).
    pub fn unlocked_by(&self, tech: &str) -> Vec<&shared::BuildingDef> {
        self.data.unlocked_by(tech)
    }

    /// Why `building` can't be built yet by a player who has `researched`
    /// these: "Needs Market Days (Commerce research at a library)".
    pub fn locked_because(&self, building: BuildingType, researched: &[String]) -> Option<String> {
        let tech = self.building_def(building)?.locked_for(researched)?;
        let Some(def) = self.tech_tree().get_tech(tech) else {
            return Some(format!("Needs {tech}"));
        };
        let place = self
            .building_def(def.researched_at)
            .map_or_else(|| "library".to_owned(), |at| at.name.to_lowercase());
        let line = def.line.as_deref().map_or(String::new(), |line| {
            let mut chars = line.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>() + " ")
                .unwrap_or_default()
        });
        Some(format!("Needs {} ({line}research at a {place})", def.name))
    }

    /// What `player` holds as `snapshot` shows it, as requirements count
    /// it: the sim reckons the same when a foundation is laid
    /// (`shared::Holdings`).
    pub fn holdings(&self, player: PlayerId, snapshot: &WorldSnapshot) -> shared::Holdings {
        let standing = snapshot
            .entities
            .iter()
            .filter_map(|e| match e.entity_type {
                EntityType::Building(kind)
                    if e.construction.is_none() && e.assimilating.is_none() =>
                {
                    Some((kind, e.owner?, e.position[0], e.position[2]))
                }
                _ => None,
            });
        let units = snapshot
            .entities
            .iter()
            .filter_map(|e| match e.entity_type {
                EntityType::Unit(kind) => Some((kind, e.owner?)),
                _ => None,
            });
        let state = snapshot
            .players
            .iter()
            .find(|p| p.id == player)
            .map(shared::Standing::of_snapshot)
            .unwrap_or_default();
        shared::Holdings::of(player, &self.territory, standing, units).standing(state)
    }

    /// What `building` requires of a player with `holdings`, line by line,
    /// each with whether they have it. Empty for a building that asks for
    /// nothing, and in a match played without requirements.
    pub fn checklist(&self, building: BuildingType, holdings: &shared::Holdings) -> Vec<Checked> {
        if !self.requirements {
            return Vec::new();
        }
        let Some(def) = self.building_def(building) else {
            return Vec::new();
        };
        checked(&def.requires, holdings)
    }

    /// The match's goals, in the data's order: none in a match played
    /// without them.
    pub fn goals(&self) -> &[shared::GoalDef] {
        if self.goals {
            &self.data.goals
        } else {
            &[]
        }
    }

    /// The goal with id `id`, in a match played with goals.
    pub fn goal(&self, id: &str) -> Option<&shared::GoalDef> {
        self.goals().iter().find(|goal| goal.id == id)
    }

    /// The first thing `building` requires that `player` lacks, as the
    /// placement ghost says it: "Requires 6 farms (4 of 6)".
    pub fn requires_first(
        &self,
        building: BuildingType,
        player: PlayerId,
        snapshot: &WorldSnapshot,
    ) -> Option<String> {
        if !self.requirements || self.building_def(building)?.requires.is_empty() {
            return None;
        }
        let holdings = self.holdings(player, snapshot);
        let lacking = self
            .checklist(building, &holdings)
            .into_iter()
            .find(|line| !line.met)?;
        // "A granary" reads on as "Requires a granary".
        let mut text = lacking.text.chars();
        let first = text.next()?.to_lowercase();
        Some(format!(
            "Requires {}",
            first.chain(text).collect::<String>()
        ))
    }

    /// Every player's borders, as of the last snapshot.
    pub fn territory(&self) -> &Territory {
        &self.territory
    }

    /// Every road on the map, as of the last snapshot. The sim walks units
    /// along the same roads on the next tick.
    pub fn roads(&self) -> &RoadNetwork {
        &self.roads
    }

    /// The tiles buildings stand on, even in part (finished or not), each
    /// with its building's centre and half side, as of the roads' snapshot:
    /// the roads that ring them are drawn tight to their walls.
    pub fn buildings(&self) -> &BTreeMap<(i32, i32), BuildingWalls> {
        &self.buildings
    }

    /// A digest of [`Self::buildings`] and [`Self::node_tiles`]: what the
    /// roads are drawn round.
    pub fn buildings_digest(&self) -> u64 {
        self.buildings_digest
    }

    /// The tiles solid resource nodes (trees, peaks) stand on.
    pub fn node_tiles(&self) -> &BTreeSet<(i32, i32)> {
        &self.node_tiles
    }

    /// Bring the borders up to date with `snapshot`: every finished town
    /// center claims land, as far as its owner's research reaches and its
    /// city's castle pushes it, as in the sim's `territory_system`.
    pub(crate) fn observe(&mut self, snapshot: &WorldSnapshot) {
        self.data.unit_defs.set_rulers(
            &self.data.empires,
            snapshot
                .players
                .iter()
                .filter_map(|p| Some((p.id, p.ruler.as_ref()?))),
        );
        // Every player's modifiers, once: their borders, era and tiers.
        let mods: BTreeMap<PlayerId, sim::Modifiers> = snapshot
            .players
            .iter()
            .map(|player| {
                (
                    player.id,
                    sim::Modifiers::of_snapshot(player, &snapshot.entities, &self.data),
                )
            })
            .collect();
        self.looks = snapshot
            .players
            .iter()
            .map(|player| {
                let tiers = mods
                    .get(&player.id)
                    .map(|mods| mods.unit_tiers.clone())
                    .unwrap_or_default();
                let mut looks = Looks::new(&self.data, &player.current_age.0, tiers);
                for def in self.data.unit_defs.player_signatures(player.id) {
                    if looks.tiers.get(&def.unit_type).copied().unwrap_or(1) == def.tier {
                        looks.signatures[def.unit_type as usize] =
                            def.signature.as_ref().map(|s| s.art);
                    }
                }
                (player.id, looks)
            })
            .collect();
        let reach = |owner: PlayerId| {
            mods.get(&owner)
                .map(sim::Modifiers::reach)
                .unwrap_or_default()
        };
        // Town centers' claims, pushed out by castles and temples, as the
        // sim works them out.
        let claims: Vec<Claim> =
            sim::systems::snapshot_claims(&snapshot.entities, &self.data, reach);
        if claims != self.territory.claims() {
            self.territory = Territory::compute(self.map.half(), &claims);
            self.chronicle.note(snapshot.tick, &claims);
        }
        // Count finished, settled neighbours only. Use the same ownership,
        // radius and tie break as the city's economic bonuses. Rebuild on
        // capture/settling as well as construction, even if roads didn't change.
        self.city_types.clear();
        for piece in &snapshot.entities {
            let (EntityType::Building(kind), Some(owner)) = (piece.entity_type, piece.owner) else {
                continue;
            };
            if kind == BuildingType::TownCenter
                || kind.is_wall()
                || piece.construction.is_some()
                || piece.assimilating.is_some()
            {
                continue;
            }
            if let Some(city) = self
                .territory
                .city_at(owner, piece.position[0], piece.position[2])
            {
                self.city_types
                    .entry(EntityId(city.id))
                    .or_default()
                    .insert(kind);
            }
        }
        self.lay_roads(snapshot);
    }

    /// Include foundations as obstacles, and give gates their real passability.
    pub(crate) fn road_sites<'a>(
        &'a self,
        snapshot: &'a WorldSnapshot,
    ) -> impl Iterator<Item = (BuildingType, RoadSite)> + 'a {
        snapshot.entities.iter().filter_map(move |entity| {
            let EntityType::Building(building) = entity.entity_type else {
                return None;
            };
            Some((
                building,
                RoadSite {
                    id: entity.id.0,
                    owner: entity.owner,
                    town_center: building == BuildingType::TownCenter,
                    x: entity.position[0],
                    z: entity.position[2],
                    footprint: self.building_def(building)?.footprint,
                    finished: entity.construction.is_none(),
                    barrier: shared::Barrier::of(building),
                },
            ))
        })
    }

    /// Bring the roads up to date with `snapshot` and the borders, as the
    /// sim's `road_system` does.
    fn lay_roads(&mut self, snapshot: &WorldSnapshot) {
        let sites = || self.road_sites(snapshot);
        let nodes = || {
            self.nodes
                .iter()
                .map(|node| (node.resource, node.position[0], node.position[2]))
        };
        let mut print = RoadFingerprint::new(&self.map, &self.territory);
        // Two sites can have identical footprints and different approaches.
        let mut kinds = StateHasher::default();
        for (kind, site) in sites() {
            kinds.u64(site.id);
            kinds.u8(kind as u8);
            print.site(&site);
        }
        for (resource, x, z) in nodes() {
            print.node(resource, x, z);
        }
        let trade_roads = || {
            snapshot
                .players
                .iter()
                .flat_map(|player| player.trade_roads.iter().map(|(a, b)| (a.0, b.0)))
        };
        for (a, b) in trade_roads() {
            print.trade_road(a, b);
        }
        let print = (print, kinds.finish());
        if self.road_print == Some(print) {
            return;
        }
        let mut kinds = BTreeMap::new();
        let sites = sites().map(|(kind, site)| {
            kinds.insert(site.id, kind);
            site
        });
        let inputs = RoadInputs::new(sites, nodes()).with_trade_roads(trade_roads());
        self.buildings = inputs
            .sites()
            .iter()
            .flat_map(|site| {
                let walls = BuildingWalls {
                    x: site.x,
                    z: site.z,
                    half: site.footprint as f32 / 2.0,
                    finished: site.finished,
                    is_wall: site.barrier != shared::Barrier::None,
                    paved: streets::paved(kinds[&site.id]),
                };
                footprint_tiles(site.footprint, site.x, site.z).map(move |tile| (tile, walls))
            })
            .collect();
        let mut hasher = StateHasher::default();
        for (&(x, z), walls) in &self.buildings {
            hasher.u8(walls.paved as u8);
            hasher.u8(walls.is_wall as u8);
            hasher.i32(x);
            hasher.i32(z);
            hasher.u64(u64::from(walls.x.to_bits()) << 32 | u64::from(walls.z.to_bits()));
            hasher.u64(u64::from(walls.half.to_bits()) << 1 | u64::from(walls.finished));
        }
        self.node_tiles = inputs.nodes().iter().copied().collect();
        hasher.len(self.node_tiles.len());
        for &(x, z) in &self.node_tiles {
            hasher.i32(x);
            hasher.i32(z);
        }
        (self.roads, self.streets) =
            streets::layout(&self.roads, &self.map, &self.territory, inputs, &kinds);
        for (&(x, z), &finish) in &self.streets {
            hasher.i32(x);
            hasher.i32(z);
            hasher.u8(finish as u8);
        }
        self.buildings_digest = hasher.finish();
        self.road_print = Some(print);
    }
}

/// Client-side view of the authoritative sim.
///
/// `SimRuntime` owns a Bevy `App`, and that app is not `Send`. The session
/// therefore lives in a non-send resource and is stepped on the main thread.
pub struct SimSession {
    pub(crate) feedback: crate::input::orders::Feedback,
    pub(crate) naval_fire: naval::Fire,
    /// The sim, in a single-player match. `None` in a multiplayer match,
    /// where the server runs it.
    pub runtime: Option<sim::SimRuntime>,
    /// The match's map, definitions and borders. `Some` while a match runs.
    pub info: Option<MatchInfo>,
    /// Whether a server runs this match.
    pub remote: bool,
    /// Orders waiting to go to the server (multiplayer only).
    pub outgoing: Vec<GameCommand>,
    /// What the server has sent and is not shown yet (multiplayer only).
    pub(crate) playout: playout::Playout,
    /// The world here is no longer the one the server has: an update was
    /// missed or misapplied, and only a new keyframe puts it right
    /// (multiplayer only).
    pub out_of_step: bool,
    pub tick_rate: u32,
    /// Frame time not yet spent on ticks (single-player only).
    pub accumulator: f32,
    /// 0 at the previous snapshot, 1 at the current snapshot.
    pub alpha: f32,
    pub previous: Option<WorldSnapshot>,
    pub current: Option<WorldSnapshot>,
    pub next_sequence: u64,
    pub player: PlayerId,
    pub started: bool,
    /// The seed the current match was started from: its map and its
    /// opponents' temperaments follow from it.
    pub seed: u64,
    /// The match was carried on from a save (`crate::save_load`), not
    /// begun: nothing introduces it, and the fog starts from what the
    /// player had explored.
    pub loaded: bool,
    /// The match was played on before it was first shown (the town a later
    /// part of the tutorial starts from): the fog starts from what the
    /// player's units saw meanwhile.
    pub prepared: bool,
    /// A replay being watched (`crate::replay`): the sim plays a recorded
    /// match again, takes no orders, and the match is neither saved nor
    /// reported.
    pub watching: Option<crate::replay::Playback>,
}

impl Default for SimSession {
    fn default() -> Self {
        Self {
            feedback: default(),
            naval_fire: default(),
            runtime: None,
            info: None,
            remote: false,
            outgoing: Vec::new(),
            playout: default(),
            out_of_step: false,
            tick_rate: DEFAULT_TICK_RATE,
            accumulator: 0.0,
            alpha: 1.0,
            previous: None,
            current: None,
            next_sequence: 0,
            player: PlayerId::PLAYER_1,
            started: false,
            seed: 0,
            loaded: false,
            prepared: false,
            watching: None,
        }
    }
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn place_dev_capture_on_land(map: &GameMap, snapshot: &mut WorldSnapshot) {
    if snapshot.entities.is_empty() {
        return;
    }
    let (mut sx, mut sz, mut n) = (0.0_f64, 0.0_f64, 0.0_f64);
    for entity in &snapshot.entities {
        sx += f64::from(entity.position[0]);
        sz += f64::from(entity.position[2]);
        n += 1.0;
    }
    let cx = (sx / n).round() as i32;
    let cz = (sz / n).round() as i32;
    if map.is_land(cx as f32, cz as f32) {
        return;
    }
    let half = map.half();
    for radius in 1..=half {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs() != radius && dz.abs() != radius {
                    continue;
                }
                let tx = cx + dx;
                let tz = cz + dz;
                if !map.on_map(tx as f32, tz as f32) {
                    continue;
                }
                if map.is_land(tx as f32, tz as f32) {
                    let ox = (tx - cx) as f32;
                    let oz = (tz - cz) as f32;
                    for entity in &mut snapshot.entities {
                        entity.position[0] += ox;
                        entity.position[2] += oz;
                    }
                    return;
                }
            }
        }
    }
}

/// Put the dockyard on the shore nearest player 1's start, and the land
/// units on the water just off it. An open map is land with no shore, so
/// the capture uses an islands map.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn place_army_on_water(map: &GameMap, snapshot: &mut WorldSnapshot) {
    use shared::Domain;

    let start = map.starts().first().copied().unwrap_or((0.0, 0.0));
    let Some(water) = map.nearest_for(Domain::Sea, start.0, start.1, 64) else {
        warn!("army_afloat: no water within 64 tiles of the start");
        return;
    };
    // The last dry tile walking from that water back toward the start.
    let (vx, vz) = (start.0 - water.0, start.1 - water.1);
    let len = (vx * vx + vz * vz).sqrt().max(0.01);
    let (ux, uz) = (vx / len, vz / len);
    let mut land = start;
    for step in 1..12 {
        let x = water.0 + ux * step as f32;
        let z = water.1 + uz * step as f32;
        if map.is_land(x, z) {
            land = (x, z);
            break;
        }
    }
    // One tile further inland, so a three-tile dockyard sits on the shore
    // instead of in the sea.
    let dock = (land.0 + ux, land.1 + uz);
    let dock = if map.is_land(dock.0, dock.1) {
        dock
    } else {
        land
    };
    // Across the shore. Units stand on water, spread along it.
    let (px, pz) = (-uz, ux);
    let spreads = [-3.4_f32, -1.15, 1.15, 3.4];
    let mut unit_i = 0usize;
    for entity in &mut snapshot.entities {
        match entity.entity_type {
            EntityType::Building(BuildingType::Dockyard) => {
                entity.position = [dock.0, 0.0, dock.1];
            }
            EntityType::Unit(_) => {
                let along = spreads[unit_i % spreads.len()];
                unit_i += 1;
                // Two tiles out, then three if that cell is still dry.
                let mut at = (water.0 + px * along, water.1 + pz * along);
                if map.is_land(at.0, at.1) {
                    at = (
                        water.0 - ux * 2.0 + px * along,
                        water.1 - uz * 2.0 + pz * along,
                    );
                }
                entity.position = [at.0, 0.0, at.1];
                info!(
                    "army_afloat unit at ({:.1}, {:.1}) water {}",
                    at.0,
                    at.1,
                    !map.is_land(at.0, at.1)
                );
            }
            _ => {}
        }
    }
    info!(
        "army_afloat dockyard at ({:.1}, {:.1}) land {} water tile ({:.1}, {:.1})",
        dock.0,
        dock.1,
        map.is_land(dock.0, dock.1),
        water.0,
        water.1
    );
}

impl SimSession {
    /// Freeze a staged or simulated scene for `--dev-capture` at one snapshot.
    #[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
    pub fn start_dev_capture(
        &mut self,
        tick_rate: u32,
        seed: u64,
        setup: &SkirmishSetup,
        scene: &str,
    ) {
        let tick_rate = tick_rate.max(1);
        let mut chronicle = Chronicle::default();
        // Held still, but there for a script that lets the match go on.
        let mut held = None;
        let (mut snapshot, nodes, rares) = match scene {
            "streets_ai" => {
                let (mut runtime, _) = sim::SimRuntime::start_skirmish(tick_rate, seed, setup);
                let ticks = std::env::var("ROE_CAPTURE_TICK")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(240 * tick_rate);
                for _ in 0..ticks {
                    runtime.step();
                }
                runtime.capture_snapshot();
                (
                    runtime.get_snapshot().cloned().expect("skirmish snapshot"),
                    runtime.nodes().to_vec(),
                    runtime.rares().to_vec(),
                )
            }
            "streets" => {
                let (snapshot, nodes) = crate::dev_capture::streets();
                (snapshot, nodes, Vec::new())
            }
            _ if scene.starts_with("hud_") => {
                let (mut runtime, _) = sim::SimRuntime::start_skirmish(tick_rate, seed, setup);
                // The borders are watched as a player's game would.
                let placed = (runtime.nodes().to_vec(), runtime.rares().to_vec());
                let mut info = MatchInfo::new(seed, setup, placed);
                crate::dev_capture::hud::play(&mut runtime, |world| info.observe(world));
                chronicle = info.chronicle;
                let runtime = held.insert(runtime);
                (
                    runtime.get_snapshot().cloned().expect("skirmish snapshot"),
                    runtime.nodes().to_vec(),
                    runtime.rares().to_vec(),
                )
            }
            _ if crate::dev_capture::air::is_air(scene) => {
                let (runtime, _) = sim::SimRuntime::start_skirmish(tick_rate, seed, setup);
                let (nodes, rares) = (runtime.nodes().to_vec(), runtime.rares().to_vec());
                let info = MatchInfo::new(seed, setup, (nodes.clone(), rares.clone()));
                (crate::dev_capture::air::open(runtime, info), nodes, rares)
            }
            _ => (
                crate::dev_capture::snapshot_for_scene(scene),
                Vec::new(),
                Vec::new(),
            ),
        };
        let mut info = MatchInfo::new(seed, setup, (nodes, rares));
        info.chronicle = chronicle;
        match scene {
            "army_afloat" => place_army_on_water(info.map(), &mut snapshot),
            "waterfront" | "streets" | "streets_ai" | "fleet" | "signature_fleet"
            | "signature_navy" | "groves" => {} // Already placed on the actual map.
            _ if crate::dev_capture::hud::in_a_match(scene) => {}
            _ => place_dev_capture_on_land(info.map(), &mut snapshot),
        }
        *self = Self {
            runtime: held,
            info: Some(info),
            tick_rate,
            started: true,
            seed,
            player: if crate::dev_capture::hud::in_a_match(scene) {
                crate::dev_capture::hud::VIEWER
            } else {
                PlayerId::PLAYER_1
            },
            ..Self::default()
        };
        self.show(snapshot, true);
    }

    /// Real single-player first snapshot for `empire_wall_*` dev captures,
    /// with player 1's entire border walled by `wall_plan` in `age_id`.
    #[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
    pub fn start_empire_wall_capture(
        &mut self,
        tick_rate: u32,
        seed: u64,
        setup: &SkirmishSetup,
        age_id: &str,
    ) {
        let tick_rate = tick_rate.max(1);
        let (mut runtime, layout) = sim::SimRuntime::start_skirmish(tick_rate, seed, setup);
        runtime.capture_snapshot();
        let mut snapshot = runtime.get_snapshot().cloned().expect("skirmish snapshot");
        let placed = (runtime.nodes().to_vec(), runtime.rares().to_vec());
        let mut info = MatchInfo::new(seed, setup, placed);
        info.observe(&snapshot);
        crate::dev_capture::wall_real_empire_snapshot(&mut snapshot, &info, layout.start, age_id);
        info.observe(&snapshot);
        *self = Self {
            runtime: None,
            info: Some(info),
            tick_rate,
            started: true,
            seed,
            ..Self::default()
        };
        self.show(snapshot, true);
    }

    /// Start a match from `setup`. The local player is player 1; computer
    /// opponents take the ids after it and play inside the sim.
    pub fn start_skirmish(&mut self, tick_rate: u32, seed: u64, setup: &SkirmishSetup) {
        let tick_rate = tick_rate.max(1);
        let (mut runtime, _) = sim::SimRuntime::start_skirmish(tick_rate, seed, setup);
        runtime.capture_snapshot();
        let snap = runtime.get_snapshot().cloned();
        let placed = (runtime.nodes().to_vec(), runtime.rares().to_vec());
        let info = MatchInfo::on_map(runtime.map().clone(), setup, placed);
        *self = Self {
            runtime: Some(runtime),
            info: Some(info),
            tick_rate,
            started: true,
            seed,
            ..Self::default()
        };
        if let Some(snap) = snap {
            self.show(snap, true);
        }
    }

    /// Carry on the match a save held, its sim already restored.
    pub fn start_saved(&mut self, loaded: crate::save_load::Loaded) {
        let crate::save_load::Loaded {
            mut runtime,
            tick_rate,
            seed,
            setup,
            next_sequence,
            view,
            ..
        } = loaded;
        runtime.capture_snapshot();
        let snap = runtime.get_snapshot().cloned();
        let placed = (runtime.nodes().to_vec(), runtime.rares().to_vec());
        let mut info = MatchInfo::new(seed, &setup, placed);
        info.chronicle = view.borders;
        *self = Self {
            runtime: Some(runtime),
            info: Some(info),
            tick_rate: tick_rate.max(1),
            started: true,
            seed,
            loaded: true,
            // After every order the save holds, so none of the player's new
            // ones is taken for an older one.
            next_sequence,
            ..Self::default()
        };
        self.feedback.marches = view.marches;
        if let Some(snap) = snap {
            self.show(snap, true);
        }
    }

    /// Enter a match a server runs, as `player`. There is nothing to show
    /// until the first [`Self::keyframe`].
    pub fn start_remote(
        &mut self,
        tick_rate: u32,
        seed: u64,
        setup: &SkirmishSetup,
        player: PlayerId,
    ) {
        // The server sends neither the map nor what stands on it.
        let placed = MatchInfo::placed(seed, setup);
        *self = Self {
            info: Some(MatchInfo::new(seed, setup, placed)),
            remote: true,
            tick_rate: tick_rate.max(1),
            player,
            started: true,
            seed,
            ..Self::default()
        };
    }

    /// The whole world, from the server. Shown at once, with nothing to
    /// interpolate from.
    pub fn keyframe(&mut self, snapshot: WorldSnapshot) {
        if self.remote {
            self.playout.restart();
            self.out_of_step = false;
            self.show(snapshot, true);
        }
    }

    /// One tick's changes, from the server. They are shown when it is their
    /// turn ([`Self::follow`]).
    pub fn receive(&mut self, update: protocol::SnapshotDelta) {
        // Not those sent before the keyframe, or after leaving the match.
        if self.remote && self.started && self.current.is_some() {
            self.playout
                .arrived(update, 1.0 / f64::from(self.tick_rate));
        }
    }

    /// Let `seconds` of a match a server runs pass, and bring the world to
    /// where the picture is to be then (`session/playout.rs`).
    fn follow(&mut self, seconds: f32) {
        let step = 1.0 / f64::from(self.tick_rate);
        let due = self.playout.advance(f64::from(seconds), step, self.tick());
        if !self.bring_on(due.updates) {
            self.out_of_step = true;
        }
        let now = self.tick();
        let before = self.previous.as_ref().map_or(now, |world| world.tick);
        self.alpha = if before < now {
            ((due.moment - before as f64) / (now - before) as f64).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
    }

    /// Bring the world on by `updates`, and show the last. Returns false if
    /// the result is not the world the server has.
    ///
    /// Usually there is one or none. After a break in the line, or a while
    /// in a browser's background tab, there are hundreds. All that follows
    /// from a world (the borders, the roads, the towns) takes far longer to
    /// work out than the world itself, so it is done for the last one only,
    /// as [`Self::advance`] does with several ticks in a frame.
    fn bring_on(&mut self, updates: Vec<protocol::SnapshotDelta>) -> bool {
        let Some(mut world) = self.current.clone().filter(|_| !updates.is_empty()) else {
            return true;
        };
        let mut matches = true;
        let mut updates = updates.into_iter().peekable();
        while let Some(update) = updates.next() {
            if update.tick <= world.tick {
                continue;
            }
            matches &= update.tick == world.tick + 1;
            let hash = update.hash;
            let passed = self.tick() != world.tick;
            // A long network backlog should not discharge all at once.
            // Show at most the last five ticks, as in a local match.
            if passed && updates.len() < 4 {
                self.naval_fire.observe(&world, self.current.as_ref());
            }
            if passed && updates.peek().is_none() {
                // What the picture moves on from.
                self.feedback
                    .observe(&world, self.current.as_ref(), self.player, self.tick_rate);
                self.current = Some(world.clone());
            } else if passed && world.tick % CHRONICLE_TICKS == 0 {
                // For the map of how the borders moved, at the match's end.
                if let Some(info) = self.info.as_mut() {
                    info.observe(&world);
                }
            }
            protocol::apply(&mut world, update);
            matches &= hash.is_none_or(|hash| hash == world.compute_hash());
        }
        if world.tick > self.tick() {
            self.show(world, false);
        }
        matches
    }

    /// Make `snapshot` the current one. `jump` shows it at once; otherwise
    /// the picture moves to it from the one before.
    pub(crate) fn show(&mut self, snapshot: WorldSnapshot, jump: bool) {
        if jump {
            self.naval_fire.clear();
        } else {
            self.naval_fire.observe(&snapshot, self.current.as_ref());
        }
        if let Some(info) = self.info.as_mut() {
            info.observe(&snapshot);
        }
        self.feedback.observe(
            &snapshot,
            self.current.as_ref(),
            self.player,
            self.tick_rate,
        );
        self.previous = if jump {
            Some(snapshot.clone())
        } else {
            self.current.take()
        };
        self.current = Some(snapshot);
        if jump {
            self.accumulator = 0.0;
            self.alpha = 1.0;
        }
    }

    /// Order `command` for the local player: stamped for the next tick of
    /// the local sim, or queued for the server, which stamps it itself.
    pub fn enqueue(&mut self, command: GameCommand) {
        // A replay plays only recorded orders. A draw is final.
        if self.watching() || self.current.as_ref().is_some_and(WorldSnapshot::drawn) {
            return;
        }
        if self.remote && self.started || !self.remote && self.runtime.is_some() {
            self.feedback.issued(&command, self.current.as_ref());
        }
        if self.remote {
            if self.started {
                self.outgoing.push(command);
            }
            return;
        }
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        let tick = runtime.current_tick().saturating_add(1);
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        runtime.enqueue_commands(vec![StampedCommand::new(
            tick,
            self.player,
            sequence,
            command,
        )]);
    }

    pub fn tick(&self) -> u64 {
        self.current.as_ref().map_or(0, |snapshot| snapshot.tick)
    }

    /// Orders run after the current snapshot. Once the last protected
    /// tick has run, an order for the next tick can start a fight.
    pub(crate) fn peace_ticks_left(&self) -> u64 {
        self.info.as_ref().map_or(0, |info| {
            info.setup()
                .rules
                .peace
                .ticks(self.tick_rate)
                .saturating_sub(self.tick())
        })
    }

    /// Spend `seconds` of frame time on whole ticks of the local sim, at
    /// most `most` in one frame, and set how far between the last two ticks
    /// the picture is.
    ///
    /// A frame that runs several ticks still leaves the picture moving
    /// between the last two, like any other: below 20 frames a second every
    /// frame is one of those, and jumping to the newest tick on each made
    /// everything move in jerks.
    pub(crate) fn advance(&mut self, seconds: f32, most: u32) {
        if self.current.as_ref().is_some_and(WorldSnapshot::drawn) {
            self.alpha = 1.;
            return;
        }
        let step = 1.0 / self.tick_rate as f32;
        // A long stall is not made up: the match runs at most five ticks
        // behind the clock.
        self.accumulator = (self.accumulator + seconds).min(step * 5.0);
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        // (A hair over, so five ticks' worth of time is five ticks whatever
        // the rounding.)
        let ticks = ((self.accumulator / step + 1e-4) as u32).min(most);
        self.accumulator = (self.accumulator - ticks as f32 * step).max(0.0);
        // The tick before the last one run, when this frame runs more than
        // one: what the picture moves on from.
        let mut before = None;
        for tick in 0..ticks {
            if tick > 0 {
                if let Some(world) = runtime.get_snapshot() {
                    self.naval_fire.observe(world, self.current.as_ref());
                }
            }
            if ticks > 1 && tick + 1 == ticks {
                before = runtime.get_snapshot().cloned();
            }
            runtime.step();
        }
        if ticks > 0 {
            if let Some(last) = runtime.get_snapshot().cloned() {
                if before.is_some() {
                    self.current = before;
                }
                self.show(last, false);
            }
        }
        self.alpha = (self.accumulator / step).clamp(0.0, 1.0);
    }
}

/// The computer opponents of the match `setup` describes: the players after
/// the humans.
pub fn computer_players(setup: &SkirmishSetup) -> Vec<(PlayerId, AiDifficulty)> {
    (setup.human_count() + 1..=setup.player_count())
        .map(|id| (PlayerId(id), setup.difficulty))
        .collect()
}

/// Who sits in one seat of the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatKind {
    /// The local player.
    Human,
    /// Another human, in a multiplayer match.
    Other,
    Computer(AiDifficulty),
}

/// One empire in the match, for the HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    pub player: PlayerId,
    pub kind: SeatKind,
    /// The player's name in a multiplayer match; empty otherwise.
    pub name: String,
    /// Empire name, or a plain label when the player picked none.
    pub empire: String,
    /// The empire led, if any: where its city names come from.
    pub empire_id: Option<shared::EmpireId>,
    /// Leader name; empty when there is none.
    pub leader: String,
    /// The look of the empire's buildings and citizens.
    pub culture: shared::Culture,
}

/// The empires in the current match, in player order, as the sim seats
/// them (`sim::rulers_of`): names, leaders and looks for the HUD. The
/// bonuses come with each player's snapshot (`PlayerSnapshot::ruler`).
#[derive(Resource, Debug, Clone, Default)]
pub struct MatchRoster {
    pub seats: Vec<Seat>,
}

impl MatchRoster {
    /// How notices name `player`'s empire: "the Russian Empire", or "Empire
    /// 3" for one with no name.
    pub fn empire_name(&self, player: PlayerId) -> String {
        match self.seats.iter().find(|seat| seat.player == player) {
            Some(seat) if seat.empire_id.is_some() => format!("the {}", seat.empire),
            Some(seat) => seat.empire.clone(),
            None => format!("Player {}", player.0),
        }
    }

    /// Seat the players of the match against computers that `setup`
    /// describes, seeded with `seed`: the local player, then each opponent
    /// with the empire the sim deals it (`sim::rulers_of`).
    pub fn build(setup: &SkirmishSetup, seed: u64, empires: &EmpireData) -> Self {
        let led = sim::rulers_of(setup, seed, empires);
        let mine = sim::ruler_of(&led, PlayerId::PLAYER_1);
        let mut seats = vec![human_seat(
            PlayerId::PLAYER_1,
            SeatKind::Human,
            "",
            mine.map(|ruler| (&ruler.empire, &ruler.leader)),
            empires,
        )];
        seats.extend(computer_seats(setup, &led, empires));
        Self { seats }
    }

    /// Seat the players of a saved match carried on: as [`Self::build`]
    /// does, but each computer opponent leads who `led` says it led when
    /// the match was saved (the sim's own record, from its snapshot),
    /// whatever the sim would deal it today. Another version of the game, or
    /// one with an empire more, deals them differently, and the opponents
    /// must not change empires with it.
    pub fn resume(
        setup: &SkirmishSetup,
        seed: u64,
        empires: &EmpireData,
        led: &[(PlayerId, Option<shared::Ruler>)],
    ) -> Self {
        let mut roster = Self::build(setup, seed, empires);
        for seat in &mut roster.seats {
            let SeatKind::Computer(difficulty) = seat.kind else {
                continue;
            };
            if let Some((_, ruler)) = led.iter().find(|(id, _)| *id == seat.player) {
                *seat = computer_seat(seat.player, difficulty, ruler.as_ref(), empires);
            }
        }
        roster
    }

    /// Seat the humans of a multiplayer match as they chose in the lobby,
    /// `you` being the local player, then each computer opponent with the
    /// empire the server's sim deals it, from the same `setup` and `seed`
    /// (`sim::rulers_of`).
    pub fn multiplayer(
        humans: &[protocol::SeatInfo],
        you: PlayerId,
        setup: &SkirmishSetup,
        seed: u64,
        empires: &EmpireData,
    ) -> Self {
        let mut seats: Vec<Seat> = humans
            .iter()
            .map(|seat| {
                let kind = if seat.player == you {
                    SeatKind::Human
                } else {
                    SeatKind::Other
                };
                let choice = seat.choice.empire.as_ref().zip(seat.choice.leader.as_ref());
                human_seat(seat.player, kind, &seat.name, choice, empires)
            })
            .collect();

        let led = sim::rulers_of(setup, seed, empires);
        seats.extend(computer_seats(setup, &led, empires));
        Self { seats }
    }

    pub fn seat(&self, player: PlayerId) -> Option<&Seat> {
        self.seats.iter().find(|seat| seat.player == player)
    }
}

/// A human's seat, leading the empire and leader they chose, if any.
fn human_seat(
    player: PlayerId,
    kind: SeatKind,
    name: &str,
    choice: Option<(&shared::EmpireId, &shared::LeaderId)>,
    empires: &EmpireData,
) -> Seat {
    let empire = choice.and_then(|(empire, _)| empires.get_empire(empire));
    let leader = choice
        .and_then(|(_, leader)| empires.get_leader(leader))
        .map(|(_, leader)| leader.name.clone());
    let unnamed = match kind {
        SeatKind::Human => "Your Empire".to_owned(),
        _ => format!("Empire {}", player.0),
    };
    Seat {
        player,
        kind,
        name: name.to_owned(),
        empire: empire.map_or(unnamed, |empire| empire.name.clone()),
        empire_id: empire.map(|empire| empire.id.clone()),
        leader: leader.unwrap_or_default(),
        culture: empire.map_or_else(shared::Culture::default, |empire| empire.culture),
    }
}

/// Seats for the computer opponents of the match `setup` describes, each
/// leading who it has in `led` (`sim::rulers_of`), so the roster names the
/// empire whose bonuses it has.
fn computer_seats(
    setup: &SkirmishSetup,
    led: &[Option<shared::Ruler>],
    empires: &EmpireData,
) -> Vec<Seat> {
    computer_players(setup)
        .into_iter()
        .map(|(id, difficulty)| computer_seat(id, difficulty, sim::ruler_of(led, id), empires))
        .collect()
}

/// A computer opponent's seat, leading `ruler`'s empire as its leader.
fn computer_seat(
    id: PlayerId,
    difficulty: AiDifficulty,
    ruler: Option<&shared::Ruler>,
    empires: &EmpireData,
) -> Seat {
    let empire = ruler.and_then(|ruler| empires.get_empire(&ruler.empire));
    let leader = ruler
        .and_then(|ruler| empires.get_leader(&ruler.leader))
        .map(|(_, leader)| leader);
    Seat {
        player: id,
        kind: SeatKind::Computer(difficulty),
        name: String::new(),
        empire: empire.map_or_else(|| format!("Empire {}", id.0), |empire| empire.name.clone()),
        empire_id: empire.map(|empire| empire.id.clone()),
        leader: leader.map(|leader| leader.name.clone()).unwrap_or_default(),
        culture: empire.map_or_else(shared::Culture::default, |empire| empire.culture),
    }
}

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_non_send(SimSession::default())
            .init_resource::<MatchRoster>()
            .add_systems(OnEnter(GameState::InGame), begin_match)
            .add_systems(
                Update,
                drive_sim.after(crate::input::handle_pointer).run_if(
                    // The session is not `Send`, so a run condition must not
                    // read it: conditions are checked off the main thread.
                    // `drive_sim` decides for itself what a pause means.
                    in_state(GameState::InGame).or_else(in_state(GameState::Paused)),
                ),
            );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn begin_match(
    mut session: NonSendMut<SimSession>,
    mut pending: NonSendMut<crate::save_load::PendingLoad>,
    mut setup: ResMut<GameSetupData>,
    empires: Option<Res<EmpireData>>,
    mut roster: ResMut<MatchRoster>,
    mut selection: ResMut<crate::input::SelectionState>,
    mut cities: ResMut<crate::cities::CityNames>,
    mut groups: ResMut<crate::control_groups::ControlGroups>,
    mut camera: ResMut<crate::camera::CameraHome>,
    mut autosave: ResMut<crate::save_load::Autosave>,
    mut pins: ResMut<crate::ui::Pins>,
    (mut record, settings, console, mut replays, mut town, mut tutorial): (
        ResMut<crate::history::MatchRecord>,
        Res<crate::settings::Settings>,
        Res<crate::ui::DevConsole>,
        ResMut<crate::replay::PendingReplay>,
        NonSendMut<crate::ui::tutorial::PendingTown>,
        ResMut<crate::ui::Tutorial>,
    ),
    #[cfg(all(not(target_arch = "wasm32"), debug_assertions))] dev_capture: Option<
        Res<crate::dev_capture::DevCapture>,
    >,
) {
    // Resuming from pause, or a multiplayer match `crate::net` has set up.
    if session.started {
        return;
    }
    selection.active_player = PlayerId::PLAYER_1;
    // Ids start over with every match: whatever was selected in the last
    // one is nothing here.
    selection.clear();
    let no_empires = EmpireData::default();
    let empires = empires.as_deref().unwrap_or(&no_empires);
    #[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
    if let Some(capture) = dev_capture {
        autosave.begin(0);
        pins.clear();
        // The scenes stand on the land as it was before fair starts.
        let mut skirmish = SkirmishSetup {
            fair_starts: false,
            geography: shared::Geography::Original,
            ..setup.skirmish_setup()
        };
        let seed = if crate::dev_capture::air::is_air(&capture.scene) {
            crate::dev_capture::air::set_up(&mut skirmish)
        } else {
            crate::dev_capture::DEV_CAPTURE_SEED
        };
        let colors = crate::render::match_colors(setup.color);
        crate::render::set_player_colors(colors);
        if crate::dev_capture::is_real_empire_scene(&capture.scene) {
            session.start_empire_wall_capture(
                DEFAULT_TICK_RATE,
                seed,
                &skirmish,
                crate::dev_capture::empire_scene_age(&capture.scene),
            );
        } else {
            session.start_dev_capture(DEFAULT_TICK_RATE, seed, &skirmish, &capture.scene);
        }
        let hud = crate::dev_capture::hud::in_a_match(&capture.scene);
        if capture.show_hud && !hud {
            selection.select(if capture.scene == "army_afloat" {
                vec![crate::dev_capture::AFLOAT_DOCK]
            } else {
                vec![crate::dev_capture::PANEL_GATE]
            });
        }
        record.begin(&session, None, false, console.changes);
        *roster = if matches!(
            capture.scene.as_str(),
            "medieval_people"
                | "courtyard"
                | "team_colors"
                | "regiments"
                | "losses"
                | "march"
                | "armour"
                | "fleet"
                | "groves"
        ) {
            crate::dev_capture::people_roster(&capture.scene)
        } else {
            MatchRoster::build(&skirmish, seed, empires)
        };
        if hud {
            // The match is seen through the eyes of a computer opponent.
            let me = session.player;
            selection.active_player = me;
            for seat in &mut roster.seats {
                seat.kind = if seat.player == me {
                    SeatKind::Human
                } else {
                    SeatKind::Computer(skirmish.difficulty)
                };
            }
            let ruler = session
                .current
                .as_ref()
                .and_then(|world| world.players.iter().find(|p| p.id == me)?.ruler.clone());
            setup.lead(ruler.as_ref());
        }
        info!("Dev capture scene `{}`", capture.scene);
        return;
    }

    // A replay from the Profile page: a match played before, watched.
    if let Some(watch) = replays.0.take() {
        record.begin(&session, None, false, console.changes);
        pins.clear();
        crate::replay::begin(watch, &mut session, &mut roster, &mut setup, empires);
        selection.active_player = session.player;
        return;
    }

    // Whether the player's history gets this match (`crate::history`).
    let reported = settings.match_history && !setup.tutorial;

    // A saved match carried on (`crate::save_load`, which has set the setup
    // to the save's): its sim is already restored.
    if let Some(loaded) = pending.0.take() {
        let reported = reported && loaded.runtime.encounter().is_none();
        let (skirmish, seed, tick) = (loaded.setup.clone(), loaded.seed, loaded.tick);
        let view = loaded.view.clone();
        crate::render::set_player_colors(crate::render::match_colors(view.color));
        session.start_saved(loaded);
        // Its entry in the history carries on too.
        record.begin(&session, Some(&view.history), reported, console.changes);
        // Who leads what is the save's to say: the sim has each player's
        // empire as it was dealt when the match began.
        let led: Vec<(PlayerId, Option<shared::Ruler>)> = session
            .current
            .iter()
            .flat_map(|snapshot| snapshot.players.iter())
            .map(|player| (player.id, player.ruler.clone()))
            .collect();
        *roster = MatchRoster::resume(&skirmish, seed, empires, &led);
        // What no snapshot gives back: the cities' names, the control
        // groups, the selection and where the player was looking.
        cities.resume(seed, &roster, empires, &view.cities);
        groups.resume(&view.groups);
        pins.resume(&view.pins);
        selection.select(view.selected.clone());
        if let Some(lesson) = view.tutorial {
            tutorial.resume(lesson, &session, &view.selected);
        }
        camera.resume = view.camera;
        // The save it came from is as new as that: the autosave counts
        // from here.
        autosave.begin(tick);
        info!("Carrying on a saved match from tick {tick} (seed {seed})");
        return;
    }
    autosave.begin(0);
    pins.clear();

    let skirmish = setup.skirmish_setup();
    crate::render::set_player_colors(crate::render::match_colors(setup.color));
    // Every match has a seed of its own, rolled during setup: the one the
    // settings screen showed the map for.
    let seed = setup.match_seed();
    match town.take() {
        // A later part of the tutorial, played on to the town it starts from.
        Some(prepared) => *session = prepared,
        None => session.start_skirmish(DEFAULT_TICK_RATE, seed, &skirmish),
    }
    record.begin(&session, None, reported, console.changes);

    *roster = MatchRoster::build(&skirmish, seed, empires);
    info!(
        "Skirmish ready at {} Hz (seed {}) against {} {} computer opponent(s)",
        DEFAULT_TICK_RATE,
        seed,
        skirmish.ai_count(),
        skirmish.difficulty.label()
    );
}

/// Spend accumulated frame time on whole sim ticks. Rendering never calls
/// `step`. In a multiplayer match there is no sim to step: the picture
/// follows what the server sends ([`SimSession::follow`]).
pub fn drive_sim(
    time: Res<Time>,
    state: Res<State<GameState>>,
    art_loading: Res<crate::render::MatchArtLoading>,
    tips: Res<crate::ui::Tips>,
    mut session: NonSendMut<SimSession>,
    dev_capture: Option<Res<crate::dev_capture::DevCapture>>,
) {
    if dev_capture.is_some() {
        session.accumulator = 0.0;
        return;
    }
    if !session.started {
        return;
    }
    // A local match waits for its cultures' art to arrive, and for the tips
    // to be put away, after its first tick: that one works out what each
    // player can store, which the resource panel shows meanwhile.
    let begun = session
        .current
        .as_ref()
        .is_some_and(|snapshot| snapshot.tick > 0);
    let waiting = (art_loading.waiting() || tips.holds()) && !session.remote;
    if waiting && begun {
        // And doesn't make up the time when it comes.
        session.accumulator = 0.0;
        return;
    }
    // A local match stops while the menu is open; one a server runs goes on.
    if *state.get() == GameState::Paused && !session.remote {
        return;
    }
    if session.remote {
        session.follow(time.delta_secs());
        return;
    }
    // A replay, at its own speed.
    if session.watching() {
        if !waiting {
            session.advance_replay(time.delta_secs());
        }
        return;
    }
    // Waiting for the art or the tips, only that first tick.
    let most = if waiting { 1 } else { 5 };
    session.advance(time.delta_secs(), most);
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::MAX_AI_OPPONENTS;

    /// Caesar's Romans against `count` hard opponents.
    fn romans_against(count: u8) -> SkirmishSetup {
        SkirmishSetup {
            rulers: vec![Some(shared::Ruler {
                empire: shared::EmpireId::new("romans"),
                leader: shared::LeaderId::new("julius_caesar"),
            })],
            ..SkirmishSetup::against_ai(count, AiDifficulty::Hard)
        }
    }

    #[test]
    fn city_growth_tracks_age_and_distinct_settled_neighbours_on_each_snapshot() {
        use crate::dev_capture::{scene_piece, scene_player};
        use BuildingType::*;
        use CitySize::*;
        let mut info = MatchInfo::new(
            DEFAULT_SEED,
            &SkirmishSetup {
                map: shared::MapKind::Open,
                ..default()
            },
            Default::default(),
        );
        let me = PlayerId(1);
        let rival = PlayerId(2);
        let mut world = WorldSnapshot::new(1);
        world.players = vec![
            scene_player(me, "classical_age"),
            scene_player(rival, "ancient_age"),
        ];
        let piece = |id, owner, kind, x, z| {
            scene_piece(EntityId(id), owner, EntityType::Building(kind), x, z)
        };
        world.entities = vec![
            piece(1, me, TownCenter, 0., 0.),
            piece(2, me, TownCenter, 20., 0.),
            piece(3, me, Farm, -5., 0.),
            piece(4, me, Farm, 5., 0.),
            piece(5, me, Barracks, 0., 5.),
            piece(6, me, Market, 0., -5.),
            piece(7, me, Library, -5., 5.),
            piece(8, me, Wall, -6., 9.),
            piece(9, me, Gate, -5., 9.),
            piece(10, rival, LumberCamp, -5., -5.),
            piece(11, me, Mine, -16., 0.),      // outside both
            piece(12, me, University, 12., 0.), // closer to the second city
            piece(13, me, Temple, 10., 5.),     // equally close, older city wins
        ];
        let size = |info: &mut MatchInfo, world: &WorldSnapshot| {
            info.observe(world);
            info.city_size(EntityId(1), world.entities[0].owner)
        };
        world.entities[12].construction = Some(0.9);
        assert_eq!(size(&mut info, &world), Small);
        assert_eq!(info.city_types(EntityId(1)), 4);
        assert_eq!(info.city_types(EntityId(2)), 1);
        assert_eq!(info.buildings().get(&(-2, -2)).unwrap().half, 2.5);
        world.entities[12].construction = None;
        assert_eq!(size(&mut info, &world), Small);
        assert_eq!(info.city_types(EntityId(1)), 5);
        world.players[0].current_age = shared::AgeId::new("medieval_age");
        assert_eq!(size(&mut info, &world), Large);
        world.entities[12].assimilating = Some(10);
        assert_eq!(size(&mut info, &world), Small);
        world.entities[12].assimilating = None;
        let earlier = world.clone();
        world.entities.extend([
            piece(14, me, Stable, 5., -5.),
            piece(15, me, Granary, 5., 5.),
            piece(16, me, Smelter, 0., -9.),
            piece(17, me, Castle, -9., -4.),
        ]);
        world.players[0].current_age = shared::AgeId::new("enlightenment_age");
        assert_eq!(size(&mut info, &world), Large);
        assert_eq!(info.city_types(EntityId(1)), 9);
        world.players[0].current_age = shared::AgeId::new("industrial_age");
        assert_eq!(size(&mut info, &world), Major);
        world.entities.pop();
        assert_eq!(size(&mut info, &world), Large);
        world.entities[0].owner = Some(rival);
        assert_eq!(size(&mut info, &world), Small);
        assert_eq!(info.city_types(EntityId(1)), 1);
        assert_eq!(size(&mut info, &earlier), Large);
        assert_eq!(info.city_types(EntityId(1)), 5);
    }

    #[test]
    fn units_with_tiers_look_their_tier_and_the_rest_their_owners_era() {
        let mut info = MatchInfo::new(DEFAULT_SEED, &SkirmishSetup::default(), Default::default());
        let me = PlayerId::PLAYER_1;
        let tiers = BTreeMap::from([(UnitType::Infantry, 3)]);
        let looks = Looks::new(&info.data, "modern_age", tiers);
        info.looks.insert(me, looks);
        assert_eq!(info.era_of(Some(me)), 4);
        // An infantryman by his tier, however far his owner has come.
        assert_eq!(info.look_era(Some(me), UnitType::Infantry), 3);
        // One-tier units dress for their owner's era.
        for unit in [UnitType::Citizen, UnitType::FishingBoat, UnitType::Caravan] {
            assert_eq!(info.look_era(Some(me), unit), 4, "{unit:?}");
        }
        // An archer nothing was researched for is still at the first tier.
        assert_eq!(info.look_era(Some(me), UnitType::Archer), 1);
        assert_eq!(info.look_era(None, UnitType::Citizen), 1);
        // Both eras' units are on show, so both keep their portraits.
        assert!(info.unit_eras().is_superset(&BTreeSet::from([3, 4])));
        // Squadrons come with the third era, whose look their first tier has;
        // nobody who can't train them yet needs it.
        assert_eq!(info.look_era(Some(me), UnitType::Squadron), 3);
        let earlier = Looks::new(&info.data, "medieval_age", BTreeMap::new());
        info.looks.insert(me, earlier);
        assert_eq!(info.unit_eras(), BTreeSet::from([1, 2]));
    }

    #[test]
    fn a_wonders_requirements_read_as_a_checklist_with_how_far_along() {
        let mut session = SimSession::default();
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &SkirmishSetup::default());
        let me = session.player;
        let snapshot = session.current.clone().expect("a snapshot");
        let info = session.info.as_ref().expect("the match");
        // A new town: a town center, and neither granary nor farms.
        let holdings = info.holdings(me, &snapshot);
        assert_eq!(holdings.count(BuildingType::TownCenter), 1);
        let lines: Vec<(String, bool)> = info
            .checklist(BuildingType::HangingGardens, &holdings)
            .into_iter()
            .map(|line| (line.text, line.met))
            .collect();
        assert_eq!(
            lines,
            [
                ("A granary".to_owned(), false),
                ("6 farms (0 of 6)".to_owned(), false)
            ]
        );
        assert_eq!(
            info.requires_first(BuildingType::HangingGardens, me, &snapshot)
                .as_deref(),
            Some("Requires a granary")
        );
        // The Colossus asks for nothing.
        assert!(info.checklist(BuildingType::Colossus, &holdings).is_empty());
        assert_eq!(
            info.requires_first(BuildingType::Colossus, me, &snapshot),
            None
        );

        // A match set up without requirements asks for nothing at all.
        let free = SkirmishSetup {
            requirements: false,
            ..SkirmishSetup::default()
        };
        let info = MatchInfo::new(DEFAULT_SEED, &free, Default::default());
        assert!(info
            .checklist(BuildingType::HangingGardens, &holdings)
            .is_empty());
        assert_eq!(
            info.requires_first(BuildingType::HangingGardens, me, &snapshot),
            None
        );
    }

    #[test]
    fn a_building_research_unlocks_says_what_it_needs() {
        let info = MatchInfo::new(DEFAULT_SEED, &SkirmishSetup::default(), Default::default());
        let none: Vec<String> = Vec::new();
        assert_eq!(info.locked_because(BuildingType::Farm, &none), None);
        assert_eq!(
            info.locked_because(BuildingType::Granary, &none).as_deref(),
            Some("Needs Market Days (Commerce research at a library)")
        );
        assert_eq!(
            info.locked_because(BuildingType::SiegeFactory, &none)
                .as_deref(),
            Some("Needs Professional Army (Military research at a library)")
        );
        let done = vec!["commerce_1".to_owned()];
        assert_eq!(info.locked_because(BuildingType::Granary, &done), None);
        let names: Vec<&str> = info
            .unlocked_by("commerce_1")
            .iter()
            .map(|def| def.name.as_str())
            .collect();
        assert_eq!(names, ["Granary", "Lumber Mill", "Smelter"]);
    }

    #[test]
    fn a_slow_frame_still_moves_between_the_last_two_ticks() {
        let mut session = SimSession::default();
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &SkirmishSetup::default());
        let step = 1.0 / DEFAULT_TICK_RATE as f32;

        // An ordinary frame: one tick, the picture part of the way to it.
        session.advance(step * 1.25, 5);
        assert_eq!(session.tick(), 1);
        assert_eq!(session.previous.as_ref().unwrap().tick, 0);
        assert!((session.alpha - 0.25).abs() < 1e-3, "{}", session.alpha);

        // A slow one, three ticks long: still between the last two, not
        // jumped to the newest.
        session.advance(step * 3.25, 5);
        assert_eq!(session.tick(), 4);
        assert_eq!(session.previous.as_ref().unwrap().tick, 3);
        assert!((session.alpha - 0.5).abs() < 1e-3, "{}", session.alpha);
        // The borders and roads are the newest tick's.
        let runtime = session.runtime.as_ref().unwrap();
        assert_eq!(
            session.info.as_ref().unwrap().territory(),
            runtime.territory()
        );

        // A stall is not made up: five ticks at most, and no further behind.
        session.advance(2.0, 5);
        assert_eq!(session.tick(), 9);
        assert_eq!(session.previous.as_ref().unwrap().tick, 8);
        assert!(session.alpha < 1e-3, "{}", session.alpha);

        // Held to one tick (while the art loads), the rest waits.
        session.advance(step * 2.0, 1);
        assert_eq!(session.tick(), 10);
        assert_eq!(session.previous.as_ref().unwrap().tick, 9);
        assert!(session.alpha > 0.999, "{}", session.alpha);
    }

    #[test]
    fn a_match_against_opponents_seats_and_steps_them() {
        let mut session = SimSession::default();
        let setup = SkirmishSetup::against_ai(3, AiDifficulty::Easy);
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup);

        let runtime = session.runtime.as_ref().unwrap();
        assert_eq!(runtime.ai_players().len(), 3);
        assert_eq!(runtime.map().starts().len(), 4);
        assert_eq!(session.current.as_ref().unwrap().players.len(), 4);
        assert_eq!(session.player, PlayerId::PLAYER_1);
        assert_eq!(session.seed, DEFAULT_SEED);
    }

    #[test]
    fn the_roster_names_the_empires_whose_bonuses_the_sim_gives() {
        let empires = sim::load_empire_data();
        let mut data = crate::game_state::GameSetupData::default();
        data.select_empire(shared::EmpireId::new("greeks"));
        data.select_leader(shared::LeaderId::new("pericles"));
        data.ai_opponents = 3;
        let setup = data.skirmish_setup();
        assert_eq!(
            setup.rulers,
            vec![Some(shared::Ruler {
                empire: shared::EmpireId::new("greeks"),
                leader: shared::LeaderId::new("pericles"),
            })]
        );
        let mut session = SimSession::default();
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup);
        let roster = MatchRoster::build(&setup, DEFAULT_SEED, &empires);
        let snapshot = session.current.as_ref().unwrap();
        assert_eq!(snapshot.players.len(), roster.seats.len());
        for (player, seat) in snapshot.players.iter().zip(&roster.seats) {
            let ruler = player.ruler.as_ref().expect("everyone leads an empire");
            assert_eq!(seat.empire_id.as_ref(), Some(&ruler.empire));
            let (_, leader) = empires.get_leader(&ruler.leader).unwrap();
            assert_eq!(seat.leader, leader.name);
        }
    }

    #[test]
    fn everyone_deals_the_opponents_the_same_empires() {
        // Whoever each seat leads, as the panels name it.
        let named = |roster: &MatchRoster| -> Vec<(PlayerId, String, String)> {
            let seats = roster.seats.iter();
            seats
                .map(|seat| (seat.player, seat.empire.clone(), seat.leader.clone()))
                .collect()
        };
        let empires = sim::load_empire_data();
        let all = empires.all_empires();
        let mut deals = std::collections::BTreeSet::new();
        for seed in 0..60_u64 {
            // One to three humans, who lead whatever they like, one of them
            // now and then nothing, and as many computers as there is room
            // for or fewer.
            let count = 1 + (seed % 3) as u8;
            let choices: Vec<Option<shared::Ruler>> = (0..count)
                .map(|human| {
                    let empire = all[(seed as usize * 5 + usize::from(human) * 2) % all.len()];
                    let leader = &empire.leaders[(seed / 3) as usize % 2];
                    (seed % 7 != 6 || human > 0).then(|| shared::Ruler {
                        empire: empire.id.clone(),
                        leader: leader.id.clone(),
                    })
                })
                .collect();
            let setup = SkirmishSetup {
                extra_humans: count - 1,
                rulers: choices.clone(),
                ..SkirmishSetup::against_ai(1 + (seed % 7) as u8, AiDifficulty::Medium)
            };
            // The sim, on a server or here, says who leads what.
            let led = sim::rulers_of(&setup, seed, &empires);
            if seed < 12 {
                let (mut runtime, _) = sim::SimRuntime::start_match(20, seed, &setup);
                runtime.capture_snapshot();
                let players = runtime.get_snapshot().unwrap().players.iter();
                let ours: Vec<_> = players.take(led.len()).map(|p| p.ruler.clone()).collect();
                assert_eq!(ours, led, "seed {seed}");
            }
            let name = |id: usize| {
                let ruler = led[id].as_ref();
                let (empire, leader) = ruler.and_then(|r| empires.get_leader(&r.leader)).unzip();
                (
                    empire.map(|e| e.name.clone()),
                    leader.map_or_else(String::new, |l| l.name.clone()),
                )
            };
            // Every client of the match: from the seats of the lobby, and
            // the setup and the seed as the server sends them.
            let humans: Vec<protocol::SeatInfo> = choices
                .iter()
                .enumerate()
                .map(|(human, choice)| protocol::SeatInfo {
                    player: PlayerId(human as u8 + 1),
                    name: format!("Player {human}"),
                    choice: protocol::SeatChoice {
                        empire: choice.as_ref().map(|ruler| ruler.empire.clone()),
                        leader: choice.as_ref().map(|ruler| ruler.leader.clone()),
                        colour: human as u8,
                    },
                    connected: true,
                })
                .collect();
            let (sent, sent_seed): (SkirmishSetup, u64) =
                protocol::decode(&protocol::encode(&(&setup, seed))).unwrap();
            for you in 1..=count {
                let you = PlayerId(you);
                let roster = MatchRoster::multiplayer(&humans, you, &sent, sent_seed, &empires);
                assert_eq!(roster.seats.len(), led.len());
                for (id, seat) in roster.seats.iter().enumerate() {
                    let (empire, leader) = name(id);
                    let unnamed = seat.empire_id.is_none();
                    assert_eq!(empire.is_none(), unnamed, "seed {seed}: {seat:?}");
                    assert!(unnamed || empire.as_ref() == Some(&seat.empire));
                    assert_eq!(seat.leader, leader, "seed {seed}, player {}", id + 1);
                }
                if count == 1 {
                    // A match played alone: the same, with nobody else in it.
                    let alone = MatchRoster::build(&setup, seed, &empires);
                    assert_eq!(named(&alone), named(&roster));
                }
            }
            deals.insert(format!("{:?}", &led[usize::from(count)..]));
        }
        assert!(deals.len() > 50, "only {} different deals", deals.len());
    }

    /// A match with two humans and a computer opponent, as a server runs
    /// it, and the session of the second human watching it.
    fn served_match() -> (sim::SimRuntime, SimSession) {
        let setup = SkirmishSetup {
            extra_humans: 1,
            ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
        };
        let (mut server, _) = sim::SimRuntime::start_match(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup);
        server.capture_snapshot();
        let mut session = SimSession::default();
        session.start_remote(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup, PlayerId(2));
        (server, session)
    }

    /// Step the server once and return what it would send: the change since
    /// `before`, through the wire encoding, with the hash to check against.
    fn served_tick(server: &mut sim::SimRuntime) -> protocol::SnapshotDelta {
        let before = server.get_snapshot().unwrap().clone();
        server.step();
        let after = server.get_snapshot().unwrap();
        let mut delta = protocol::diff(&before, after);
        delta.hash = Some(after.compute_hash());
        protocol::decode(&protocol::encode(&delta)).unwrap()
    }

    thread_local! {
        /// Maps generated by MatchInfo itself, beyond the sim's.
        pub(super) static MAPS_GENERATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn a_local_skirmish_uses_the_sims_map_without_generating_another() {
        let setup = SkirmishSetup {
            map: shared::MapKind::Riverlands,
            opening: shared::Opening::Random,
            ..SkirmishSetup::against_ai(2, AiDifficulty::Hard)
        };
        let mut session = SimSession::default();
        MAPS_GENERATED.set(0);
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup);
        assert_eq!(MAPS_GENERATED.get(), 0);

        let runtime = session.runtime.as_ref().unwrap();
        let info = session.info.as_ref().unwrap();
        assert_eq!(info.map().digest(), runtime.map().digest());
        assert_eq!(info.nodes(), runtime.nodes());
        assert_eq!(info.rares(), runtime.rares());
    }

    #[test]
    fn the_client_works_out_the_same_map_and_borders_as_the_sim() {
        let mut session = SimSession::default();
        let setup = SkirmishSetup::against_ai(2, AiDifficulty::Hard);
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup);
        for _ in 0..400 {
            session.runtime.as_mut().unwrap().step();
        }
        let snapshot = session.runtime.as_ref().unwrap().get_snapshot().cloned();
        session.show(snapshot.unwrap(), false);

        let (runtime, info) = (session.runtime.as_ref().unwrap(), session.info.as_ref());
        let info = info.unwrap();
        assert_eq!(info.map().digest(), runtime.map().digest());
        assert_eq!(info.map().starts(), runtime.map().starts());
        assert_eq!(info.territory(), runtime.territory());
        assert_eq!(info.territory().claims().len(), 3);
        assert_eq!(computer_players(&setup), runtime.ai_players());

        // The roads the sim walks units along on the next tick are the ones
        // the client worked out from this snapshot.
        let roads = info.roads().clone();
        assert!(roads.len() > 3 * 20, "{}", roads.len());
        let runtime = session.runtime.as_mut().unwrap();
        runtime.step();
        assert_eq!(roads.digest(), runtime.roads().digest());
        assert_eq!(
            roads.tiles().collect::<Vec<_>>(),
            runtime.roads().tiles().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_castle_pushes_out_the_border_the_client_draws() {
        let mut session = SimSession::default();
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &SkirmishSetup::default());
        let mine = |session: &SimSession| {
            session
                .info
                .as_ref()
                .unwrap()
                .territory()
                .claims()
                .iter()
                .find(|claim| claim.owner == PlayerId::PLAYER_1)
                .unwrap()
                .radius
        };
        let before = mine(&session);
        // A finished castle beside player 1's town center.
        let mut snapshot = session.current.clone().unwrap();
        let mut castle = snapshot
            .entities
            .iter()
            .find(|e| {
                e.entity_type == EntityType::Building(BuildingType::TownCenter)
                    && e.owner == Some(PlayerId::PLAYER_1)
            })
            .unwrap()
            .clone();
        castle.id = shared::EntityId(u64::MAX - 1);
        castle.entity_type = EntityType::Building(BuildingType::Castle);
        castle.position[0] += 6.0;
        snapshot.entities.push(castle);
        session.show(snapshot, false);
        let push = session
            .info
            .as_ref()
            .unwrap()
            .building_def(BuildingType::Castle)
            .unwrap()
            .border_push as f32;
        assert!(push > 0.0);
        assert_eq!(mine(&session), before + push);
    }

    #[test]
    fn a_served_match_is_followed_from_a_keyframe_and_updates() {
        let (mut server, mut session) = served_match();
        assert!(session.remote && session.runtime.is_none());
        assert_eq!(session.player, PlayerId(2));
        // Nothing to show, and nothing to apply updates to, before the
        // keyframe.
        assert!(session.bring_on(vec![served_tick(&mut server)]));
        assert!(session.current.is_none());

        session.keyframe(server.get_snapshot().unwrap().clone());
        assert_eq!(session.tick(), 1);
        assert_eq!(session.alpha, 1.0);
        for _ in 0..200 {
            assert!(session.bring_on(vec![served_tick(&mut server)]));
        }
        let (theirs, ours) = (server.get_snapshot().unwrap(), session.current.as_ref());
        assert_eq!(session.tick(), 201);
        assert_eq!(ours.unwrap().compute_hash(), theirs.compute_hash());
        assert_eq!(session.previous.as_ref().unwrap().tick, 200);
        // The same map and borders as the server's sim, without being sent
        // either.
        let info = session.info.as_ref().unwrap();
        assert_eq!(info.map().digest(), server.map().digest());
        assert_eq!(info.territory(), server.territory());
        // And the same trees, peaks, fish and oil on it, under the same ids.
        assert!(info.nodes().len() > 500);
        assert_eq!(info.nodes(), server.nodes());
        assert!(!info.rares().is_empty());
        assert_eq!(info.rares(), server.rares());
        assert!(ours.unwrap().entities.len() < 100);

        // An update from before the keyframe changes nothing.
        let mut stale = served_tick(&mut server);
        let fresh = stale.clone();
        stale.tick = 5;
        assert!(session.bring_on(vec![stale]));
        assert_eq!(session.tick(), 201);
        assert!(session.bring_on(vec![fresh]));

        // The roads too, which the server lays out from this world on its
        // next tick.
        let roads = session.info.as_ref().unwrap().roads().digest();
        server.step();
        assert_eq!(roads, server.roads().digest());
    }

    #[test]
    fn many_updates_at_once_come_to_the_same_as_one_by_one() {
        let (mut server, mut one_by_one) = served_match();
        let (_, mut at_once) = served_match();
        let keyframe = server.get_snapshot().unwrap().clone();
        one_by_one.keyframe(keyframe.clone());
        at_once.keyframe(keyframe);
        let updates: Vec<_> = (0..700).map(|_| served_tick(&mut server)).collect();
        for update in &updates {
            assert!(one_by_one.bring_on(vec![update.clone()]));
        }
        assert!(at_once.bring_on(updates));
        assert_eq!(at_once.tick(), 700);
        assert_eq!(at_once.current, one_by_one.current);
        assert_eq!(at_once.previous, one_by_one.previous);
        let (a, b) = (at_once.info.as_ref(), one_by_one.info.as_ref());
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_eq!(a.territory(), b.territory());
        assert_eq!(a.roads().digest(), b.roads().digest());
        assert_eq!(a.buildings_digest(), b.buildings_digest());
    }

    #[test]
    fn what_a_server_sends_is_shown_when_it_is_its_turn() {
        let (mut server, mut session) = served_match();
        // Nothing waits for a match whose world hasn't come yet.
        session.receive(served_tick(&mut server));
        session.keyframe(server.get_snapshot().unwrap().clone());
        let start = session.tick();
        // Three at once, as after a hiccup: shown one after the other.
        for _ in 0..3 {
            session.receive(served_tick(&mut server));
        }
        let mut seen = Vec::new();
        for _ in 0..12 {
            session.follow(1.0 / 60.0);
            let before = session.previous.as_ref().unwrap().tick;
            seen.push(before as f32 + session.alpha * (session.tick() - before) as f32);
        }
        assert!(seen.windows(2).all(|two| two[0] <= two[1]), "{seen:?}");
        let leaps = seen.windows(2).map(|two| two[1] - two[0]);
        assert!(leaps.fold(0.0, f32::max) < 0.7, "{seen:?}");
        assert_eq!(session.tick(), start + 3);
        assert!(!session.out_of_step);

        // One that doesn't fit is told, until the whole world comes again.
        let mut wrong = served_tick(&mut server);
        wrong.hash = Some(0);
        session.receive(wrong);
        for _ in 0..6 {
            session.follow(1.0 / 60.0);
        }
        assert!(session.out_of_step);
        session.keyframe(server.get_snapshot().unwrap().clone());
        assert!(!session.out_of_step);
    }

    #[test]
    fn a_missed_update_is_noticed() {
        let (mut server, mut session) = served_match();
        session.keyframe(server.get_snapshot().unwrap().clone());
        assert!(session.bring_on(vec![served_tick(&mut server)]));
        let _missed = served_tick(&mut server);
        assert!(!session.bring_on(vec![served_tick(&mut server)]));

        // So is a world that no longer hashes like the server's.
        session.keyframe(server.get_snapshot().unwrap().clone());
        let mut wrong = served_tick(&mut server);
        wrong.hash = wrong.hash.map(|hash| hash ^ 1);
        assert!(!session.bring_on(vec![wrong]));
        // A keyframe puts it right.
        session.keyframe(server.get_snapshot().unwrap().clone());
        assert!(session.bring_on(vec![served_tick(&mut server)]));
    }

    #[test]
    fn orders_in_a_served_match_wait_for_the_server() {
        let (_server, mut session) = served_match();
        session.enqueue(GameCommand::Stop {
            entities: Vec::new(),
        });
        assert_eq!(session.outgoing.len(), 1);
        // No sequence numbers either: the server stamps the order.
        assert_eq!(session.next_sequence, 0);
    }

    #[test]
    fn a_multiplayer_roster_seats_humans_as_they_chose() {
        let empires = sim::load_empire_data();
        let human = |player, name: &str, empire: Option<(&str, &str)>| protocol::SeatInfo {
            player: PlayerId(player),
            name: name.to_owned(),
            choice: protocol::SeatChoice {
                empire: empire.map(|(empire, _)| shared::EmpireId::new(empire)),
                leader: empire.map(|(_, leader)| shared::LeaderId::new(leader)),
                colour: player,
            },
            connected: true,
        };
        let humans = [
            human(1, "Ada", Some(("romans", "julius_caesar"))),
            human(2, "Ben", None),
        ];
        let setup = SkirmishSetup {
            extra_humans: 1,
            rulers: vec![
                Some(shared::Ruler {
                    empire: shared::EmpireId::new("romans"),
                    leader: shared::LeaderId::new("julius_caesar"),
                }),
                None,
            ],
            ..SkirmishSetup::against_ai(1, AiDifficulty::Easy)
        };
        let roster = MatchRoster::multiplayer(&humans, PlayerId(2), &setup, 7, &empires);

        assert_eq!(roster.seats.len(), 3);
        let ada = roster.seat(PlayerId(1)).unwrap();
        assert_eq!((ada.kind, ada.name.as_str()), (SeatKind::Other, "Ada"));
        assert_eq!(ada.leader, "Julius Caesar");
        let ben = roster.seat(PlayerId(2)).unwrap();
        assert_eq!(ben.kind, SeatKind::Human);
        assert_eq!(ben.empire, "Your Empire");
        // The computer leads an empire, and not Ada's.
        let computer = roster.seat(PlayerId(3)).unwrap();
        assert_eq!(computer.kind, SeatKind::Computer(AiDifficulty::Easy));
        assert_ne!(computer.empire, ada.empire);
        assert!(!computer.leader.is_empty());
    }

    #[test]
    fn every_opponent_gets_an_empire_other_than_the_players() {
        let empires = sim::load_empire_data();
        let setup = romans_against(MAX_AI_OPPONENTS);
        let roster = MatchRoster::build(&setup, DEFAULT_SEED, &empires);

        assert_eq!(roster.seats.len(), 8);
        let me = roster.seat(PlayerId::PLAYER_1).unwrap();
        assert_eq!(me.kind, SeatKind::Human);
        assert_eq!(me.empire, "Roman Empire");
        assert_eq!(me.leader, "Julius Caesar");

        // Nobody else leads the player's empire, and no two seats share
        // both an empire and a leader, even with more seats than empires.
        assert!(roster.seats[1..]
            .iter()
            .all(|seat| seat.empire != me.empire));
        let mut leaders: Vec<(&str, &str)> = roster
            .seats
            .iter()
            .map(|seat| (seat.empire.as_str(), seat.leader.as_str()))
            .collect();
        leaders.sort_unstable();
        leaders.dedup();
        assert_eq!(leaders.len(), 8, "seats repeat: {:?}", roster.seats);
        // Every other empire is in the match before any comes round again.
        let others = empires.empires.len() - 1;
        let mut first_round: Vec<&str> = roster.seats[1..]
            .iter()
            .take(others)
            .map(|seat| seat.empire.as_str())
            .collect();
        first_round.sort_unstable();
        first_round.dedup();
        assert_eq!(first_round.len(), others.min(7));
        for seat in &roster.seats[1..] {
            assert_eq!(seat.kind, SeatKind::Computer(AiDifficulty::Hard));
            assert!(!seat.leader.is_empty());
            // Each opponent looks like the empire it is named after.
            let empire = empires
                .empires
                .values()
                .find(|empire| empire.name == seat.empire)
                .unwrap();
            assert_eq!(seat.culture, empire.culture);
        }
        // The same choices and seed seat the same empires, another seed
        // others.
        let again = MatchRoster::build(&setup, DEFAULT_SEED, &empires);
        assert_eq!(roster.seats, again.seats);
        let another = MatchRoster::build(&setup, DEFAULT_SEED + 1, &empires);
        assert_ne!(roster.seats, another.seats);
    }

    #[test]
    fn a_saved_match_keeps_the_empires_its_opponents_led() {
        let empires = sim::load_empire_data();
        let setup = romans_against(2);
        let dealt = MatchRoster::build(&setup, DEFAULT_SEED, &empires);
        // The save says otherwise for player 2, as one made before an
        // empire was added would, and nothing for player 3.
        let greeks = shared::Ruler {
            empire: shared::EmpireId::new("greeks"),
            leader: shared::LeaderId::new("pericles"),
        };
        assert_ne!(dealt.seats[1].leader, "Pericles");
        let led = [(PlayerId::PLAYER_1, None), (PlayerId(2), Some(greeks))];
        let resumed = MatchRoster::resume(&setup, DEFAULT_SEED, &empires, &led);

        assert_eq!(resumed.seats[0], dealt.seats[0], "the player is as chosen");
        let second = &resumed.seats[1];
        assert_eq!(second.empire, "Greek City-States");
        assert_eq!(second.leader, "Pericles");
        assert_eq!(second.culture, shared::Culture::Mediterranean);
        assert_eq!(second.kind, SeatKind::Computer(AiDifficulty::Hard));
        assert_eq!(resumed.seats[2], dealt.seats[2], "no word of it: as dealt");
    }

    #[test]
    fn a_quick_battle_and_missing_empire_data_still_seat_everyone() {
        let empires = sim::load_empire_data();
        let setup = SkirmishSetup::against_ai(2, AiDifficulty::Hard);
        let quick = MatchRoster::build(&setup, DEFAULT_SEED, &empires);
        assert_eq!(quick.seats.len(), 3);
        assert_eq!(quick.seats[0].empire, "Your Empire");

        let bare = MatchRoster::build(&setup, DEFAULT_SEED, &EmpireData::default());
        assert_eq!(bare.seats[2].empire, "Empire 3");
        let alone = MatchRoster::build(&SkirmishSetup::default(), DEFAULT_SEED, &empires);
        assert_eq!(alone.seats.len(), 1);
    }
}
